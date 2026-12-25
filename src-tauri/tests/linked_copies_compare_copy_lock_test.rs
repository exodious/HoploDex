//! A screen lock that leaves the database open while a comparison is still
//! copying the other file (042 FR-025).

use crate::support::{self, passphrase, test_session};

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::models::database::LockSettingsInput;
use hoplodex_lib::services::link;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::lifecycle;
use tempfile::TempDir;

/// Whether the comparison's scratch copy is in `dir`.
fn has_scratch_copy(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .any(|entry| entry.file_name().to_string_lossy().starts_with(".compare-"))
}

// 042 FR-025, 003 FR-037: the copy stops where it is, rather than running to
// its end before the lock is seen.
#[test]
fn a_screen_lock_stops_the_copy_of_a_file_to_compare() {
    let dir = TempDir::new().unwrap();
    let (session, _) = test_session(&dir.path().join("opened-documents"));
    let session = Arc::new(session);
    let machine = Arc::new(MachineSettings::load(dir.path()).unwrap());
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
    // Many blocks; nothing reads it as a database first.
    let other = dir.path().join("Other.hoplodex");
    std::fs::File::create(&other).unwrap().set_len(16 << 20).unwrap();

    // The lock lands while the copy is held after its first block.
    let blocks = Rc::new(Cell::new(0));
    let _hook = {
        let (blocks, session) = (Rc::clone(&blocks), Arc::clone(&session));
        let machine = Arc::clone(&machine);
        link::testing::run_at(link::testing::Step::ComparisonBlockCopied, move || {
            blocks.set(blocks.get() + 1);
            if blocks.get() == 1 {
                lifecycle::screen_locked(&session, &machine);
            }
        })
    };
    let compared =
        linked::compare_other_copy(&session, session.current_id(), &other, &passphrase());

    assert_eq!(compared.expect_err("the lock stops it").code, "LINK_CANCELED");
    assert_eq!(blocks.get(), 1, "another block was copied after the lock");
    assert!(session.wait_restore_drops(Duration::from_secs(30)));
    assert!(!has_scratch_copy(dir.path()));
}
