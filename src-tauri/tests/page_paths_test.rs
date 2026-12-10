//! A database or backup path the page names is looked up only when Rust
//! already holds it: the user's pick, the recent list, or the database's
//! backup folder (code scanning alert
//! paths/cwe-73/src-tauri/src/session/grants.rs#is_server_or_device). A
//! look-up can contact a host named in the path, so a refusal is made without
//! one. Real SQLCipher files in temp directories.

use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::backups::ops as backups_ops;
use hoplodex_lib::commands::databases::ops;
use hoplodex_lib::commands::import_database::ops as import_db;
use hoplodex_lib::models::database::{CloseReason, RecentDatabase};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::grants::PickKind;
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, SessionId, lifecycle};
use support::{ManualClock, TEST_PASSPHRASE, TestEvents, passphrase, test_session_at};
use tempfile::TempDir;

struct World {
    dir: TempDir,
    config: TempDir,
    machine: MachineSettings,
    session: Session,
    _events: Arc<TestEvents>,
    clock: Arc<ManualClock>,
}

impl World {
    fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-12-09T09:00:00-05:00");
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        Self {
            dir: TempDir::new().unwrap(),
            machine: MachineSettings::load(config.path()).unwrap(),
            config,
            session,
            _events: events,
            clock,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(format!("{name}.hoplodex"))
    }

    /// Creates `name` and leaves it open.
    fn create(&self, name: &str) {
        lifecycle::create(&self.session, &self.machine, &self.path(name), &passphrase()).unwrap();
    }

    fn close(&self) {
        lifecycle::close_normal(
            &self.session,
            self.session.current_id(),
            &self.machine,
            CloseReason::Closed,
        )
        .unwrap();
        self.clock.advance(jiff::SignedDuration::from_mins(1));
    }

    fn pick(&self, path: &Path) {
        self.session.hold_pick(SessionId::NONE, PickKind::DatabaseFile, path.to_owned()).unwrap();
    }

    fn locate(&self, path: &Path, new_path: &Path) -> Result<RecentDatabase, CommandError> {
        ops::locate_database(
            &self.session,
            &self.machine,
            &path.to_string_lossy(),
            &new_path.to_string_lossy(),
            &Reach::Unconfined,
        )
    }

    /// `open_database` as the command runs it, with a dialog that would type
    /// the right passphrase if asked. Says whether it was.
    fn open_requested(&self, path: &Path, use_saved: bool) -> (Result<(), CommandError>, bool) {
        let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
        let opened = ops::open_database_requested(
            &self.session,
            &self.machine,
            &ScriptedDialog(Arc::clone(&script)),
            &path.to_string_lossy(),
            use_saved,
            false,
            false,
        );
        (opened.map(|_| ()), !script.asked().is_empty())
    }

    /// The chooser's row for `path`.
    fn listed(&self, machine: &MachineSettings, path: &Path) -> RecentDatabase {
        ops::chooser_state(&self.session, machine, None, None, &Reach::Unconfined)
            .recent
            .into_iter()
            .find(|row| row.path == path.to_string_lossy())
            .expect("the entry is listed")
    }

    /// `machine.json` as a version before this rule wrote it after
    /// `locate_database`: re-located, with nothing saying the user picked the
    /// path, which may be one the page named.
    fn relocated_by_an_older_version(&mut self, path: &Path) {
        let file = self.config.path().join("machine.json");
        let mut json: serde_json::Value =
            serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let entry = json["recentDatabases"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|entry| entry["path"] == path.to_string_lossy().as_ref())
            .expect("the entry is in machine.json")
            .as_object_mut()
            .unwrap();
        entry.remove("picked");
        entry.insert("located".to_owned(), true.into());
        fs::write(&file, serde_json::to_vec(&json).unwrap()).unwrap();
        self.machine = MachineSettings::load(self.config.path()).unwrap();
    }
}

#[test]
fn locate_takes_no_path_the_user_didnt_pick() {
    let world = World::new();
    world.create("Mine");
    world.close();
    let existing = world.path("Elsewhere");
    fs::copy(world.path("Mine"), &existing).unwrap();
    let missing = world.dir.path().join("data.example.invalid").join("Mine.hoplodex");
    let before = world.machine.recent();

    for named in [&existing, &missing] {
        let refused = world.locate(&world.path("Mine"), named).map(|row| row.path).unwrap_err();
        assert_eq!(refused.code, "VALIDATION_ERROR", "{}", named.display());
        assert_eq!(world.machine.recent(), before, "nothing is stored");
    }
}

#[test]
fn open_takes_no_path_that_is_neither_listed_nor_picked() {
    let world = World::new();
    world.create("Mine");
    world.close();
    ops::remove_recent_database(&world.machine, &world.path("Mine").to_string_lossy());
    let missing = world.dir.path().join("data.example.invalid").join("Mine.hoplodex");

    for named in [world.path("Mine"), missing] {
        for use_saved in [false, true] {
            let (opened, asked) = world.open_requested(&named, use_saved);
            assert_eq!(opened.unwrap_err().code, "VALIDATION_ERROR", "{}", named.display());
            assert!(!asked, "refused before anything looks at it");
            assert!(!world.session.is_open());
        }
    }
}

#[test]
fn an_entry_an_older_version_relocated_is_not_looked_up_until_picked() {
    let mut world = World::new();
    world.create("Theirs");
    world.close();
    world.create("Mine");
    world.close();
    let theirs = world.path("Theirs");
    world.relocated_by_an_older_version(&theirs);

    // The file is there, so only not looking can call it unavailable.
    assert!(theirs.is_file());
    assert!(!world.listed(&world.machine, &theirs).available);

    let (opened, asked) = world.open_requested(&theirs, false);
    assert_eq!(opened.unwrap_err().code, "VALIDATION_ERROR");
    assert!(!asked);

    let (opened, _) = world.open_requested(&world.path("Mine"), false);
    opened.unwrap();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    let refused = import_db::open_import_source(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &ScriptedDialog(Arc::clone(&script)),
        world.config.path(),
        &theirs.to_string_lossy(),
    )
    .map(|_| ())
    .unwrap_err();
    assert_eq!(refused.code, "NOT_FOUND");
    assert!(script.asked().is_empty());
    world.close();

    // Locate… on the same file puts it right.
    world.pick(&theirs);
    assert!(world.locate(&theirs, &theirs).unwrap().available);
    assert!(world.listed(&world.machine, &theirs).available);
}

#[test]
fn a_picked_location_is_listed_opened_and_keeps_its_passphrase_mark() {
    let world = World::new();
    world.create("Mine");
    let id = world
        .session
        .inspect(world.session.current_id(), |open| Ok(open.database_id.clone()))
        .unwrap();
    world.close();
    world.machine.set_passphrase_saved(&world.path("Mine"), &id, true);
    let found = world.path("Found");
    fs::rename(world.path("Mine"), &found).unwrap();

    world.pick(&found);
    let located = world.locate(&world.path("Mine"), &found).unwrap();

    assert!(located.available);
    assert!(located.passphrase_saved);
    // It stays so over a restart, before it has ever opened there.
    let restarted = MachineSettings::load(world.config.path()).unwrap();
    assert!(world.listed(&restarted, &found).available);

    let (opened, asked) = world.open_requested(&found, false);
    opened.unwrap();
    assert!(asked);
    world.close();
}

#[test]
fn a_backup_outside_the_databases_backup_folder_is_refused_before_its_passphrase() {
    let world = World::new();
    world.create("Mine");
    world.close();
    world.create("Other");
    let id = world.session.current_id();
    // A backup is made only at a close after a change.
    world
        .session
        .write(id, |conn| {
            hoplodex_lib::commands::firearms::ops::create_firearm(
                conn,
                &support::firearm("Colt", "Python", "A1"),
                false,
                None,
            )
            .map(|_| ())
        })
        .unwrap();
    let database_id = world.session.inspect(id, |open| Ok(open.database_id.clone())).unwrap();
    world.close();
    let (opened, _) = world.open_requested(&world.path("Other"), false);
    opened.unwrap();
    let folder = world.dir.path().join("HoploDex backups");
    let own = hoplodex_lib::services::backups::list(&folder, &database_id).unwrap()[0].path.clone();
    let outside = world.dir.path().join("copy.hoplodex-backup");
    fs::copy(&own, &outside).unwrap();
    let check = |backup: &str| {
        let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
        let checked = backups_ops::check_backup_typed(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(&script)),
            backup,
            Target::Open(world.session.current_id()),
        );
        (checked.map(|_| ()), !script.asked().is_empty())
    };

    let (checked, asked) = check(&outside.to_string_lossy());
    assert_eq!(checked.unwrap_err().code, "VALIDATION_ERROR");
    assert!(!asked, "refused before the passphrase is asked for");

    let (checked, asked) = check(&own);
    checked.unwrap();
    assert!(asked);
}

#[test]
fn a_named_database_is_known_only_from_the_recent_list() {
    let world = World::new();
    world.create("Mine");
    world.close();
    let unlisted = world.path("Unlisted");
    fs::copy(world.path("Mine"), &unlisted).unwrap();

    ops::known_location(&world.machine, &world.path("Mine").to_string_lossy()).unwrap();
    for named in [
        unlisted.to_string_lossy().as_ref(),
        "/data.example.invalid/Mine.hoplodex",
        r"\\server\share\Mine.hoplodex",
    ] {
        let refused = ops::known_location(&world.machine, named).unwrap_err();
        assert_eq!(refused.code, "VALIDATION_ERROR", "{named}");
    }
}
