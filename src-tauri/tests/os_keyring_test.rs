//! The OS keyring itself, not a stand-in (#36): `Keyring::system()` saves a
//! passphrase, another process loads it (as a relaunch would), `forget` deletes
//! it, and a keyring that is missing or locked loads nothing, saves nothing and
//! never hangs (003 FR-017, FR-019). Linux: the Secret Service of a private
//! `gnome-keyring-daemon`; macOS: the Keychain; Windows: the Credential Manager.
//!
//! These write to a real OS store, so they are `#[ignore]`d and also do nothing
//! unless `HOPLODEX_OS_KEYRING_TEST=1`. CI sets it; anywhere else it is set by
//! hand, never by default on a developer's computer (docs/development/testing.md,
//! "The OS keyring"). Each entry is the app's (`passphrase:` and a throwaway id) and is
//! deleted when the test ends, failed or not. Every keyring call runs in a child
//! process of this test that is killed if it takes longer than [`LIMIT`].
//!
//! - **Linux:** each test starts its own `dbus-daemon` and `gnome-keyring-daemon`
//!   on a private address, with a home in a temp folder (as
//!   `scripts/flatpak/keyring-daemon.sh` starts it), and points the child at that
//!   bus alone, never the container's or the host's. Missing: no Secret Service
//!   on the bus. Locked: the collection locked through `Secret.Service.Lock`.
//! - **macOS:** `scripts/os-keyring-test.sh` makes a throwaway keychain the
//!   default for the run and restores the old one after; the tests refuse any
//!   other default keychain. Locked: `security lock-keychain`, and the prompt
//!   macOS then shows is answered Cancel through the Accessibility API
//!   (`src-tauri/examples/real_input.swift`).
//! - **Windows:** the signed-in user's Credential Manager, which needs an
//!   interactive logon (docs/development/windows.md). It has no locked state.
#![cfg(not(feature = "mock-keyring"))]

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::passphrase::Passphrase;

const OPT_IN: &str = "HOPLODEX_OS_KEYRING_TEST";
/// Set in a child process: the keyring call it makes (`available`, `save`, `load`
/// or `forget`) and the database id, space-separated.
const STEP: &str = "HOPLODEX_OS_KEYRING_TEST_STEP";
const ANSWER: &str = "os-keyring-test answer: ";
const SECRET: &str = "a throwaway passphrase for the OS keyring test";
/// How long one keyring call may take before its process is killed.
const LIMIT: Duration = Duration::from_secs(30);

/// In a child process, makes the keyring call [`STEP`] names, prints its
/// outcome and returns true; in the test itself, returns false.
fn answered_a_step() -> bool {
    let Ok(step) = std::env::var(STEP) else { return false };
    let (call, id) = step.split_once(' ').expect("a step is `<call> <database id>`");
    let keyring = Keyring::system();
    let outcome = |result: Result<(), hoplodex_lib::commands::CommandError>| match result {
        Ok(()) => "ok".to_owned(),
        Err(err) => err.code,
    };
    let answer = match call {
        "available" => keyring.is_available().to_string(),
        "save" => outcome(keyring.save(id, &Passphrase::from_typed(SECRET))),
        "load" => match keyring.load(id) {
            Some(saved) if saved.as_str() == SECRET => "saved".to_owned(),
            Some(_) => "something else".to_owned(),
            None => "none".to_owned(),
        },
        "forget" => outcome(keyring.forget(id)),
        _ => panic!("no keyring call named {call}"),
    };
    println!("{ANSWER}{answer}");
    true
}

/// Whether this run may write to the OS keyring.
fn opted_in() -> bool {
    let on = std::env::var_os(OPT_IN).is_some_and(|value| value == "1");
    if !on {
        eprintln!(
            "not run: this test writes to the OS keyring, so it runs only with {OPT_IN}=1 \
             (docs/development/testing.md, \"The OS keyring\")"
        );
    }
    on
}

/// The keyring calls of one test, each in a child process running that test
/// with [`STEP`] set, about one throwaway database id. Dropping it forgets
/// the id's passphrase, so nothing is left behind when the test fails.
struct Calls {
    test: &'static str,
    id: String,
    env: Vec<(&'static str, String)>,
}

impl Calls {
    fn new(test: &'static str, env: Vec<(&'static str, String)>) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let id = format!("os-keyring-test-{}-{nanos:x}", std::process::id());
        Self { test, id, env }
    }

    fn start(&self, call: &str) -> Call {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("os_keyring_test::{}", self.test), "--ignored"])
            .args(["--nocapture", "--test-threads=1"])
            .env(STEP, format!("{call} {}", self.id))
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Call { child, started: Instant::now() }
    }

    /// What the keyring answered to `call`.
    fn run(&self, call: &str) -> String {
        self.start(call)
            .answer()
            .unwrap_or_else(|why| panic!("the keyring's `{call}` failed: {why}"))
    }
}

impl Drop for Calls {
    fn drop(&mut self) {
        if let Err(why) = self.start("forget").answer() {
            eprintln!("could not forget the test's passphrase: {why}");
        }
    }
}

struct Call {
    child: Child,
    started: Instant,
}

/// A call still running when its test fails is stopped with it.
impl Drop for Call {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Call {
    fn finished(&mut self) -> bool {
        self.child.try_wait().unwrap().is_some()
    }

    /// Waits for the call to end, killing it after [`LIMIT`], and reads its answer.
    fn answer(mut self) -> Result<String, String> {
        while !self.finished() {
            if self.started.elapsed() > LIMIT {
                return Err(format!("it took longer than {LIMIT:?}, so it was stopped"));
            }
            thread::sleep(Duration::from_millis(20));
        }
        let (mut out, mut err) = (String::new(), String::new());
        self.child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
        self.child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
        // libtest prints the test's name on the same line, before the answer.
        out.split_once(ANSWER)
            .and_then(|(_, rest)| rest.lines().next())
            .map(str::to_owned)
            .ok_or_else(|| format!("no answer:\n{out}\n{err}"))
    }
}

/// Save, load in another process, forget, load nothing.
fn round_trip(calls: &Calls) {
    assert_eq!(calls.run("available"), "true");
    assert_eq!(calls.run("save"), "ok");
    assert_eq!(calls.run("load"), "saved", "a new process loads what another saved");
    assert_eq!(calls.run("forget"), "ok");
    assert_eq!(calls.run("load"), "none", "nothing is left after forget");
    assert_eq!(calls.run("forget"), "ok", "forgetting nothing is fine");
}

#[test]
#[ignore = "writes to the OS keyring: HOPLODEX_OS_KEYRING_TEST=1 (docs/development/testing.md)"]
fn a_passphrase_saved_in_the_os_keyring_loads_in_another_process_until_forgotten() {
    const TEST: &str =
        "a_passphrase_saved_in_the_os_keyring_loads_in_another_process_until_forgotten";
    if answered_a_step() || !opted_in() {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let keyring = linux::PrivateKeyring::start();
        round_trip(&Calls::new(TEST, keyring.env()));
    }
    #[cfg(target_os = "macos")]
    {
        macos::throwaway_keychain();
        round_trip(&Calls::new(TEST, vec![]));
    }
    #[cfg(windows)]
    round_trip(&Calls::new(TEST, vec![]));
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "starts a keyring daemon: HOPLODEX_OS_KEYRING_TEST=1 (docs/development/testing.md)"]
fn with_no_secret_service_nothing_is_saved_or_loaded() {
    const TEST: &str = "with_no_secret_service_nothing_is_saved_or_loaded";
    if answered_a_step() || !opted_in() {
        return;
    }
    let bus = crate::support::private_bus::Bus::start();
    let calls = Calls::new(TEST, vec![("DBUS_SESSION_BUS_ADDRESS", bus.address().to_owned())]);
    assert_eq!(calls.run("available"), "false");
    assert_eq!(calls.run("save"), "KEYRING_UNAVAILABLE");
    assert_eq!(calls.run("load"), "none");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[ignore = "writes to the OS keyring: HOPLODEX_OS_KEYRING_TEST=1 (docs/development/testing.md)"]
fn a_locked_keyring_loads_nothing_and_does_not_hang() {
    const TEST: &str = "a_locked_keyring_loads_nothing_and_does_not_hang";
    if answered_a_step() || !opted_in() {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let keyring = linux::PrivateKeyring::start();
        let calls = Calls::new(TEST, keyring.env());
        assert_eq!(calls.run("save"), "ok");
        keyring.lock();
        // A locked collection still answers, so the keyring stays available.
        assert_eq!(calls.run("available"), "true");
        assert_eq!(calls.run("load"), "none");
        assert_eq!(calls.run("save"), "KEYRING_UNAVAILABLE");
    }
    #[cfg(target_os = "macos")]
    {
        let keychain = macos::throwaway_keychain();
        let input = macos::RealInput::build();
        let calls = Calls::new(TEST, vec![]);
        assert_eq!(calls.run("save"), "ok");
        // Declared after `calls`, so it unlocks before `calls` forgets.
        let _locked = keychain.lock();
        let mut load = calls.start("load");
        assert!(
            input.cancel_the_unlock_prompt(&mut load),
            "macOS showed no prompt to unlock the keychain for the read"
        );
        assert_eq!(load.answer().unwrap(), "none", "a cancelled prompt loads nothing");
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Child, Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use tempfile::TempDir;
    use zbus::zvariant::{ObjectPath, OwnedObjectPath};

    use super::LIMIT;
    use crate::support::private_bus::Bus;

    const SECRETS: &str = "org.freedesktop.secrets";
    const LOGIN: &str = "/org/freedesktop/secrets/collection/login";

    /// A `gnome-keyring-daemon` with an unlocked "login" keyring, on a private
    /// bus, keeping its files in a temp folder; both stop when this is dropped.
    pub struct PrivateKeyring {
        daemon: Child,
        bus: Bus,
        connection: zbus::Connection,
        _home: TempDir,
    }

    impl PrivateKeyring {
        pub fn start() -> Self {
            let bus = Bus::start();
            assert_ne!(
                std::env::var("DBUS_SESSION_BUS_ADDRESS").ok().as_deref(),
                Some(bus.address()),
                "the test's keyring must be on a private bus"
            );
            let home = TempDir::new().unwrap();
            let runtime = home.path().join("runtime");
            fs::create_dir_all(home.path().join("share")).unwrap();
            fs::create_dir(&runtime).unwrap();
            fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
            // Nothing of this process's environment but PATH, so no control socket,
            // agent or display of the developer's reaches it.
            let mut daemon = Command::new("gnome-keyring-daemon")
                .args(["--unlock", "--components=secrets", "--foreground"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", home.path())
                .env("XDG_DATA_HOME", home.path().join("share"))
                .env("XDG_RUNTIME_DIR", &runtime)
                .env("DBUS_SESSION_BUS_ADDRESS", bus.address())
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap_or_else(|err| {
                    panic!(
                        "this test needs `gnome-keyring-daemon` (it is in the dev container, \
                         started through scripts/dev-container.sh), and starting it failed: {err}"
                    )
                });
            // gnome-keyring makes the login keyring only for a password that is not
            // empty; it reads it from standard input, and nothing here is secret.
            daemon.stdin.take().unwrap().write_all(b"hoplodex-os-keyring-test").unwrap();
            let connection = zbus::block_on(async {
                zbus::connection::Builder::address(bus.address())?
                    .method_timeout(LIMIT)
                    .build()
                    .await
            })
            .expect("connecting to the test bus");
            let keyring = Self { daemon, bus, connection, _home: home };
            keyring.wait_for_the_service();
            keyring
        }

        /// The environment that points a child at this keyring's bus.
        pub fn env(&self) -> Vec<(&'static str, String)> {
            vec![("DBUS_SESSION_BUS_ADDRESS", self.bus.address().to_owned())]
        }

        fn wait_for_the_service(&self) {
            let deadline = Instant::now() + LIMIT;
            loop {
                let owned = zbus::block_on(async {
                    zbus::fdo::DBusProxy::new(&self.connection)
                        .await?
                        .name_has_owner(SECRETS.try_into().unwrap())
                        .await
                })
                .unwrap();
                if owned {
                    return;
                }
                assert!(Instant::now() < deadline, "gnome-keyring-daemon never took {SECRETS}");
                thread::sleep(Duration::from_millis(20));
            }
        }

        /// Locks the login keyring, as the desktop does on a screen lock.
        pub fn lock(&self) {
            let reply = zbus::block_on(self.connection.call_method(
                Some(SECRETS),
                "/org/freedesktop/secrets",
                Some("org.freedesktop.Secret.Service"),
                "Lock",
                &(vec![ObjectPath::try_from(LOGIN).unwrap()],),
            ))
            .expect("Secret.Service.Lock");
            let (locked, _prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
                reply.body().deserialize().unwrap();
            assert!(locked.iter().any(|path| path.as_str() == LOGIN), "{locked:?}");
        }
    }

    impl Drop for PrivateKeyring {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use tempfile::TempDir;

    use super::{Call, LIMIT};

    const KEYCHAIN: &str = "HOPLODEX_OS_KEYRING_TEST_KEYCHAIN";
    const PASSWORD: &str = "HOPLODEX_OS_KEYRING_TEST_KEYCHAIN_PASSWORD";

    pub struct Keychain {
        path: String,
        password: String,
    }

    /// The throwaway keychain `scripts/os-keyring-test.sh` made the default
    /// one. Refuses to go on with any other, the user's login keychain above all.
    pub fn throwaway_keychain() -> Keychain {
        let named = |name: &str| {
            std::env::var(name).unwrap_or_else(|_| {
                panic!("{name} is not set: run this through scripts/os-keyring-test.sh")
            })
        };
        let keychain = Keychain { path: named(KEYCHAIN), password: named(PASSWORD) };
        let output = security(&["default-keychain", "-d", "user"]);
        let default = output.trim().trim_matches('"');
        assert_eq!(
            default, keychain.path,
            "the default keychain is not the test's: run this through \
             scripts/os-keyring-test.sh"
        );
        assert!(!default.ends_with("/login.keychain-db"), "{default} is a login keychain");
        keychain
    }

    impl Keychain {
        /// Locks the keychain until the returned value is dropped.
        pub fn lock(&self) -> Locked<'_> {
            security(&["lock-keychain", &self.path]);
            Locked(self)
        }
    }

    pub struct Locked<'a>(&'a Keychain);

    impl Drop for Locked<'_> {
        fn drop(&mut self) {
            let Keychain { path, password } = self.0;
            let unlocked = Command::new("security")
                .args(["unlock-keychain", "-p", password, path])
                .status()
                .is_ok_and(|status| status.success());
            if !unlocked {
                eprintln!("could not unlock the test's keychain");
            }
        }
    }

    fn security(args: &[&str]) -> String {
        let output = Command::new("security").args(args).output().unwrap();
        assert!(output.status.success(), "security {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// The real input tool (`src-tauri/examples/real_input.swift`), compiled
    /// into a temp folder before the call it answers starts its clock.
    pub struct RealInput {
        tool: PathBuf,
        _dir: TempDir,
    }

    impl RealInput {
        pub fn build() -> Self {
            let dir = TempDir::new().unwrap();
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/real_input.swift");
            let tool = dir.path().join("real_input");
            let status = Command::new("swiftc").arg("-O").arg("-o").arg(&tool).arg(source).status();
            assert!(status.is_ok_and(|status| status.success()), "swiftc real_input.swift");
            Self { tool, _dir: dir }
        }

        /// Presses Cancel in the prompt macOS (SecurityAgent) shows to unlock the
        /// keychain while `call` waits on it. False if `call` ended with no prompt.
        pub fn cancel_the_unlock_prompt(&self, call: &mut Call) -> bool {
            let deadline = Instant::now() + LIMIT;
            while Instant::now() < deadline && !call.finished() {
                let agent = Command::new("pgrep").args(["-x", "SecurityAgent"]).output().unwrap();
                for pid in String::from_utf8_lossy(&agent.stdout).split_whitespace() {
                    let pressed =
                        Command::new(&self.tool).args(["press", pid, "Cancel"]).output().unwrap();
                    if String::from_utf8_lossy(&pressed.stdout).trim() == "pressed" {
                        return true;
                    }
                }
                thread::sleep(Duration::from_millis(200));
            }
            false
        }
    }
}
