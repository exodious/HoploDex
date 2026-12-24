//! A screen lock that leaves the database open while a comparison is still
//! copying the other file (042 FR-025).

use crate::support::{self, passphrase, test_session};

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::models::database::LockSettingsInput;
use hoplodex_lib::services::link;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::lifecycle;
use tempfile::TempDir;

/// The length of the comparison's scratch copy in `dir`, if there is one.
fn copied_bytes(dir: &Path) -> Option<u64> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with(".compare-"))
        // Not the entry's own: Windows leaves a listing's size at 0 while the
        // file is still being written.
        .and_then(|entry| std::fs::metadata(entry.path()).ok())
        .map(|meta| meta.len())
}

// 042 FR-025, 003 FR-037: the copy stops where it is, rather than running to
// its end before the lock is seen.
#[test]
fn a_screen_lock_stops_the_copy_of_a_file_to_compare() {
    let dir = TempDir::new().unwrap();
    let (session, _) = test_session(&dir.path().join("opened-documents"));
    let session = Arc::new(session);
    let machine = MachineSettings::load(dir.path()).unwrap();
    let path = dir.path().join("Mine.hoplodex");
    lifecycle::create(&session, &machine, &path, &passphrase()).unwrap();
    session
        .write(session.current_id(), |conn| {
            support::answer_photo_storage(conn);
            Ok(())
        })
        .unwrap();
    databases::update_lock_settings(
        &session,
        session.current_id(),
        &machine,
        &LockSettingsInput { idle_minutes: 30, on_screen_lock: false },
    )
    .unwrap();
    // Big enough to be locked partway; nothing reads it as a database first.
    let other = dir.path().join("Other.hoplodex");
    std::fs::File::create(&other).unwrap().set_len(256 << 20).unwrap();

    let whole_copy_made = Rc::new(Cell::new(false));
    let made = Rc::clone(&whole_copy_made);
    let _hook =
        link::testing::run_at(link::testing::Step::ComparisonCopied, move || made.set(true));
    let ended = AtomicBool::new(false);
    let compared = std::thread::scope(|scope| {
        scope.spawn(|| {
            while copied_bytes(dir.path()).is_none_or(|bytes| bytes == 0) {
                if ended.load(Ordering::SeqCst) {
                    return;
                }
                std::hint::spin_loop();
            }
            lifecycle::screen_locked(&session, &machine);
        });
        let compared =
            linked::compare_other_copy(&session, session.current_id(), &other, &passphrase());
        ended.store(true, Ordering::SeqCst);
        compared
    });

    assert_eq!(compared.expect_err("the lock stops it").code, "LINK_CANCELED");
    assert!(!whole_copy_made.get(), "the copy ran to its end");
    assert!(session.wait_restore_drops(Duration::from_secs(30)));
    assert_eq!(copied_bytes(dir.path()), None);
}
