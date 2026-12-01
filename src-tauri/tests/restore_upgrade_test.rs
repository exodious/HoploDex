//! A backup in an older layout, read for a restore (031 FR-005, research.md
//! §2). The stored release database is opened and upgraded as the app does,
//! which leaves a real older-layout backup of it (the one made before the
//! upgrade); that backup is then read through a temporary upgraded copy. A
//! test program of its own, as `release_upgrade_test` is: the stored databases
//! are keyed with the pinned KDF, which a `test-kdf` build can use only for a
//! whole process.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::restore::ops as restore;
use hoplodex_lib::models::restore::{Kind, RestoreTarget};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::passphrase_dialog::{
    Answer, DialogWindow, Event, PassphraseDialog, Request, Retry,
};
use hoplodex_lib::services::restore::source;
use hoplodex_lib::session::lifecycle;
use sha2::{Digest, Sha256};
use support::{ManualClock, one_at_a_time_with_the_real_kdf as one_at_a_time, test_session_at};
use tempfile::TempDir;

const PASSPHRASE: &str = "release fixture 0.1.1";

/// Types `PASSPHRASE` once, whenever asked.
struct Types(Mutex<u32>);

struct Window;

impl DialogWindow for Window {
    fn retry(&self, _: &Retry) {}
    fn close(&self) {}
}

impl PassphraseDialog for Types {
    fn open(&self, _: &Request, events: Sender<Event>) -> Result<Box<dyn DialogWindow>, String> {
        *self.0.lock().unwrap() += 1;
        let _ = events.send(Event::Submitted(Answer {
            passphrase: Passphrase::from_typed(PASSPHRASE),
            current: None,
        }));
        Ok(Box::new(Window))
    }
}

fn digest(path: &Path) -> String {
    format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).map(|e| e.map(|e| e.unwrap().path()).collect()).unwrap_or_default()
}

// 031 FR-005: the older-layout backup is read through a temporary copy that is
// upgraded and encrypted, never written back, and securely deleted at close.
#[test]
fn an_older_layout_backup_is_read_through_a_temporary_copy() {
    let _serial = one_at_a_time();
    let config = TempDir::new().unwrap();
    let (session, _events) = test_session_at(
        &config.path().join("opened-documents"),
        ManualClock::at("2026-10-01T10:00:00+00:00"),
    );
    let machine = MachineSettings::load(config.path()).unwrap();
    let dir = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let path = dir.path().join("Older.hoplodex");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/releases/0.1.1.hoplodex"),
        &path,
    )
    .unwrap();
    let typed = Passphrase::from_input(PASSPHRASE.to_owned());
    let refused = lifecycle::open(&session, &machine, &path, &typed, false).unwrap_err();
    assert_eq!(refused.code, "UPGRADE_NEEDED");
    let awaiting = refused.details.as_deref().unwrap()["awaitingId"].as_u64().unwrap();
    databases::upgrade_database(&session, &machine, awaiting, None).unwrap();
    let id = session.current_id();
    // The stored database keeps unsaved changes from "last time": let them go.
    databases::resolve_pending_changes(
        &session,
        id,
        hoplodex_lib::models::database::PendingAction::Discard,
    )
    .unwrap();
    let backup = files_in(&dir.path().join("HoploDex backups"))
        .into_iter()
        .find(|p| p.to_string_lossy().contains(" before "))
        .expect("the upgrade made a backup first");
    let before = digest(&backup);
    // The upgraded database's first firearm, edited after the backup.
    let firearm: i64 = session
        .read(id, |conn| {
            Ok(conn.query_row("SELECT min(id) FROM firearms", [], |r| r.get(0)).unwrap())
        })
        .unwrap();
    session
        .write(id, |conn| {
            let mut input = hoplodex_lib::models::firearm::FirearmInput::from(
                &firearms::get_firearm(conn, firearm)?,
            );
            input.notes = Some("edited after the backup".into());
            firearms::update_firearm(conn, firearm, &input, true)
        })
        .unwrap();
    let dialog = Types(Mutex::new(0));

    let info = restore::open_restore_source(
        &session,
        id,
        &machine,
        &dialog,
        scratch.path(),
        &backup.to_string_lossy(),
    )
    .unwrap();

    assert!(info.upgraded, "it was read through an upgraded copy");
    assert_eq!(files_in(scratch.path()).len(), 1, "one temporary copy while open");
    let comparison = restore::compare_restore(
        &session,
        id,
        info.source_id,
        &RestoreTarget { kind: Kind::Firearm, record_id: Some(firearm), backup_id: None },
    )
    .unwrap();
    assert!(comparison.held_in_backup);
    assert!(
        comparison.differences.iter().any(|d| d.key == "field:notes"),
        "the edit made after the backup is a difference"
    );
    restore::close_restore_sources(&session, id).unwrap();
    assert!(files_in(scratch.path()).is_empty(), "the copy is deleted at close");
    assert_eq!(digest(&backup), before, "the backup itself was never written");
}

// 031 research.md §2: a copy a killed run left is removed at the next start.
#[test]
fn a_leftover_copy_is_swept_at_the_next_start() {
    let scratch = TempDir::new().unwrap();
    let leftover = scratch.path().join("abcdef.hoplodex");
    fs::write(&leftover, b"left behind").unwrap();

    source::sweep(scratch.path());

    assert!(!leftover.exists());
}
