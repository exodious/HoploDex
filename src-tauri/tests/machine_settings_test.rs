//! `machine.json`, the machine-local settings file (003 research.md §6, §11;
//! 003 data-model.md "Machine-local"). Every case uses a temp config directory,
//! never the real one.

use std::fs;
use std::path::{Path, PathBuf};

use hoplodex_lib::models::database::{
    BackupFailureReason, ChooserNotice, LockSettings, OperationKind,
};
use hoplodex_lib::models::document_opening::DocumentOpening;
use hoplodex_lib::models::troubleshooting_log::LogChoice;
use hoplodex_lib::services::backups;
use hoplodex_lib::services::machine_settings::{
    MachineSettings, UnfinishedBackup, UnfinishedBackupMove,
};
use tempfile::TempDir;

fn names(settings: &MachineSettings) -> Vec<String> {
    settings.recent().into_iter().map(|r| r.name).collect()
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn the_first_load_makes_a_machine_id_that_stays_the_same() {
    let config = TempDir::new().unwrap();

    let first = MachineSettings::load(config.path()).unwrap().machine_id();
    let again = MachineSettings::load(config.path()).unwrap().machine_id();

    assert_eq!(first.len(), 32);
    assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(first, again);
    assert!(config.path().join("machine.json").exists());
}

#[test]
fn a_missing_config_directory_is_created() {
    let config = TempDir::new().unwrap();
    let nested = config.path().join("a").join("io.github.exodious.HoploDex");

    let settings = MachineSettings::load(&nested).unwrap();

    assert_eq!(settings.machine_id().len(), 32);
    assert!(nested.join("machine.json").exists());
}

#[test]
fn the_identity_names_this_computer() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();

    let identity = settings.identity();

    assert_eq!(identity.id, settings.machine_id());
    assert!(!identity.display_name.is_empty());
    assert!(!identity.display_name.ends_with(".local"));
}

// 003 US2-3
#[test]
fn touch_recent_keeps_the_most_recent_first_and_refreshes_the_name() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let a = PathBuf::from("/data/A.hoplodex");
    let b = PathBuf::from("/data/B.hoplodex");

    settings.touch_recent(&a, "A", "a".repeat(32).as_str(), Path::new("/data/HoploDex backups"));
    settings.touch_recent(&b, "B", "b".repeat(32).as_str(), Path::new("/data/HoploDex backups"));
    assert_eq!(names(&settings), ["B", "A"]);

    settings.touch_recent(&a, "A renamed", "a".repeat(32).as_str(), Path::new("/elsewhere"));

    let recent = MachineSettings::load(config.path()).unwrap().recent();
    assert_eq!(recent.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["A renamed", "B"]);
    assert_eq!(recent[0].path, a);
    assert_eq!(recent[0].database_id.as_deref(), Some("a".repeat(32).as_str()));
    assert_eq!(recent[0].backup_folder.as_deref(), Some(Path::new("/elsewhere")));
    assert!(!recent[0].passphrase_saved);
    assert!(recent[0].last_opened_at >= recent[1].last_opened_at);
}

#[test]
fn writes_leave_no_temporary_file_behind() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();

    settings.touch_recent(Path::new("/x.hoplodex"), "x", &"c".repeat(32), Path::new("/b"));
    settings.push_notice(ChooserNotice::PendingChangesLost { database_path: "/x.hoplodex".into() });

    assert_eq!(files_in(config.path()), ["machine.json"]);
}

#[test]
fn a_corrupt_file_is_set_aside_and_a_fresh_one_started() {
    let config = TempDir::new().unwrap();
    let path = config.path().join("machine.json");
    fs::write(&path, b"{ this is not json").unwrap();

    let settings = MachineSettings::load(config.path()).unwrap();

    assert!(settings.recent().is_empty());
    assert_eq!(settings.machine_id().len(), 32);
    assert_eq!(fs::read(config.path().join("machine.json.bad")).unwrap(), b"{ this is not json");
    let fresh: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(fresh["version"], 1);
}

#[test]
fn notices_are_returned_once() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let stopped = ChooserNotice::OperationStopped {
        database_path: "/x.hoplodex".into(),
        operation: OperationKind::Import,
        imported_count: Some(12),
        deleted_count: None,
        undecided_count: Some(3),
        unmounted_count: Some(1),
        left_behind_count: None,
        folder: None,
        by_lock: None,
    };
    settings.push_notice(stopped.clone());

    // Notices survive a restart until they are shown.
    let reloaded = MachineSettings::load(config.path()).unwrap();
    assert_eq!(reloaded.take_notices(), vec![stopped]);
    assert!(reloaded.take_notices().is_empty());
    assert!(MachineSettings::load(config.path()).unwrap().take_notices().is_empty());
}

#[test]
fn the_file_uses_the_documented_shape() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    settings.touch_recent(Path::new("/x.hoplodex"), "x", &"d".repeat(32), Path::new("/b"));
    settings.push_notice(ChooserNotice::OperationStopped {
        database_path: "/x.hoplodex".into(),
        operation: OperationKind::Import,
        imported_count: None,
        deleted_count: None,
        undecided_count: None,
        unmounted_count: None,
        left_behind_count: None,
        folder: None,
        by_lock: None,
    });

    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(config.path().join("machine.json")).unwrap()).unwrap();

    assert_eq!(json["version"], 1);
    assert!(json["machineId"].is_string());
    let entry = &json["recentDatabases"][0];
    assert_eq!(entry["path"], "/x.hoplodex");
    assert_eq!(entry["name"], "x");
    assert!(entry["lastOpenedAt"].is_string());
    assert_eq!(entry["databaseId"], "d".repeat(32));
    assert_eq!(entry["backupFolder"], "/b");
    assert_eq!(entry["passphraseSaved"], false);
    assert!(json["unfinishedBackup"].is_null());
    assert_eq!(
        json["notices"][0],
        serde_json::json!({
            "kind": "operationStopped", "databasePath": "/x.hoplodex", "operation": "import"
        })
    );
}

#[test]
fn an_unfinished_backup_survives_a_reload_until_cleared() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let record = UnfinishedBackup {
        database_path: "/data/A.hoplodex".into(),
        partial_path: "/data/HoploDex backups/A 2026-09-26 101500 abcd1234.hoplodex.partial".into(),
        started_at: "2026-09-26T10:15:00Z".into(),
        before_upgrade: false,
    };

    settings.set_unfinished_backup(record.clone());
    assert_eq!(MachineSettings::load(config.path()).unwrap().unfinished_backup(), Some(record));

    settings.clear_unfinished_backup();
    assert_eq!(MachineSettings::load(config.path()).unwrap().unfinished_backup(), None);
}

#[test]
fn an_unfinished_backup_move_survives_a_reload_until_cleared() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let record = UnfinishedBackupMove {
        database_path: "/data/A.hoplodex".into(),
        database_id: "a".repeat(32),
        from_folder: "/data/HoploDex backups".into(),
        partial_path: None,
    };
    let partial = Path::new("/usb/backups/A 2026-09-26 101500 aaaaaaaa.hoplodex.partial");

    settings.set_unfinished_backup_move(record.clone());
    assert_eq!(
        MachineSettings::load(config.path()).unwrap().unfinished_backup_move(),
        Some(record.clone())
    );
    settings.set_unfinished_backup_move_partial(Some(partial));
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(config.path().join("machine.json")).unwrap()).unwrap();
    assert_eq!(
        json["unfinishedBackupMove"],
        serde_json::json!({
            "databasePath": "/data/A.hoplodex",
            "databaseId": "a".repeat(32),
            "fromFolder": "/data/HoploDex backups",
            "partialPath": partial,
        })
    );
    settings.set_unfinished_backup_move_partial(None);
    assert_eq!(
        MachineSettings::load(config.path()).unwrap().unfinished_backup_move(),
        Some(record)
    );

    settings.clear_unfinished_backup_move();
    assert_eq!(MachineSettings::load(config.path()).unwrap().unfinished_backup_move(), None);
}

#[test]
fn saving_a_backup_location_updates_only_the_cached_folder() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let a = Path::new("/data/A.hoplodex");
    settings.touch_recent(a, "A", &"a".repeat(32), Path::new("/data/HoploDex backups"));
    let before = settings.recent_entry(a).unwrap();

    settings.set_backup_folder(a, Path::new("/usb/backups"));
    settings.set_backup_folder(Path::new("/not/listed.hoplodex"), Path::new("/x"));

    let after = MachineSettings::load(config.path()).unwrap().recent();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].backup_folder.as_deref(), Some(Path::new("/usb/backups")));
    assert_eq!(after[0].last_opened_at, before.last_opened_at);
}

// Code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder
#[test]
fn a_stored_backup_location_is_used_only_once_it_is_chosen_here_for_that_database() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let (a, b) = ("a".repeat(32), "b".repeat(32));
    assert_eq!(settings.backup_location(&a, "/usb/backups"), "default");
    assert_eq!(settings.backup_location(&a, "default"), "default");

    settings.set_backup_location_chosen(&a, "/usb/backups");

    let settings = MachineSettings::load(config.path()).unwrap();
    assert_eq!(settings.backup_location(&a, "/usb/backups"), "/usb/backups");
    assert_eq!(settings.backup_location(&a, "/elsewhere"), "default", "only what was chosen");
    assert_eq!(settings.backup_location(&b, "/usb/backups"), "default", "only for that database");
    // Every location chosen here stays chosen, whatever is chosen after it,
    // since a restore can bring an earlier one back.
    settings.set_backup_location_chosen(&a, "/elsewhere");
    settings.set_backup_location_chosen(&a, "default");
    let settings = MachineSettings::load(config.path()).unwrap();
    assert_eq!(settings.backup_location(&a, "/usb/backups"), "/usb/backups");
    assert_eq!(settings.backup_location(&a, "/elsewhere"), "/elsewhere");
    assert_eq!(settings.backup_location(&a, "default"), "default");
    assert_eq!(settings.backup_location(&b, "/elsewhere"), "default");
}

// Code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder
#[test]
fn a_file_without_readable_backup_locations_forgets_its_cached_custom_backup_folders_once() {
    let entry = |name: &str, id: &str, folder: &str| {
        serde_json::json!({
            "path": format!("/data/{name}.hoplodex"), "name": name,
            "lastOpenedAt": "2026-09-25T12:30:05Z", "databaseId": id.repeat(32),
            "backupFolder": folder, "passphraseSaved": false,
        })
    };
    // Written by an earlier version, and in a shape this version can't read,
    // which is read as absent, not as a corrupt file.
    // (`madeBackups` unreadable too: as empty, not a corrupt file.)
    for backup_locations in [None, Some(serde_json::json!(["/server/share/x"]))] {
        let config = TempDir::new().unwrap();
        let mut file = serde_json::json!({
            "version": 1, "machineId": "0123456789abcdef0123456789abcdef",
            "recentDatabases": [
                entry("A", "a", "/data/HoploDex backups"),
                entry("B", "b", "/server/share/x"),
            ],
        });
        if let Some(value) = backup_locations {
            file["backupLocations"] = value;
            file["madeBackups"] = serde_json::json!({ "not": "a list" });
        }
        fs::write(config.path().join("machine.json"), file.to_string()).unwrap();

        let settings = MachineSettings::load(config.path()).unwrap();

        assert!(!config.path().join("machine.json.bad").exists());
        let folders: Vec<Option<PathBuf>> =
            settings.recent().into_iter().map(|entry| entry.backup_folder).collect();
        assert_eq!(folders, [Some(PathBuf::from("/data/HoploDex backups")), None]);
        // Once: what is cached from now on was resolved on this computer.
        let b = Path::new("/data/B.hoplodex");
        settings.set_backup_folder(b, Path::new("/usb/backups"));
        let reloaded = MachineSettings::load(config.path()).unwrap();
        assert_eq!(
            reloaded.recent_entry(b).unwrap().backup_folder.as_deref(),
            Some(Path::new("/usb/backups"))
        );
    }
}

// Code scanning alert database-files/cwe-639/src-tauri/src/services/backups.rs#rotate
#[test]
fn the_backups_made_here_stay_recorded_for_that_path_and_id_only() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let (a, copy) = (Path::new("/data/A.hoplodex"), Path::new("/data/Copy.hoplodex"));
    let id = "a".repeat(32);
    // Before the database is listed here: a backup before its first upgrade.
    settings.record_backup_made(a, &id, "A 2026-09-25 143005 aaaaaaaa before 0.2.0.hoplodex");
    settings.touch_recent(a, "A", &id, Path::new("/data/HoploDex backups"));
    settings.record_backup_made(a, &id, "A 2026-09-26 143005 aaaaaaaa.hoplodex");
    let both = settings.made_backups(a, &id);
    assert_eq!(both.len(), 2);

    // Another path with the same id, or the same path with another id, has none.
    assert!(settings.made_backups(copy, &id).is_empty());
    assert!(settings.made_backups(a, &"b".repeat(32)).is_empty());
    // Removed from the recent list and opened again, it keeps them.
    settings.remove_recent(a);
    settings.touch_recent(a, "A", &id, Path::new("/data/HoploDex backups"));
    let reloaded = MachineSettings::load(config.path()).unwrap();
    assert_eq!(reloaded.made_backups(a, &id), both);
    // Located elsewhere, they stay with the path they were made for: the file
    // found there is not trusted with them.
    let found = Path::new("/usb/A.hoplodex");
    reloaded.locate_recent(a, found).unwrap();
    assert!(reloaded.made_backups(found, &id).is_empty());
    assert_eq!(reloaded.made_backups(a, &id), both);
    // What rotation deleted is forgotten.
    reloaded.keep_made_backups(a, &id, |name| name.contains("before"));
    assert_eq!(reloaded.made_backups(a, &id), [both[0].clone()]);
}

// --- 003 US2 ----------------------------------------------------------------

#[test]
fn locate_replaces_the_path_and_keeps_everything_else() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let a = PathBuf::from("/data/A.hoplodex");
    let b = PathBuf::from("/data/B.hoplodex");
    settings.touch_recent(&a, "A", &"a".repeat(32), Path::new("/data/HoploDex backups"));
    settings.touch_recent(&b, "B", &"b".repeat(32), Path::new("/data/HoploDex backups"));
    let before = settings.recent();

    let located = settings.locate_recent(&a, Path::new("/usb/A.hoplodex")).unwrap();

    let recent = MachineSettings::load(config.path()).unwrap().recent();
    assert_eq!(recent.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
    assert_eq!(recent[1], located);
    assert_eq!(located.path, Path::new("/usb/A.hoplodex"));
    assert_eq!(located.name, before[1].name);
    assert_eq!(located.last_opened_at, before[1].last_opened_at);
    assert_eq!(located.database_id, before[1].database_id);
    assert_eq!(located.backup_folder, before[1].backup_folder);
    assert_eq!(located.passphrase_saved, before[1].passphrase_saved);
    assert!(!before[1].located);
    assert!(located.located, "marked until it opens at the new path");
    assert_eq!(settings.locate_recent(Path::new("/nowhere.hoplodex"), &a), None);
}

#[test]
fn an_open_at_the_located_path_clears_located() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let a = PathBuf::from("/data/A.hoplodex");
    let found = PathBuf::from("/usb/A.hoplodex");
    settings.touch_recent(&a, "A", &"a".repeat(32), Path::new("/data/HoploDex backups"));
    settings.locate_recent(&a, &found).unwrap();

    settings.touch_recent(&found, "A", &"a".repeat(32), Path::new("/usb/HoploDex backups"));

    let recent = MachineSettings::load(config.path()).unwrap().recent();
    assert_eq!(recent.len(), 1);
    assert!(!recent[0].located);
}

#[test]
fn locate_onto_a_path_already_listed_keeps_one_entry_for_it() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let a = PathBuf::from("/data/A.hoplodex");
    let b = PathBuf::from("/data/B.hoplodex");
    settings.touch_recent(&a, "A", &"a".repeat(32), Path::new("/b"));
    settings.touch_recent(&b, "B", &"b".repeat(32), Path::new("/b"));

    settings.locate_recent(&b, &a).unwrap();

    let recent = settings.recent();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].path, a);
    assert_eq!(recent[0].database_id.as_deref(), Some("b".repeat(32).as_str()));
}

// 003 US2-5
#[test]
fn remove_drops_only_the_entry_and_never_the_file() {
    let config = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let a = data.path().join("A.hoplodex");
    let b = data.path().join("B.hoplodex");
    fs::write(&a, b"database A").unwrap();
    settings.touch_recent(&a, "A", &"a".repeat(32), Path::new("/b"));
    settings.touch_recent(&b, "B", &"b".repeat(32), Path::new("/b"));

    assert!(settings.remove_recent(&a).is_some());
    assert!(settings.remove_recent(&a).is_none(), "already gone");

    assert_eq!(names(&MachineSettings::load(config.path()).unwrap()), ["B"]);
    assert_eq!(fs::read(&a).unwrap(), b"database A");
    assert_eq!(files_in(data.path()), ["A.hoplodex"]);
}

#[test]
fn documents_open_in_the_preview_until_the_setting_is_changed() {
    let config = TempDir::new().unwrap();

    // A fresh file reads the default (007 US3-1, FR-011).
    let settings = MachineSettings::load(config.path()).unwrap();
    assert_eq!(settings.document_opening(), DocumentOpening::Preview);

    // A set value survives a reload, and so does setting it back.
    settings.set_document_opening(DocumentOpening::External);
    let json = fs::read_to_string(config.path().join("machine.json")).unwrap();
    assert!(json.contains(r#""documentOpening": "external""#), "{json}");
    let reloaded = MachineSettings::load(config.path()).unwrap();
    assert_eq!(reloaded.document_opening(), DocumentOpening::External);
    reloaded.set_document_opening(DocumentOpening::Preview);
    let reloaded = MachineSettings::load(config.path()).unwrap();
    assert_eq!(reloaded.document_opening(), DocumentOpening::Preview);
}

#[test]
fn a_file_written_before_the_setting_existed_reads_preview_and_keeps_its_data() {
    let config = TempDir::new().unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    fs::write(
        config.path().join("machine.json"),
        format!(r#"{{"version":1,"machineId":"{id}","recentDatabases":[]}}"#),
    )
    .unwrap();

    let settings = MachineSettings::load(config.path()).unwrap();

    assert_eq!(settings.document_opening(), DocumentOpening::Preview);
    assert_eq!(settings.machine_id(), id);
    assert!(!config.path().join("machine.json.bad").exists());
}

// --- The PDF preview hold (007 T035, FR-003a) ------------------------------------------
//
// Assumed API (services::machine_settings, 007 T057): `pdf_preview_hold()` returns
// `None`, or `Some(hold)` with `hold.version: Option<String>` and
// `hold.leftovers: Vec<PathBuf>`; `hold_pdf_preview(version: &str)` sets the
// version; `add_hold_leftover(&Path)` and `drop_hold_leftover(&Path)` edit the
// leftovers; `clear_stale_hold(running: &str)` clears a version that differs
// from `running`, keeping the leftovers.

fn hold_json(config: &Path) -> serde_json::Value {
    let text = fs::read_to_string(config.join("machine.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap()["pdfPreviewHold"].clone()
}

#[test]
fn the_pdf_preview_hold_defaults_to_null() {
    let config = TempDir::new().unwrap();

    let settings = MachineSettings::load(config.path()).unwrap();

    assert!(settings.pdf_preview_hold().is_none());
    assert!(hold_json(config.path()).is_null());
}

#[test]
fn a_file_written_without_the_hold_reads_null_and_keeps_its_data() {
    let config = TempDir::new().unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    fs::write(
        config.path().join("machine.json"),
        format!(r#"{{"version":1,"machineId":"{id}","recentDatabases":[],"documentOpening":"external"}}"#),
    )
    .unwrap();

    let settings = MachineSettings::load(config.path()).unwrap();

    assert!(settings.pdf_preview_hold().is_none());
    assert_eq!(settings.machine_id(), id);
    assert_eq!(settings.document_opening(), DocumentOpening::External);
    assert!(!config.path().join("machine.json.bad").exists());
}

#[test]
fn a_hold_with_its_version_and_leftovers_survives_a_reload() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let leftover = Path::new("/var/folders/xx/T/WebKitPDFs-abc123");

    settings.hold_pdf_preview("1.2.3");
    settings.add_hold_leftover(leftover);

    let json = hold_json(config.path());
    assert_eq!(json["version"], "1.2.3", "{json}");
    assert_eq!(json["leftovers"], serde_json::json!([leftover.to_str().unwrap()]), "{json}");
    let hold = MachineSettings::load(config.path()).unwrap().pdf_preview_hold().unwrap();
    assert_eq!(hold.version.as_deref(), Some("1.2.3"));
    assert_eq!(hold.leftovers, [leftover]);
}

#[test]
fn clearing_a_stale_version_keeps_the_leftovers_and_a_current_one_stays() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let leftover = Path::new("/var/folders/xx/T/WebKitPDFs-abc123");
    settings.hold_pdf_preview("1.2.3");
    settings.add_hold_leftover(leftover);

    settings.clear_stale_hold("1.2.3");
    assert_eq!(settings.pdf_preview_hold().unwrap().version.as_deref(), Some("1.2.3"));

    settings.clear_stale_hold("1.3.0");
    let hold = MachineSettings::load(config.path()).unwrap().pdf_preview_hold().unwrap();
    assert_eq!(hold.version, None, "a different version tries PDF preview again");
    assert_eq!(hold.leftovers, [leftover], "the leftovers stay until each path is gone");
}

#[test]
fn the_hold_returns_to_null_when_the_version_and_the_leftovers_are_both_empty() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let first = Path::new("/var/folders/xx/T/WebKitPDFs-one");
    let second = Path::new("/var/folders/xx/T/WebKitPDFs-two");
    settings.hold_pdf_preview("1.2.3");
    settings.add_hold_leftover(first);
    settings.add_hold_leftover(second);

    settings.clear_stale_hold("1.3.0");
    settings.drop_hold_leftover(first);
    assert!(settings.pdf_preview_hold().is_some(), "one leftover is still recorded");
    settings.drop_hold_leftover(second);

    assert!(settings.pdf_preview_hold().is_none());
    assert!(hold_json(config.path()).is_null());
    assert!(MachineSettings::load(config.path()).unwrap().pdf_preview_hold().is_none());
}

// --- Reading what a later version wrote (009 research.md §15) -----------------------------

fn backup_failed_notice(database_path: &str) -> ChooserNotice {
    ChooserNotice::BackupFailed {
        database_path: database_path.into(),
        reason: BackupFailureReason::Io,
    }
}

/// 009 research.md §15: going back to 0.1.0 after 0.2.0 must not cost the
/// recent list, so a notice kind, a field and a way of opening documents that
/// this version does not know are each ignored on their own.
#[test]
fn a_file_with_an_unknown_notice_field_and_document_opening_keeps_its_recent_list() {
    let config = TempDir::new().unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    let known = backup_failed_notice("/data/A.hoplodex");
    let file = serde_json::json!({
        "version": 1,
        "machineId": id,
        "recentDatabases": [
            {
                "path": "/data/A.hoplodex", "name": "A", "lastOpenedAt": "2027-01-15T09:30:12Z",
                "databaseId": "a".repeat(32), "backupFolder": "/data/HoploDex backups",
                "passphraseSaved": true
            },
            {
                "path": "/data/B.hoplodex", "name": "B", "lastOpenedAt": "2027-01-14T09:30:12Z",
                "databaseId": null, "backupFolder": null, "passphraseSaved": false
            }
        ],
        "notices": [
            { "kind": "aKindFromTheFuture", "databasePath": "/data/A.hoplodex" },
            serde_json::to_value(&known).unwrap(),
        ],
        "documentOpening": "aWayFromTheFuture",
        "aFieldFromTheFuture": { "anything": [1, 2, 3] },
    });
    fs::write(config.path().join("machine.json"), file.to_string()).unwrap();

    let settings = MachineSettings::load(config.path()).unwrap();

    assert_eq!(names(&settings), ["A", "B"], "the recent list is as written");
    assert_eq!(settings.machine_id(), id);
    assert!(settings.recent()[0].passphrase_saved);
    assert_eq!(settings.document_opening(), DocumentOpening::Preview, "the default");
    assert_eq!(settings.take_notices(), vec![known], "the unknown notice is dropped");
    assert!(!config.path().join("machine.json.bad").exists(), "the file is not set aside");
}

/// The dropped notice is gone from the file the next write makes, and what is
/// known stays.
#[test]
fn the_next_write_drops_the_unknown_notice_and_keeps_the_known_ones() {
    let config = TempDir::new().unwrap();
    let known = backup_failed_notice("/data/A.hoplodex");
    let file = serde_json::json!({
        "version": 1,
        "machineId": "0123456789abcdef0123456789abcdef",
        "recentDatabases": [],
        "notices": [
            { "kind": "aKindFromTheFuture" },
            serde_json::to_value(&known).unwrap(),
            "not even an object",
        ],
    });
    fs::write(config.path().join("machine.json"), file.to_string()).unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();

    settings.touch_recent(Path::new("/x.hoplodex"), "x", &"c".repeat(32), Path::new("/b"));

    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(config.path().join("machine.json")).unwrap()).unwrap();
    assert_eq!(json["notices"], serde_json::json!([known]));
    assert_eq!(MachineSettings::load(config.path()).unwrap().take_notices(), vec![known]);
}

/// Issue #249: a stop notice an older HoploDex wrote, before
/// `unmountedCount`, still loads.
#[test]
fn an_older_stop_notice_without_an_unmounted_count_still_loads() {
    let config = TempDir::new().unwrap();
    let file = serde_json::json!({
        "version": 1,
        "machineId": "0123456789abcdef0123456789abcdef",
        "recentDatabases": [],
        "notices": [{
            "kind": "operationStopped", "databasePath": "/x.hoplodex", "operation": "import",
            "importedCount": 2, "undecidedCount": 1,
        }],
    });
    fs::write(config.path().join("machine.json"), file.to_string()).unwrap();

    assert_eq!(
        MachineSettings::load(config.path()).unwrap().take_notices(),
        vec![ChooserNotice::OperationStopped {
            database_path: "/x.hoplodex".into(),
            operation: OperationKind::Import,
            imported_count: Some(2),
            deleted_count: None,
            undecided_count: Some(1),
            unmounted_count: None,
            left_behind_count: None,
            folder: None,
            by_lock: None,
        }]
    );
}

/// 009 research.md §15: a file with `notices` of the wrong shape altogether is
/// still the corrupt file it always was, set aside; only entries are lenient.
#[test]
fn notices_that_are_not_a_list_still_make_the_file_corrupt() {
    let config = TempDir::new().unwrap();
    fs::write(
        config.path().join("machine.json"),
        r#"{"version":1,"machineId":"0123456789abcdef0123456789abcdef","recentDatabases":[],"notices":"x"}"#,
    )
    .unwrap();

    let settings = MachineSettings::load(config.path()).unwrap();

    assert!(settings.recent().is_empty());
    assert!(config.path().join("machine.json.bad").exists());
}

// --- A file of a later version (009 research.md §15, amended 2026-10-17) -------------------

const A_MACHINE_ID: &str = "0123456789abcdef0123456789abcdef";

fn machine_json_of_version(version: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "version": version,
        "machineId": A_MACHINE_ID,
        "recentDatabases": [{
            "path": "/data/A.hoplodex", "name": "A", "lastOpenedAt": "2027-01-15T09:30:12Z",
            "databaseId": "a".repeat(32), "backupFolder": "/data/HoploDex backups",
            "passphraseSaved": true
        }],
        "documentOpening": "external",
        "aFieldFromTheFuture": { "anything": [1, 2, 3] },
    })
}

/// 009 research.md §15, the owner's decision D2 (2026-10-17): going back to an
/// earlier release keeps the computer's recent list, so a file with a higher
/// `version` is read by its known fields and not set aside.
#[test]
fn a_file_of_a_later_version_is_read_by_its_known_fields_and_not_set_aside() {
    let config = TempDir::new().unwrap();
    let path = config.path().join("machine.json");
    fs::write(&path, machine_json_of_version(serde_json::json!(2)).to_string()).unwrap();
    let before = fs::read(&path).unwrap();

    let settings = MachineSettings::load(config.path()).unwrap();

    assert_eq!(names(&settings), ["A"]);
    assert_eq!(settings.machine_id(), A_MACHINE_ID, "this computer is the same one");
    assert!(settings.recent()[0].passphrase_saved);
    assert_eq!(settings.document_opening(), DocumentOpening::External);
    assert_eq!(files_in(config.path()), ["machine.json"], "nothing is set aside");
    assert_eq!(fs::read(&path).unwrap(), before, "loading writes nothing");
}

/// What the first change writes is this version's file: its `version`, not
/// the later one's, and only the fields it knows (a field it doesn't know has
/// a meaning only the later version can give it).
#[test]
fn a_write_after_reading_a_later_version_keeps_this_versions_number() {
    let config = TempDir::new().unwrap();
    let path = config.path().join("machine.json");
    fs::write(&path, machine_json_of_version(serde_json::json!(7)).to_string()).unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();

    settings.touch_recent(Path::new("/x.hoplodex"), "x", &"c".repeat(32), Path::new("/b"));

    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["machineId"], A_MACHINE_ID);
    assert!(json.get("aFieldFromTheFuture").is_none());
    assert_eq!(names(&MachineSettings::load(config.path()).unwrap()), ["x", "A"]);
}

/// Only a later `version` is read: an earlier one, a version that is not a
/// number and a bad machine id are the unreadable file they were.
#[test]
fn a_lower_or_malformed_version_or_a_bad_machine_id_is_still_set_aside() {
    let bad_id = {
        let mut file = machine_json_of_version(serde_json::json!(2));
        file["machineId"] = serde_json::json!("not-32-hex-digits");
        file
    };
    let cases = [
        ("version 0", machine_json_of_version(serde_json::json!(0))),
        ("a text version", machine_json_of_version(serde_json::json!("2"))),
        ("no version", machine_json_of_version(serde_json::Value::Null)),
        ("a negative version", machine_json_of_version(serde_json::json!(-1))),
        ("a bad machine id in a later version", bad_id),
    ];
    for (label, file) in cases {
        let config = TempDir::new().unwrap();
        fs::write(config.path().join("machine.json"), file.to_string()).unwrap();

        let settings = MachineSettings::load(config.path()).unwrap();

        assert!(settings.recent().is_empty(), "{label}");
        assert_ne!(settings.machine_id(), A_MACHINE_ID, "{label}");
        assert!(config.path().join("machine.json.bad").exists(), "{label}: set aside");
    }
}

// --- The backup before an upgrade is told apart from a close's (009 research.md §6) ---------

/// 009 research.md §6: a machine.json written before `beforeUpgrade` existed
/// reads the unfinished backup as an ordinary one.
#[test]
fn an_unfinished_backup_without_before_upgrade_reads_as_false() {
    let config = TempDir::new().unwrap();
    let file = serde_json::json!({
        "version": 1,
        "machineId": "0123456789abcdef0123456789abcdef",
        "recentDatabases": [],
        "unfinishedBackup": {
            "databasePath": "/data/A.hoplodex",
            "partialPath": "/data/HoploDex backups/A 2026-09-26 101500 abcd1234.hoplodex.partial",
            "startedAt": "2026-09-26T10:15:00Z"
        },
    });
    fs::write(config.path().join("machine.json"), file.to_string()).unwrap();

    let record = MachineSettings::load(config.path()).unwrap().unfinished_backup().unwrap();

    assert!(!record.before_upgrade);
    assert_eq!(record.database_path, Path::new("/data/A.hoplodex"));
}

#[test]
fn an_unfinished_backup_before_an_upgrade_survives_a_reload_as_one() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let record = UnfinishedBackup {
        database_path: "/data/A.hoplodex".into(),
        partial_path: "/data/A 2026-09-26 101500 abcd1234 before 0.2.0.hoplodex.partial".into(),
        started_at: "2026-09-26T10:15:00Z".into(),
        before_upgrade: true,
    };

    settings.set_unfinished_backup(record.clone());

    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(config.path().join("machine.json")).unwrap()).unwrap();
    assert_eq!(json["unfinishedBackup"]["beforeUpgrade"], true);
    assert_eq!(MachineSettings::load(config.path()).unwrap().unfinished_backup(), Some(record));
}

/// 009 FR-015: a backup before an upgrade cut short is removed at the next
/// launch with no notice, since the upgrade did not start and the next open
/// asks again; an ordinary one keeps today's notice.
#[test]
fn the_launch_sweep_removes_a_backup_before_an_upgrade_without_a_notice() {
    let config = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let partial = data.path().join("A 2026-09-26 101500 abcd1234 before 0.2.0.hoplodex.partial");
    fs::write(&partial, b"half a backup").unwrap();
    settings.set_unfinished_backup(UnfinishedBackup {
        database_path: data.path().join("A.hoplodex"),
        partial_path: partial.clone(),
        started_at: "2026-09-26T10:15:00Z".into(),
        before_upgrade: true,
    });

    backups::sweep_unfinished(&settings);

    assert!(!partial.exists(), "the partial file is removed");
    assert_eq!(settings.unfinished_backup(), None, "and the record cleared");
    assert!(settings.take_notices().is_empty(), "with nothing said in the chooser");
    let reloaded = MachineSettings::load(config.path()).unwrap();
    assert_eq!(reloaded.unfinished_backup(), None);
    assert!(reloaded.take_notices().is_empty());
}

#[test]
fn the_launch_sweep_still_gives_an_ordinary_unfinished_backup_its_notice() {
    let config = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let database = data.path().join("A.hoplodex");
    let partial = data.path().join("A 2026-09-26 101500 abcd1234.hoplodex.partial");
    fs::write(&partial, b"half a backup").unwrap();
    settings.set_unfinished_backup(UnfinishedBackup {
        database_path: database.clone(),
        partial_path: partial.clone(),
        started_at: "2026-09-26T10:15:00Z".into(),
        before_upgrade: false,
    });

    backups::sweep_unfinished(&settings);

    assert!(!partial.exists());
    assert_eq!(settings.unfinished_backup(), None);
    assert_eq!(
        settings.take_notices(),
        vec![ChooserNotice::BackupFailed {
            database_path: database.to_string_lossy().into_owned(),
            reason: BackupFailureReason::Interrupted,
        }]
    );
}

/// 013 FR-002, data-model.md: absent until chosen, kept across loads, and a value
/// this version doesn't know reads as absent, with the file's other fields kept.
#[test]
fn the_troubleshooting_log_choice_is_absent_until_saved_and_survives_a_reload() {
    let dir = TempDir::new().unwrap();
    let settings = MachineSettings::load(dir.path()).unwrap();
    assert_eq!(settings.troubleshooting_log(), None);
    let written = fs::read_to_string(dir.path().join("machine.json")).unwrap();
    assert!(!written.contains("troubleshootingLog\""), "{written}");

    settings.set_troubleshooting_log(LogChoice::Off);
    drop(settings);
    let settings = MachineSettings::load(dir.path()).unwrap();
    assert_eq!(settings.troubleshooting_log(), Some(LogChoice::Off));
    let id = settings.machine_id();
    drop(settings);

    let path = dir.path().join("machine.json");
    let text = fs::read_to_string(&path).unwrap().replace("\"off\"", "\"sometimes\"");
    fs::write(&path, text).unwrap();
    let settings = MachineSettings::load(dir.path()).unwrap();
    assert_eq!(settings.troubleshooting_log(), None);
    assert_eq!(settings.machine_id(), id);
}

/// 013 US3-1: the notice is queued once on a computer, whatever the starts.
#[test]
fn the_troubleshooting_log_notice_is_queued_once() {
    let dir = TempDir::new().unwrap();
    let settings = MachineSettings::load(dir.path()).unwrap();
    settings.queue_troubleshooting_log_notice();
    settings.queue_troubleshooting_log_notice();
    assert_eq!(settings.take_notices(), vec![ChooserNotice::TroubleshootingLog]);
    drop(settings);
    let settings = MachineSettings::load(dir.path()).unwrap();
    settings.queue_troubleshooting_log_notice();
    assert_eq!(settings.take_notices(), vec![]);
}

/// 043 FR-001, FR-002: the lock settings are this computer's, kept in the file
/// beside the other choices; absent they read as the defaults (10 minutes, the
/// screen lock on) and the file isn't rewritten for them.
#[test]
fn the_lock_settings_read_as_the_defaults_until_chosen_and_survive_a_reload() {
    let dir = TempDir::new().unwrap();
    let settings = MachineSettings::load(dir.path()).unwrap();
    assert_eq!(settings.lock_settings(), LockSettings { idle_minutes: 10, on_screen_lock: true });
    let written = fs::read_to_string(dir.path().join("machine.json")).unwrap();
    assert!(!written.contains("\"lock\""), "nothing is written for the defaults: {written}");

    settings.set_lock_settings(LockSettings { idle_minutes: 2, on_screen_lock: false });
    drop(settings);

    let settings = MachineSettings::load(dir.path()).unwrap();
    assert_eq!(settings.lock_settings(), LockSettings { idle_minutes: 2, on_screen_lock: false });
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("machine.json")).unwrap())
            .unwrap();
    assert_eq!(written["lock"], serde_json::json!({ "idleMinutes": 2, "onScreenLock": false }));
    assert_eq!(written["version"], 1, "an earlier version still reads the file");
}

/// 043 FR-002, 009 research.md §15: a time that isn't one of the six, a value
/// of the wrong type or something that isn't an object reads as the defaults, and the
/// rest of the file is kept.
#[test]
fn a_lock_setting_this_version_cannot_use_reads_as_the_default_and_keeps_the_rest() {
    for lock in [
        serde_json::json!({ "idleMinutes": 7, "onScreenLock": false }),
        serde_json::json!({ "idleMinutes": 0, "onScreenLock": false }),
        serde_json::json!({ "idleMinutes": 240, "onScreenLock": false }),
        serde_json::json!({ "idleMinutes": "10", "onScreenLock": false }),
        serde_json::json!("often"),
        serde_json::json!(null),
    ] {
        let dir = TempDir::new().unwrap();
        let settings = MachineSettings::load(dir.path()).unwrap();
        let id = settings.machine_id();
        settings.set_troubleshooting_log(LogChoice::Off);
        drop(settings);
        let path = dir.path().join("machine.json");
        let mut file: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        file["lock"] = lock.clone();
        fs::write(&path, file.to_string()).unwrap();

        let settings = MachineSettings::load(dir.path()).unwrap();

        assert_eq!(settings.lock_settings().idle_minutes, 10, "{lock}");
        assert!(settings.lock_settings().on_screen_lock, "{lock}: the screen lock reads as on");
        assert_eq!(settings.machine_id(), id, "{lock}: the file is still this computer's");
        assert_eq!(settings.troubleshooting_log(), Some(LogChoice::Off), "{lock}");
    }
}

/// 043 FR-004: each of the six times is kept as it is.
#[test]
fn each_of_the_six_idle_times_is_kept() {
    let dir = TempDir::new().unwrap();
    for idle_minutes in [1, 2, 5, 10, 15, 30] {
        let settings = MachineSettings::load(dir.path()).unwrap();
        settings.set_lock_settings(LockSettings { idle_minutes, on_screen_lock: true });
        drop(settings);
        assert_eq!(
            MachineSettings::load(dir.path()).unwrap().lock_settings().idle_minutes,
            idle_minutes
        );
    }
}

/// 043 FR-013, US3-1, US3-2: a computer whose file came from an earlier version
/// is told once, however many starts follow; a computer with no file is told
/// nothing, since nothing changed for it.
#[test]
fn the_lock_moved_notice_is_queued_once_on_a_computer_that_already_had_a_file() {
    let dir = TempDir::new().unwrap();
    let settings = MachineSettings::load(dir.path()).unwrap();
    let id = settings.machine_id();
    settings.queue_lock_moved_notice();
    assert_eq!(settings.take_notices(), vec![], "a new computer has nothing to be told");
    drop(settings);

    // The file an earlier version wrote: no lock, no record of the notice.
    let path = dir.path().join("machine.json");
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let fields = file.as_object_mut().unwrap();
    fields.remove("lock");
    fields.remove("lockNoticeShown");
    fs::write(&path, file.to_string()).unwrap();

    let settings = MachineSettings::load(dir.path()).unwrap();
    assert_eq!(settings.machine_id(), id);
    settings.queue_lock_moved_notice();
    settings.queue_lock_moved_notice();
    assert_eq!(settings.take_notices(), vec![ChooserNotice::LockMoved]);
    drop(settings);

    let settings = MachineSettings::load(dir.path()).unwrap();
    settings.queue_lock_moved_notice();
    assert_eq!(settings.take_notices(), vec![], "never queued again");
}

/// 043 US3-4: the notice waits in the file until the chooser shows it.
#[test]
fn a_queued_lock_moved_notice_survives_a_restart_until_taken() {
    let dir = TempDir::new().unwrap();
    drop(MachineSettings::load(dir.path()).unwrap());
    let path = dir.path().join("machine.json");
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    file.as_object_mut().unwrap().remove("lockNoticeShown");
    fs::write(&path, file.to_string()).unwrap();
    let settings = MachineSettings::load(dir.path()).unwrap();
    settings.queue_lock_moved_notice();
    drop(settings);

    let settings = MachineSettings::load(dir.path()).unwrap();

    assert_eq!(settings.take_notices(), vec![ChooserNotice::LockMoved]);
    assert_eq!(settings.take_notices(), vec![]);
}

// 037 FR-012: a database listed without being opened has no time, also in place
// of a listing left from another file at its path; the first open sets one.
#[test]
fn a_database_listed_unopened_has_no_time_until_it_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let settings = MachineSettings::load(dir.path()).unwrap();
    let (open, new) = (Path::new("/data/Open.hoplodex"), Path::new("/data/New.hoplodex"));
    let (backups, id) = (Path::new("/data/HoploDex backups"), "b".repeat(32));
    settings.touch_recent(new, "New", &"a".repeat(32), backups);
    settings.touch_recent(open, "Open", &"c".repeat(32), backups);

    settings.list_unopened(new, "New", &id, backups, open);

    let reloaded = MachineSettings::load(dir.path()).unwrap();
    let recent = reloaded.recent();
    assert_eq!(recent.len(), 2, "the old listing is gone");
    assert_eq!((recent[1].path.as_path(), &recent[1].last_opened_at), (new, &None));
    assert!(recent[0].last_opened_at.is_some(), "other times are kept");
    // 009 research.md §15: an earlier release needs a string there.
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("machine.json")).unwrap()).unwrap();
    assert_eq!(json["recentDatabases"][1]["lastOpenedAt"], "");

    reloaded.touch_recent(new, "New", &id, backups);
    assert!(reloaded.recent()[0].last_opened_at.is_some());
}

/// 044 FR-011: a date a wrong clock left on another listing of the same database
/// doesn't outlive the next typing.
#[test]
fn typing_the_passphrase_starts_a_new_period_for_every_listing() {
    let config = TempDir::new().unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let (a, b) = (Path::new("/data/A.hoplodex"), Path::new("/data/B.hoplodex"));
    for path in [a, b] {
        settings.touch_recent(path, "Guns", "id", Path::new("/data/backups"));
        settings.set_passphrase_saved(path, "id", true);
    }
    settings.set_passphrase_period(Some(7));
    settings.set_passphrase_saved(b, "id", true);

    let file = config.path().join("machine.json");
    let mut stored: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for entry in stored["recentDatabases"].as_array_mut().unwrap() {
        if entry["path"] == b.to_str().unwrap() {
            entry["passphraseSavedAt"] = "2999-01-01T00:00:00Z".into();
        }
    }
    fs::write(&file, stored.to_string()).unwrap();
    let settings = MachineSettings::load(config.path()).unwrap();
    let now = jiff::Timestamp::now();
    assert!(settings.passphrase_term("id", now).unwrap().run_out);

    settings.set_passphrase_saved(a, "id", true);

    assert!(!settings.passphrase_term("id", jiff::Timestamp::now()).unwrap().run_out);
}
