//! Photo adds queued behind each other must not hold the threads the other
//! commands (lock, quit) run on. Real SQLCipher file in a temp directory; the
//! real `add_photo` and `list_photos` commands, on a runtime held to two
//! worker threads, as the app is on a computer with two CPUs.

use crate::support::{self, passphrase, sample_png_bytes};

use std::sync::mpsc;
use std::time::Duration;

use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::photos::ops::DECODING;
use hoplodex_lib::commands::photos::{self};
use hoplodex_lib::ipc::ScopedSession;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::lifecycle;
use hoplodex_lib::session::scoped::ScopedSession as Scoped;
use tempfile::TempDir;

/// More adds than the runtime has worker threads.
const ADDS: usize = 4;

#[test]
fn another_command_runs_while_photo_adds_are_queued() {
    let config = TempDir::new().unwrap();
    let dir = TempDir::new().unwrap();
    let (session, _events) = support::test_session(&config.path().join("opened-documents"));
    let machine = MachineSettings::load(config.path()).unwrap();
    lifecycle::create(&session, &machine, &dir.path().join("queue.hoplodex"), &passphrase())
        .unwrap();
    let id = session.current_id();
    let owner = session
        .write(id, |conn| {
            support::answer_photo_storage(conn);
            let firearm = firearms::create_firearm(
                conn,
                &support::firearm("Colt", "Python", "QUEUE-1"),
                false,
                None,
            )?;
            Ok(RecordRef::Firearm(firearm.id))
        })
        .unwrap();
    let scoped = || ScopedSession(Scoped { session: session.clone(), id });

    // Declared before the guard, so that if the test fails, the guard is
    // dropped first and the adds can finish before the runtime is.
    let runtime =
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let decoding = DECODING.lock().unwrap();

    // Each add now waits for the decode lock, as it would behind a slow decode.
    let (added, adds_done) = mpsc::channel();
    for n in 0..ADDS {
        let (added, scoped) = (added.clone(), scoped());
        runtime.spawn(async move {
            let name = format!("queued-{n}.png");
            let _ = added.send(photos::add_photo(owner, sample_png_bytes(), name, scoped).await);
        });
    }

    // Queued behind them, as the lock is. Waiting is only a bound for the
    // failing case: when the commands share the threads, this never answers.
    let (listed, listed_back) = mpsc::channel();
    let scoped_list = scoped();
    runtime.spawn(async move {
        let _ = listed.send(photos::list_photos(owner, scoped_list).await);
    });
    let listed = listed_back
        .recv_timeout(Duration::from_secs(10))
        .expect("a command waited behind the queued photo adds");
    assert!(listed.unwrap().is_empty(), "nothing is added while the decode lock is held");

    drop(decoding);
    for _ in 0..ADDS {
        adds_done.recv_timeout(Duration::from_secs(60)).expect("an add finished").unwrap();
    }
    let stored = session.read(id, |conn| photos::ops::list_photos(conn, owner)).unwrap();
    assert_eq!(stored.len(), ADDS, "every queued add stored its photo");
}
