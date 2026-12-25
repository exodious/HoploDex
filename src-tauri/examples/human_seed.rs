//! Seeds a sandbox for human (non-automated) testing: realistic collections
//! to poke at, to judge the look and feel and to check the functions behave
//! as expected. See `scripts/human-testing.sh`, which runs this and then
//! launches the app against the result.
//!
//! Everything goes through the same `ops` layer the app's commands use, so
//! the data obeys every rule (uniqueness, coverage, dispositions) and never
//! needs a schema of its own to keep up to date.
//!
//! The sandbox (`--dir`) holds two databases, both protected by
//! [`PASSPHRASE`], under `<dir>/HoploDex/`, and the `machine.json` that lists
//! them under `<dir>/config/io.github.exodious.HoploDex/` (the app finds it through
//! `XDG_CONFIG_HOME=<dir>/config`). It seeds no lock: the lock is a setting of
//! this computer, not a database column (043 FR-001, FR-015):
//! - "Main collection": the full collection, with non-default backup
//!   settings, backed up (two backups, yesterday's and today's, in
//!   `<dir>/Backups`) and closed cleanly;
//! - "Shared collection": a few firearms and accessories, changes waiting for
//!   a backup, pending changes from a locked edit whose Mounted list was kept
//!   when the collection was otherwise, and left open by another computer
//!   ("Workshop PC"), so the take-over prompt shows;
//! - with `--older`, "Older collection" in `<dir>/Older/`: a copy of the
//!   stored 0.1.0 database (`tests/fixtures/releases/0.1.0.hoplodex`, opened
//!   with [`OLDER_PASSPHRASE`], not [`PASSPHRASE`]), listed first in the
//!   recent list, for trying the upgrade at open (009 quickstart.md S1).
//!
//! Beside them, in `<dir>/Linked/` and not in the recent list, is "Linked
//! collection" (041, `support/linked_collection.rs`), with other linked copies
//! of it and changes waiting.
//!
//! It writes only into a directory it created, checked by
//! `support/sandbox.rs`, never to the real data, config or documents
//! directory, and never touches the keyring (constitution 1.2.0).
//!
//! With `--fixed-times` (the store shots, 011 FR-017) what the screens show of
//! the seed's times reads the same on any day: see [`FIXED_DOCUMENT_ADDED`] and
//! [`FIXED_CLOCK`].
//!
//! With `--showcase` (`npm run screenshots:showcase`), "Main collection" is the
//! small showcase collection of `support/showcase_collection.rs` instead: a
//! real photo on every record, and nothing that tests an edge case.
//!
//! Usage: cargo run --example human_seed -- [--dir <path>] [--extra <n>] [--reset]
//!                                          [--pending-from <version>] [--older]
//!                                          [--fixed-times] [--showcase]
//!        cargo run --example human_seed -- --print-passphrase

use std::path::{Path, PathBuf};

use hoplodex_lib::APP_VERSION;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::ListFirearmsInput;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::db;
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{FirearmInput, FirearmStatus};
use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::backups::{
    self, BackupJob, BackupKind, resolve_folder as backup_folder,
};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::spreadsheet::{
    ACCESSORY_COLUMNS, FIREARM_COLUMNS, IMPORT_ONLY_COLUMNS, POLICY_COLUMNS,
    STORAGE_LOCATION_COLUMNS,
};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, ToSpan, ZonedDateTime};
use rusqlite::Connection;

#[path = "support/linked_collection.rs"]
mod linked_collection;
#[path = "support/main_collection.rs"]
mod main_collection;
#[path = "support/sandbox.rs"]
mod sandbox;
#[path = "support/showcase_collection.rs"]
pub mod showcase_collection;

use main_collection::*;

/// The passphrase of both seeded databases. A test fixture, not a secret:
/// it is printed, and `scripts/human-testing.sh` and the E2E harness read it
/// through `--print-passphrase`.
pub const PASSPHRASE: &str = "human testing passphrase";

/// The passphrase of the stored 0.1.0 database `--older` copies
/// (what `examples/release_fixture.rs` keyed it with at 0.1.0; a fixture, not a secret).
pub const OLDER_PASSPHRASE: &str = "release fixture 0.1.0";
/// The stored 0.1.0 database, relative to `src-tauri`.
const OLDER_FIXTURE: &str = "tests/fixtures/releases/0.1.0.hoplodex";
pub const OLDER_NAME: &str = "Older collection";

const APP_IDENTIFIER: &str = "io.github.exodious.HoploDex";
pub const MAIN_NAME: &str = "Main collection";
pub const SHARED_NAME: &str = "Shared collection";
/// The computer that left "Shared collection" open.
const OTHER_MACHINE_ID: &str = "0badc0de0badc0de0badc0de0badc0de";
const OTHER_MACHINE_NAME: &str = "Workshop PC";

/// The version of the firearm edit form's kept drafts that this build knows
/// (`FORM_VERSION` in `src/features/firearms/FirearmForm.tsx`): the seeded
/// pending changes carry it, so they can be resumed. Keep it in step.
const FIREARM_FORM_VERSION: i64 = 7;
/// The form version of pending changes kept by another version of HoploDex
/// (`--pending-from`): one this build doesn't know, so they can't be resumed.
const OTHER_FORM_VERSION: i64 = 3;

/// With `--fixed-times`, the local time of day the seed's clock stands at
/// ("Today at 10:30 AM" in the chooser, whatever day the seed runs on).
const FIXED_CLOCK: (i8, i8) = (10, 30);
/// With `--fixed-times`, when every document was added, in the format SQLite's
/// `datetime('now')` writes: the record page's viewer says "added" with an
/// absolute date, which no clock could make the same on every day.
const FIXED_DOCUMENT_ADDED: &str = "2025-09-15 14:20:00";

struct Args {
    dir: PathBuf,
    extra: usize,
    reset: bool,
    /// The version the shared collection's pending changes were kept by.
    pending_from: Option<String>,
    /// Also copy the stored 0.1.0 database in, as "Older collection".
    older: bool,
    /// Stamp the times the screens show with ones that read the same on any
    /// day (011 FR-017): the store shots are retaken only on purpose.
    fixed_times: bool,
    /// Make "Main collection" the showcase collection.
    showcase: bool,
    /// Leave out "Linked collection", which takes a while to make (`--no-linked`).
    linked: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(".human-testing"),
        extra: 0,
        reset: false,
        pending_from: None,
        older: false,
        fixed_times: false,
        showcase: false,
        linked: true,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dir" => args.dir = it.next().unwrap_or_else(|| usage("--dir needs a path")).into(),
            "--extra" => {
                args.extra = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| usage("--extra needs a number"));
            }
            "--reset" => args.reset = true,
            "--pending-from" => {
                args.pending_from = Some(
                    it.next()
                        .filter(|version| !version.is_empty())
                        .unwrap_or_else(|| usage("--pending-from needs a version")),
                );
            }
            "--older" => args.older = true,
            "--fixed-times" => args.fixed_times = true,
            "--showcase" => args.showcase = true,
            "--no-linked" => args.linked = false,
            "--print-passphrase" => {
                println!("{PASSPHRASE}");
                std::process::exit(0);
            }
            "-h" | "--help" => usage(""),
            other => usage(&format!("unknown argument {other}")),
        }
    }
    args
}

fn usage(problem: &str) -> ! {
    if !problem.is_empty() {
        eprintln!("error: {problem}\n");
    }
    eprintln!(
        "Usage: cargo run --example human_seed -- [options]\n\n\
         --dir <path>          the sandbox to seed (default: <repo>/.human-testing); it must be\n\
         \x20                     new, empty, or one this seed made\n\
         --extra <n>           also generate n plain firearms, to test scrolling and search\n\
         --reset               delete and recreate the seeded databases\n\
         --pending-from <ver>  the shared collection's pending changes were kept by HoploDex\n\
         \x20                     <ver> (an older form that can't be resumed); without it, by this build\n\
         --older               also add \"Older collection\", a copy of the stored 0.1.0 database\n\
         \x20                     (passphrase \"release fixture 0.1.0\"), which needs an upgrade to open\n\
         --fixed-times         stamp the backups, the last open and the documents' dates so the\n\
         \x20                     screens read the same on any day (the store shots)\n\
         --showcase            make \"Main collection\" the showcase collection (the showcase shots)\n\
         --no-linked           leave out \"Linked collection\", which takes a while to make\n\
         --print-passphrase    print the seeded databases' passphrase and exit"
    );
    std::process::exit(if problem.is_empty() { 0 } else { 2 });
}

fn main() {
    // A `test-kdf` build keys with a KDF no other build uses (db/cipher.rs).
    // `upgrade-test-steps` adds test-only upgrade steps (009 research.md §14).
    if hoplodex_core::TEST_KDF_FEATURE || hoplodex_core::UPGRADE_TEST_STEPS_FEATURE {
        eprintln!(
            "The human-testing seed must be built without the test-kdf and upgrade-test-steps features: no other build could open what it makes."
        );
        std::process::exit(1);
    }
    let args = parse_args();
    if let Err(problem) = sandbox::check_sandbox(&args.dir, &|name| std::env::var_os(name)) {
        eprintln!("{problem}");
        std::process::exit(1);
    }

    let paths = SandboxPaths::new(&args.dir);
    if paths.main.exists() || paths.shared.exists() {
        if !args.reset {
            eprintln!(
                "{} is already seeded. Pass --reset to delete it and start over.",
                args.dir.display()
            );
            std::process::exit(1);
        }
        paths.remove();
    }

    if args.showcase {
        seed_sandbox_with(
            &args.dir,
            args.pending_from.as_deref(),
            args.fixed_times,
            args.linked,
            showcase_collection::seed_showcase,
        );
    } else if args.linked {
        seed_sandbox(&args.dir, args.extra, args.pending_from.as_deref(), args.fixed_times);
    } else {
        seed_sandbox_unlinked(
            &args.dir,
            args.extra,
            args.pending_from.as_deref(),
            args.fixed_times,
        );
    }
    let samples = write_import_samples(&args.dir.join("import-samples"));
    if args.older {
        let older = seed_older(&args.dir);
        println!("Older database: {} (passphrase: {OLDER_PASSPHRASE})", older.display());
    }

    let identity = must(MachineSettings::load(&paths.config), "machine.json").identity();
    let conn = must(
        db::open_database(&paths.main, &passphrase(), &identity, false)
            .map(db::Opened::expect_ready),
        "reopening the main database",
    );
    print_summary(&conn);
    println!("\nDatabases:      {}", paths.databases.display());
    println!("Passphrase:     {PASSPHRASE}");
    println!("Import samples: {}", samples.display());
    println!("\nLaunch the app against it with:\n  scripts/human-testing.sh");
}

fn passphrase() -> Passphrase {
    Passphrase::from_input(PASSPHRASE.to_owned())
}

/// Where the seed puts things inside the sandbox.
pub struct SandboxPaths {
    pub databases: PathBuf,
    pub main: PathBuf,
    pub shared: PathBuf,
    pub main_backups: PathBuf,
    pub config: PathBuf,
    /// "Older collection", in a folder of its own (`--older`).
    pub older: PathBuf,
    /// "Linked collection" (041), in a folder of its own.
    pub linked: PathBuf,
}

impl SandboxPaths {
    pub fn new(dir: &Path) -> Self {
        let databases = dir.join("HoploDex");
        Self {
            main: databases.join(format!("{MAIN_NAME}.hoplodex")),
            shared: databases.join(format!("{SHARED_NAME}.hoplodex")),
            databases,
            main_backups: dir.join("Backups"),
            config: dir.join("config").join(APP_IDENTIFIER),
            older: dir.join("Older").join(format!("{OLDER_NAME}.hoplodex")),
            linked: dir.join("Linked").join("Linked collection.hoplodex"),
        }
    }

    /// Deletes what an earlier seed made (inside the checked sandbox only).
    fn remove(&self) {
        for database in [&self.main, &self.shared] {
            for suffix in ["", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", database.display()));
            }
        }
        let _ = std::fs::remove_dir_all(&self.main_backups);
        let _ = std::fs::remove_dir_all(self.older.parent().unwrap_or(&self.older));
        let _ = std::fs::remove_dir_all(self.linked.parent().unwrap_or(&self.linked));
        let _ = std::fs::remove_dir_all(self.databases.join("HoploDex backups"));
        let _ = std::fs::remove_file(self.config.join("machine.json"));
    }
}

/// Seeds both databases and `machine.json` into `dir`, which the caller has
/// checked is a sandbox. The shared collection's pending changes were kept by
/// this build, or, with `pending_from`, by that version of HoploDex, with a
/// form version this build doesn't know (008 FR-015, FR-016). With
/// `fixed_times`, "Main collection"'s backups, its last open and its
/// documents' dates are the ones [`FIXED_CLOCK`] and [`FIXED_DOCUMENT_ADDED`]
/// name, so what the chooser and the viewer say of them doesn't depend on when
/// the seed ran (011 FR-017).
pub fn seed_sandbox(
    dir: &Path,
    extra: usize,
    pending_from: Option<&str>,
    fixed_times: bool,
) -> SandboxPaths {
    seed_sandbox_with(dir, pending_from, fixed_times, true, |main| fill_main(main, extra))
}

/// [`seed_sandbox`] without "Linked collection", for a run that doesn't open it.
pub fn seed_sandbox_unlinked(
    dir: &Path,
    extra: usize,
    pending_from: Option<&str>,
    fixed_times: bool,
) -> SandboxPaths {
    seed_sandbox_with(dir, pending_from, fixed_times, false, |main| fill_main(main, extra))
}

fn fill_main(main: &Connection, extra: usize) {
    seed(main, extra, Images::Photos);
    seed_review_dates(main);
}

/// [`seed_sandbox`], with `seed_main` filling "Main collection" (the full
/// collection, or `--showcase`'s), and "Linked collection" only when `linked`.
pub fn seed_sandbox_with(
    dir: &Path,
    pending_from: Option<&str>,
    fixed_times: bool,
    linked: bool,
    seed_main: impl FnOnce(&Connection),
) -> SandboxPaths {
    let paths = SandboxPaths::new(dir);
    must(std::fs::create_dir_all(&paths.databases), "the databases folder");
    let machine = must(MachineSettings::load(&paths.config), "machine.json");
    let identity = machine.identity();
    if linked {
        let (linked_id, exchange) = linked_collection::seed(&paths.linked, &identity);
        // On the recent list with its exchange folder chosen (042 FR-002).
        machine.touch_recent(
            &paths.linked,
            "Linked collection",
            &linked_id,
            &backup_folder(&paths.linked, "default"),
        );
        machine.set_exchange_folder(&paths.linked, &exchange);
    }

    // "Shared collection": open on another computer, with changes waiting
    // and a locked edit kept as pending changes.
    let shared = must(
        db::create_database(&paths.shared, &passphrase(), &identity),
        "creating the shared database",
    );
    // 040 FR-008: its first photos are added full size; the answers it is left
    // with differ from the main database's.
    must(
        shared.execute_batch(
            "UPDATE collection_settings SET photo_size = 'full', photo_details = 'keep'",
        ),
        "how the shared database stores photos",
    );
    let shared_records = seed_shared(&shared);
    must(
        shared.execute_batch(
            "UPDATE collection_settings SET photo_size = 'smaller',
                                            photo_details = 'remove_location'",
        ),
        "the shared database's photo answers",
    );
    must(
        shared.execute_batch(
            "UPDATE collection_settings SET backups_enabled = 0,
                                            -- 023 FR-013: periods other than a year.
                                            value_review_months = 24,
                                            verification_review_months = 6;",
        ),
        "the shared database's settings",
    );
    must(
        shared.execute(
            "INSERT INTO pending_changes (id, kind, mode, target_id, label, form_version,
                                          values_json, saved_at)
             VALUES (1, 'firearm', 'edit', ?1, 'Beretta 92FS — edit', ?2, ?3, ?4)",
            rusqlite::params![
                shared_records.beretta,
                if pending_from.is_some() { OTHER_FORM_VERSION } else { FIREARM_FORM_VERSION },
                shared_pending_values(&shared_records).to_string(),
                db::now_utc()
            ],
        ),
        "the shared database's pending changes",
    );
    // The version that kept them: this build, which creating the database
    // recorded, or the one `--pending-from` names.
    if let Some(version) = pending_from {
        must(
            shared.execute("UPDATE app_state SET last_saved_version = ?1", [version]),
            "the version that kept the shared database's pending changes",
        );
    }
    must(
        shared.execute(
            "UPDATE app_state SET open_machine_id = ?1, open_machine_name = ?2, open_since = ?3",
            rusqlite::params![OTHER_MACHINE_ID, OTHER_MACHINE_NAME, db::now_utc()],
        ),
        "the shared database's open marker",
    );
    machine.touch_recent(
        &paths.shared,
        SHARED_NAME,
        &database_id(&shared),
        &backup_folder(&paths.shared, "default"),
    );
    drop(shared);

    // "Main collection": everything, custom settings, backed up and closed.
    let main = must(
        db::create_database(&paths.main, &passphrase(), &identity),
        "creating the main database",
    );
    seed_main(&main);
    must(
        main.execute(
            "UPDATE collection_settings SET backups_enabled = 1, backup_keep_count = 3,
                    backup_location = ?1",
            [paths.main_backups.to_string_lossy()],
        ),
        "the main database's settings",
    );
    // Two backups, as two days' closes would have made them, so the restore
    // dialog has a choice and a seeded backup carries the backup stamp, and a
    // third a minute later, made before an upgrade (009 FR-013), so the
    // dialog shows its "before upgrading" label and a backup opened directly
    // shows its note.
    let now = seed_clock(fixed_times);
    let backups_made = [
        (&now - SignedDuration::from_hours(24), BackupKind::Regular),
        (now.clone(), BackupKind::Regular),
        (
            &now + SignedDuration::from_mins(1),
            BackupKind::BeforeUpgrade { to_version: APP_VERSION },
        ),
    ];
    for (made_at, kind) in backups_made {
        // 040 FR-008: the newest backup holds the answers neither database does.
        if matches!(kind, BackupKind::BeforeUpgrade { .. }) {
            must(
                main.execute(
                    "UPDATE collection_settings SET photo_size = 'smaller', photo_details = 'remove'",
                    [],
                ),
                "the newest backup's photo answers",
            );
        }
        must(
            backups::make_backup(
                &machine,
                BackupJob {
                    conn: &main,
                    database_path: &paths.main,
                    name: MAIN_NAME,
                    database_id: &database_id(&main),
                    folder: &paths.main_backups,
                    reach: &hoplodex_lib::services::sandbox::Reach::Unconfined,
                    need: hoplodex_lib::services::sandbox::Need::BackupFolder,
                    make_folder: true,
                    now: made_at,
                    kind,
                    cancel: &|| false,
                    progress: &mut |_, _| {},
                },
            ),
            "a backup of the main database",
        );
    }
    must(
        main.execute(
            "UPDATE collection_settings SET photo_size = 'full', photo_details = 'keep'",
            [],
        ),
        "the main database's photo answers",
    );
    must(
        main.execute(
            "UPDATE app_state SET disk_encryption_note_dismissed = 1, changes_waiting = 0,
                    last_backup_at = ?1, open_machine_id = NULL, open_machine_name = NULL,
                    open_since = NULL",
            [backups::utc_text(&now)],
        ),
        "the main database's backup record",
    );
    if fixed_times {
        must(
            main.execute("UPDATE document_attachments SET created_at = ?1", [FIXED_DOCUMENT_ADDED]),
            "the documents' dates",
        );
    }
    // #417: something was deleted since the last close, so the first close or
    // lock rewrites the file, with its progress on screen. After the backups,
    // which stay as they were.
    must(main.execute("UPDATE app_state SET rebuild_due = 1", []), "a rebuild due");
    // Opened last, so the chooser selects it. Its backup folder was chosen on
    // this computer, so it is used here.
    machine.set_backup_location_chosen(&database_id(&main), &paths.main_backups.to_string_lossy());
    machine.touch_recent(&paths.main, MAIN_NAME, &database_id(&main), &paths.main_backups);
    if fixed_times {
        set_last_opened(&paths.config, &backups::utc_text(&now));
    }
    paths
}

/// What the seed stamps its backups with: now, or with `fixed_times` today at
/// [`FIXED_CLOCK`], local time ("Today at 10:30 AM", and "yesterday" for the
/// earlier backup, on whatever day it runs).
fn seed_clock(fixed_times: bool) -> ZonedDateTime {
    let now = ZonedDateTime::now();
    let at = if fixed_times {
        let (hour, minute) = FIXED_CLOCK;
        let day = now.date().at(hour, minute, 0, 0);
        let local = now.time_zone().to_ambiguous_zoned_datetime(day);
        local.earlier().expect("a local time that exists")
    } else {
        now
    };
    at.with_time_zone(TimeZone::fixed(at.offset()))
}

/// Sets every recent database's last open in `machine.json` (in the config
/// directory `config`) to `moment`, which `touch_recent` always sets to now.
fn set_last_opened(config: &Path, moment: &str) {
    let file = config.join("machine.json");
    let mut json: serde_json::Value =
        must(serde_json::from_slice(&must(std::fs::read(&file), "machine.json")), "machine.json");
    for entry in json["recentDatabases"].as_array_mut().expect("a recent list") {
        entry["lastOpenedAt"] = moment.into();
    }
    must(
        std::fs::write(&file, must(serde_json::to_vec_pretty(&json), "machine.json")),
        "machine.json",
    );
}

/// Copies the stored 0.1.0 database into `<dir>/Older/` and lists it first in
/// the recent list, with the backup folder the app would choose for it
/// (009 quickstart.md S1). `dir` is a checked sandbox. The copy has steps
/// due (019's, and the E2E build's extra one, 009 research.md §14), so
/// reading its id stops at the upgrade question and writes nothing; were none
/// due, the open would set this computer's open marker, which is then cleared
/// again, as the fixture had it.
pub fn seed_older(dir: &Path) -> PathBuf {
    let paths = SandboxPaths::new(dir);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(OLDER_FIXTURE);
    must(
        std::fs::create_dir_all(paths.older.parent().unwrap_or(&paths.older)),
        "the older database's folder",
    );
    must(std::fs::copy(&fixture, &paths.older), "copying the stored 0.1.0 database");
    let machine = must(MachineSettings::load(&paths.config), "machine.json");
    let id = {
        let opened = must(
            db::open_database(
                &paths.older,
                &Passphrase::from_input(OLDER_PASSPHRASE.to_owned()),
                &machine.identity(),
                false,
            ),
            "opening the copy of the stored 0.1.0 database",
        );
        // With a step due the open stops at the question and wrote nothing.
        let (conn, wrote_marker) = match opened {
            db::Opened::Ready(conn) => (conn, true),
            db::Opened::UpgradeDue { conn, .. } => (conn, false),
        };
        if wrote_marker {
            must(
                conn.execute(
                    "UPDATE app_state SET open_machine_id = NULL, open_machine_name = NULL,
                            open_since = NULL",
                    [],
                ),
                "the older database's open marker",
            );
        }
        database_id(&conn)
    };
    machine.touch_recent(&paths.older, OLDER_NAME, &id, &backup_folder(&paths.older, "default"));
    paths.older
}

fn database_id(conn: &Connection) -> String {
    must(conn.query_row("SELECT database_id FROM app_state", [], |row| row.get(0)), "a database id")
}

/// The records of "Shared collection" its pending changes name.
struct SharedRecords {
    /// The firearm the pending edit is for.
    beretta: i64,
    mossberg: i64,
    /// On the Tikka, though the pending changes say it is on the Mossberg.
    optic: i64,
    /// On the Mossberg, though the pending changes unmount it from the Beretta.
    light: i64,
}

/// The pending edit of the Beretta. Its Mounted list was kept while the
/// collection was otherwise (a draft is only what its database says, 014
/// spec.md "A resumed draft"): it adds the optic under the name it had then,
/// "moving from" the Mossberg it has since left, and unmounts the light,
/// which is no longer on the Beretta. Resuming shows the optic as it is now,
/// moving from the Tikka, and no change for the light.
fn shared_pending_values(records: &SharedRecords) -> serde_json::Value {
    let label = |kind: &str, id: i64, make: &str, model: &str, type_name: &str| {
        serde_json::json!({
            "record": { "kind": kind, "id": id }, "make": make, "model": model,
            "nickname": null, "typeName": type_name, "serialNumber": null, "status": "active"
        })
    };
    serde_json::json!({
        "make": "Beretta", "model": "92FS", "serialNumber": "BER92-0417",
        "caliber": "9mm", "notes": "Swapped the grips for the walnut set; half typed",
        "mounted": {
            "adds": [{
                "label": label("accessory", records.optic, "Aimpoint", "Micro T-1", "Optic"),
                "from": label("firearm", records.mossberg, "Mossberg", "500", "Shotgun"),
            }],
            "removes": [format!("accessory:{}", records.light)],
        }
    })
}

/// A few firearms and accessories of their own.
fn seed_shared(conn: &Connection) -> SharedRecords {
    let add = |input: FirearmInput| {
        let label = format!("{} {}", input.make, input.model);
        must(firearm_ops::create_firearm(conn, &input, false, None), &label).id
    };
    let beretta = add(FirearmInput {
        estimated_value: Some(650),
        value_updated_on: None,
        verified_on: None,
        ..base("Beretta", "92FS", "BER92-0417", "9mm", HANDGUN)
    });
    // spec 008 US1: this photo, the first in this database, has the id 1 that
    // the main database's first photo (the Glock's thumbnail) has, with other
    // bytes, so a thumbnail kept across a switch shows the wrong image
    // (e2e/specs/session-isolation.e2e.ts).
    let (name, bytes) = seed_photo!("beretta-92fs-atf.jpg");
    let photo = must(photo_ops::add_photo(conn, RecordRef::Firearm(beretta), &bytes, name), name);
    assert_eq!(photo.id, 1, "the shared database's first photo must have id 1");
    let tikka = add(FirearmInput {
        estimated_value: Some(1_100),
        value_updated_on: None,
        verified_on: None,
        notes: text("Kept at the workshop"),
        ..base("Tikka", "T3x Lite", "TK-558120", ".308 Win", RIFLE)
    });
    let mossberg = add(FirearmInput {
        estimated_value: Some(400),
        value_updated_on: None,
        verified_on: None,
        ..base("Mossberg", "500", "MOS-V441872", "12 ga", SHOTGUN)
    });
    // 032 FR-011: scheduled on a policy that "Main collection" does not have
    // and that is still in force, so importing it from here asks what to do
    // about the policy.
    let field_trip = must(
        insurance_ops::create_policy(
            conn,
            &InsurancePolicyInput {
                name: "Field Trip Rider".into(),
                policy_number: "FT-48210".into(),
                insurance_company: "Heritage Fine Arts".into(),
                company_contact: text("1-800-555-0142"),
                agent_name: text("Pat Alvarez"),
                agent_contact: text("pat.alvarez@example.com"),
                notes: None,
                blanket_coverage_limit: None,
                limit_per_record: None,
                mounted_accessories_share_limit: None,
                covers_unattached_accessories: None,
                covers_every_storage_location: None,
                storage_location_ids: Vec::new(),
                effective_start_date: day(-60),
                effective_end_date: day(120),
            },
        ),
        "the shared database's policy",
    )
    .id;
    add(FirearmInput {
        estimated_value: Some(1_400),
        value_updated_on: None,
        verified_on: None,
        insurance_policy_id: Some(field_trip),
        scheduled_coverage_amount: Some(1_400),
        ..base("Marlin", "1895 Guide Gun", "MR-9318420", ".45-70 Government", RIFLE)
    });
    let accessory = |input: AccessoryInput| {
        let label = format!("{} {}", input.make, input.model);
        must(accessory_ops::create_accessory(conn, &input, None), &label).id
    };
    let optic = accessory(AccessoryInput {
        mounted_on: Some(RecordRef::Firearm(tikka)),
        ..bare_accessory(KIND_OPTIC, "Aimpoint", "Micro T-2")
    });
    let light = accessory(AccessoryInput {
        mounted_on: Some(RecordRef::Firearm(mossberg)),
        ..bare_accessory(KIND_LIGHT, "Surefire", "X300U")
    });
    SharedRecords { beretta, mossberg, optic, light }
}

/// Spreadsheets to try File > Import with, each shaped to hit a different
/// path: a clean import, conflicts with the seeded collection, and rows that
/// fail validation. Written next to the database, never imported here.
pub fn write_import_samples(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).expect("create the import samples directory");

    let row = |cells: &[(&str, &str)]| -> Vec<String> {
        for (name, _) in cells {
            assert!(FIREARM_COLUMNS.contains(name), "unknown spreadsheet column {name}");
        }
        FIREARM_COLUMNS
            .iter()
            .map(|column| {
                cells.iter().find(|(name, _)| name == column).map_or("", |(_, v)| *v).to_owned()
            })
            .collect()
    };
    let write = |name: &str, rows: Vec<Vec<String>>| {
        let mut writer = csv::Writer::from_path(dir.join(name)).expect("create an import sample");
        writer.write_record(FIREARM_COLUMNS).expect("write the header");
        for record in rows {
            writer.write_record(record).expect("write a row");
        }
        writer.flush().expect("flush an import sample");
    };
    // 004 FR-023: a sheet exported before
    // `cartridge` and `action_type` existed, so its header lacks both.
    let write_without = |name: &str, dropped: &[&str], rows: Vec<Vec<String>>| {
        let kept: Vec<usize> = (0..FIREARM_COLUMNS.len())
            .filter(|&index| !dropped.contains(&FIREARM_COLUMNS[index]))
            .collect();
        let mut writer = csv::Writer::from_path(dir.join(name)).expect("create an import sample");
        writer
            .write_record(kept.iter().map(|&index| FIREARM_COLUMNS[index]))
            .expect("write the header");
        for record in rows {
            writer.write_record(kept.iter().map(|&index| &record[index])).expect("write a row");
        }
        writer.flush().expect("flush an import sample");
    };

    write(
        "import-clean.csv",
        vec![
            row(&[
                ("make", "Beretta"),
                ("model", "A300 Ultima"),
                ("serial_number", "A300-1001"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "12 gauge"),
                ("firearm_type", "Shotgun"),
                ("estimated_value", "1100"),
                // 023 FR-020.
                ("value_updated", "2024-09-14"),
                ("last_verified", "2025-06-01"),
                ("acquisition_date", "2024-09-14"),
                ("barrel_length_in", "28"),
                ("overall_length_in", "48.5"),
                ("weight_oz", "113.5"),
                ("capacity", "4"),
                ("finish", "Black anodized"),
                ("condition", "New in box"),
                ("origin", "Domestic"),
                ("year_of_manufacture", "2023"),
            ]),
            row(&[
                ("make", "Tikka"),
                ("model", "T3x Lite"),
                ("nickname", "Deer Rifle"),
                ("serial_number", "T3-55210"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "6.5 Creedmoor"),
                ("firearm_type", "Rifle"),
                ("estimated_value", "$1,050"),
                // 009 FR-006: another case and surrounding spaces still find
                // the policy (the import's comparison).
                ("insurance_policy_name", " vault SCHEDULE "),
                ("scheduled_coverage_amount", "1200"),
                // A zero fraction beyond the precision, and any letter case.
                ("barrel_length_in", "24.500"),
                ("capacity", "3"),
                ("condition", "like new"),
                ("origin", "Imported"),
                ("country_of_manufacture", "Finland"),
                ("importer_name", "Beretta USA"),
            ]),
            // specs/002-firearm-identification: an importer-assigned main
            // serial with the original maker's marks entered separately
            // (002 contracts/ui-identification.md §8 example 3).
            row(&[
                ("make", "Ridgeline Arms"),
                ("model", "Imported CZ 75"),
                ("serial_number", "RA-70099"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("estimated_value", "600"),
                ("origin", "Imported"),
                ("country_of_manufacture", "Czech Republic"),
                ("importer_name", "Global Arms Import Co."),
                ("original_make", "CZ"),
                ("original_model", "75"),
                ("original_serial_number", "CZ-33221"),
            ]),
            // A record that is already disposed of, with its acquisition details.
            row(&[
                ("make", "Winchester"),
                ("model", "Model 94"),
                ("serial_number", "W94-88231"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".30-30 Win"),
                ("firearm_type", "Rifle"),
                ("accessories", "Leather sling, original box"),
                ("status", "disposed"),
                ("acquisition_type", "Bought"),
                ("acquisition_source", "Estate sale"),
                ("acquisition_date", "2016-05-21"),
                ("acquisition_price", "450"),
                ("disposition_type", "sold"),
                ("disposition_recipient", "Ridgeline Arms"),
                ("disposition_date", "2024-11-02"),
                ("disposition_price", "700"),
            ]),
            row(&[
                ("make", "Homebuilt"),
                ("model", "Flintlock Pistol Kit"),
                ("no_serial_attested", "TRUE"),
                ("caliber", ".50 black powder"),
                ("firearm_type", "Other"),
                ("estimated_value", "180"),
                ("notes", "Kit build; no serial number."),
            ]),
        ],
    );

    write(
        "import-conflicts.csv",
        vec![
            // Same make, model and serial as the seeded Glock, with a new value and note.
            row(&[
                ("make", "Glock"),
                ("model", "19 Gen5"),
                ("serial_number", "BXKT482"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("estimated_value", "600"),
                ("notes", "Updated by import."),
                ("finish", "Cerakote"),
            ]),
            // Matches the seeded Ruger 10/22 ignoring letter case.
            row(&[
                ("make", "RUGER"),
                ("model", "10/22 TAKEDOWN"),
                ("serial_number", "0012-34567"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".22 LR"),
                ("firearm_type", "Rifle"),
                ("estimated_value", "400"),
            ]),
            // Matches a disposed record only: still a conflict, but one where
            // "import as a duplicate" is allowed alongside overwrite and skip.
            row(&[
                ("make", "Kel-Tec"),
                ("model", "P32"),
                ("serial_number", "R3K123"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".32 ACP"),
                ("firearm_type", "Handgun"),
                ("estimated_value", "260"),
            ]),
            // No conflict at all.
            row(&[
                ("make", "Walther"),
                ("model", "PPK/S"),
                ("serial_number", "WA-20214"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".380 ACP"),
                ("firearm_type", "Handgun"),
                ("estimated_value", "750"),
            ]),
        ],
    );

    let tomorrow = (jiff::ZonedDateTime::now().date() + 1.day()).strftime("%Y-%m-%d").to_string();
    write(
        "import-errors.csv",
        vec![
            row(&[
                ("model", "No Make Given"),
                ("serial_number", "E-001"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
            ]),
            row(&[
                ("make", "Future"),
                ("model", "Acquisition"),
                ("serial_number", "E-002"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("acquisition_date", tomorrow.as_str()),
            ]),
            row(&[
                ("make", "Fractional"),
                ("model", "Price"),
                ("serial_number", "E-003"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("estimated_value", "500.50"),
            ]),
            // "Daily" is already an active firearm's nickname.
            row(&[
                ("make", "Nickname"),
                ("model", "Clash"),
                ("nickname", "Daily"),
                ("serial_number", "E-004"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
            ]),
            row(&[
                ("make", "Unknown"),
                ("model", "Type"),
                ("serial_number", "E-005"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Trebuchet"),
            ]),
            row(&[
                ("make", "Both"),
                ("model", "Serial And Attested"),
                ("serial_number", "E-006"),
                ("no_serial_attested", "TRUE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
            ]),
            row(&[
                ("make", "Text"),
                ("model", "Not A Number"),
                ("serial_number", "E-008"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("barrel_length_in", "sixteen"),
                ("weight_oz", "heavy"),
            ]),
            row(&[
                ("make", "Empty"),
                ("model", "Magazine"),
                ("serial_number", "E-009"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("capacity", "0"),
            ]),
            row(&[
                ("make", "Unknown"),
                ("model", "Condition"),
                ("serial_number", "E-010"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("condition", "Mint"),
            ]),
            row(&[
                ("make", "Good"),
                ("model", "Row Among The Bad"),
                ("serial_number", "E-007"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("estimated_value", "400"),
            ]),
            // 002 US4-3: not one of the three
            // accepted spellings (no `Reimported` alias).
            row(&[
                ("make", "Bad"),
                ("model", "Origin Spelling"),
                ("serial_number", "E-011"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("origin", "Reimported"),
            ]),
            // 002 US4-7: a year later than the current local year.
            row(&[
                ("make", "Future"),
                ("model", "Manufacture Year"),
                ("serial_number", "E-012"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("origin", "Domestic"),
                (
                    "year_of_manufacture",
                    &(i64::from(ZonedDateTime::now().date().year()) + 1).to_string(),
                ),
            ]),
            // 002 US4-4: country of manufacture is never allowed on a
            // re-imported row (it is displayed as the United States, never
            // stored).
            row(&[
                ("make", "Bad"),
                ("model", "Reimported Country"),
                ("serial_number", "E-013"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("origin", "Re-imported"),
                ("country_of_manufacture", "Germany"),
            ]),
            // 002 US4-6: original marks matching the seeded warning-demo pair
            // (Ridgeline Arms Imported Hi-Power A/B) — imports, but appears
            // under the import report's Warnings, not as a row error.
            row(&[
                ("make", "Century Arms"),
                ("model", "Hi-Power Clone"),
                ("serial_number", "E-014"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("origin", "Imported"),
                ("original_make", "Fabrique Nationale"),
                ("original_model", "High Power"),
                ("original_serial_number", "FN-70044"),
            ]),
        ],
    );

    // 004 US4: the report's "Calibers filled in
    // from the cartridge" and "Spellings matched to existing values"
    // sections, and the action and entry-rule row errors. Import it into the
    // seeded collection, which has "Smith & Wesson" on several firearms.
    write(
        "import-cartridges.csv",
        vec![
            // A blank caliber beside a catalog cartridge: filled in as 9mm
            // (built-in).
            row(&[
                ("make", "Sig Sauer"),
                ("model", "P365"),
                ("serial_number", "C-001"),
                ("no_serial_attested", "FALSE"),
                ("cartridge", "9x19mm Parabellum"),
                ("action_type", "Semi-automatic"),
                ("firearm_type", "Handgun"),
            ]),
            // A custom cartridge whose bore can be guessed: filled in as .30
            // (guessed).
            row(&[
                ("make", "Thompson/Center"),
                ("model", "Contender"),
                ("serial_number", "C-002"),
                ("no_serial_attested", "FALSE"),
                ("cartridge", ".30 Custom Improved"),
                ("action_type", "Single shot (other)"),
                ("firearm_type", "Rifle"),
            ]),
            // A same-notation variant of a make on record, and of the
            // catalog's cartridge name: both are matched to the spelling in
            // use and listed. The action is matched ignoring letter case.
            row(&[
                ("make", "smith and wesson"),
                ("model", "Model 15"),
                ("serial_number", "C-003"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("cartridge", "9X19mm PARABELLUM"),
                ("action_type", "REVOLVER"),
                ("firearm_type", "Handgun"),
            ]),
            // A custom cartridge with no readable bore and no caliber: a
            // row error.
            row(&[
                ("make", "Wildcat Arms"),
                ("model", "One-Off"),
                ("serial_number", "C-004"),
                ("no_serial_attested", "FALSE"),
                ("cartridge", "Wildcat Special"),
                ("firearm_type", "Rifle"),
            ]),
            // An action that isn't on the list: a row error.
            row(&[
                ("make", "Pedersoli"),
                ("model", "Kentucky"),
                ("serial_number", "C-005"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".45"),
                ("action_type", "flintlockish"),
                ("firearm_type", "Rifle"),
            ]),
            // An action the firearm's type doesn't have: a row error.
            row(&[
                ("make", "Mossberg"),
                ("model", "Handgun Pump"),
                ("serial_number", "C-006"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "12 gauge"),
                ("action_type", "Pump action"),
                ("firearm_type", "Handgun"),
            ]),
        ],
    );

    // A sheet exported before this feature: no `cartridge` or `action_type`
    // column, and every later column still lands in its own field.
    write_without(
        "import-before-cartridges.csv",
        &["cartridge", "action_type"],
        vec![row(&[
            ("make", "Ruger"),
            ("model", "10/22"),
            ("serial_number", "L-001"),
            ("no_serial_attested", "FALSE"),
            ("caliber", ".22 LR"),
            ("firearm_type", "Rifle"),
            ("notes", "From a sheet exported before cartridges and actions were recorded."),
        ])],
    );

    // 005 US4: a round-trip sheet, as export
    // writes it: a suppressor and two registered firearms, one of them with a
    // same-notation variant of a form on record ("FORM 4") that import
    // matches and lists under "Spellings matched to existing values".
    write(
        "import-registrations.csv",
        vec![
            row(&[
                ("make", "Dead Air"),
                ("model", "Sandman-S"),
                ("serial_number", "R-001"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".30"),
                ("firearm_type", "Suppressor"),
                ("registered_as", "Suppressor"),
                ("registration_form", "Form 4"),
                ("registration_approved", "2024-03-05"),
                ("registered_to", "Alex Example"),
            ]),
            row(&[
                ("make", "Ruger"),
                ("model", "Mini-14 Tactical"),
                ("serial_number", "R-002"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "5.56mm"),
                ("firearm_type", "Rifle"),
                ("registered_as", "short-barreled rifle"),
                ("registration_form", "FORM 1"),
                ("registered_to", "Example Arms Trust"),
            ]),
            row(&[
                ("make", "Colt"),
                ("model", "M16A1"),
                ("serial_number", "R-003"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "5.56mm"),
                ("action_type", "Automatic or select-fire"),
                ("firearm_type", "Rifle"),
                ("registered_as", "Machine gun"),
                ("registration_form", "Form 4"),
                ("registration_approved", "1985-06-01"),
            ]),
        ],
    );

    // Row errors: an unknown classification, details with no classification,
    // a future approved date, a Suppressor row with an action, a barrel
    // length and a capacity (all three reported on the one row), and a
    // Suppressor row with a rated cartridge and a blank caliber, which isn't
    // worked out from the cartridge (005 research.md §15).
    write(
        "import-registration-errors.csv",
        vec![
            row(&[
                ("make", "Wildcat Arms"),
                ("model", "Short Barrel"),
                ("serial_number", "E-001"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "12 gauge"),
                ("firearm_type", "Shotgun"),
                ("registered_as", "Short barrel shotgun"),
            ]),
            row(&[
                ("make", "Wildcat Arms"),
                ("model", "No Classification"),
                ("serial_number", "E-002"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("registration_form", "Form 4"),
                ("registered_to", "Alex Example"),
            ]),
            row(&[
                ("make", "Wildcat Arms"),
                ("model", "Future Approval"),
                ("serial_number", "E-003"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("firearm_type", "Handgun"),
                ("registered_as", "Suppressor"),
                ("registration_approved", "2999-01-01"),
            ]),
            row(&[
                ("make", "Wildcat Arms"),
                ("model", "Silencer With Action"),
                ("serial_number", "E-004"),
                ("no_serial_attested", "FALSE"),
                ("caliber", "9mm"),
                ("action_type", "Semi-automatic"),
                ("barrel_length_in", "4"),
                ("capacity", "10"),
                ("firearm_type", "Suppressor"),
                ("registered_as", "Suppressor"),
            ]),
            row(&[
                ("make", "Wildcat Arms"),
                ("model", "Rated Only"),
                ("serial_number", "E-005"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ""),
                ("cartridge", ".300 Winchester Magnum"),
                ("firearm_type", "Suppressor"),
            ]),
        ],
    );

    // A sheet exported before this feature: none of the four registration
    // columns, and the row imports with no classification.
    write_without(
        "import-before-registrations.csv",
        &["registered_as", "registration_form", "registration_approved", "registered_to"],
        vec![row(&[
            ("make", "Savage"),
            ("model", "Model 110"),
            ("serial_number", "P-001"),
            ("no_serial_attested", "FALSE"),
            ("caliber", ".308"),
            ("firearm_type", "Rifle"),
            ("notes", "From a sheet exported before registrations were recorded."),
        ])],
    );

    write_accessory_import_samples(dir, &row);
    write_label_import_samples(dir, &row);
    write_policy_import_samples(dir, &row);
    write_location_import_samples(dir);
    write_over_limit_import_sample(dir);
    write_date_and_sheet_import_samples(dir, &row);

    // Issue #56: a row matching the seeded "Stripped lower" by make, model
    // and serial number marks it sold, so choosing "Replace existing" asks
    // which of the records mounted on it (an upper carrying a scope, which
    // carries a red dot, and a light) go with it.
    write(
        "import-dispose-receiver.csv",
        vec![row(&[
            ("make", "LaRue Tactical"),
            ("model", "PredatAR lower"),
            ("nickname", "Stripped lower"),
            ("serial_number", "LT-L-30915"),
            ("no_serial_attested", "FALSE"),
            ("caliber", ".223"),
            ("firearm_type", "Rifle"),
            ("status", "disposed"),
            ("disposition_type", "sold"),
            ("disposition_recipient", "Kestrel Outfitters"),
            ("disposition_date", "2025-09-12"),
            ("disposition_price", "400"),
        ])],
    );

    // 006 US5-7: a sheet exported before this feature
    // has neither `record_id` nor `mounted_on`, and imports as it always did.
    write_without(
        "import-before-accessories.csv",
        &["record_id", "mounted_on"],
        vec![row(&[
            ("make", "Remington"),
            ("model", "870 Express"),
            ("serial_number", "A-001"),
            ("no_serial_attested", "FALSE"),
            ("caliber", "12 gauge"),
            ("firearm_type", "Shotgun"),
            ("notes", "From a sheet exported before accessories were recorded."),
        ])],
    );

    dir.to_path_buf()
}

/// 008 FR-006: a workbook the import refuses as a whole,
/// to see the refusal in the dialog's banner. `import-refused-too-many-sheets.xlsx`
/// has 20 sheets, each with `x` in A1, where an import takes at most 16
/// (`import_reader::limits::MAX_SHEETS`); nothing in it is read as a record.
fn write_over_limit_import_sample(dir: &Path) {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for number in 1..=20 {
        let sheet = workbook.add_worksheet();
        sheet.set_name(format!("Over the limit {number}")).expect("name a sheet");
        sheet.write_string(0, 0, "x").expect("write a cell");
    }
    workbook
        .save(dir.join("import-refused-too-many-sheets.xlsx"))
        .expect("save the over-limit sample workbook");
}

/// Builds a sample row from named cells.
type RowBuilder = dyn Fn(&[(&str, &str)]) -> Vec<String>;

/// specs/018-import-dates-and-sheets: dates and sheets on import.
/// - `import-dates-and-sheets.xlsx`: date cells in every firearm date column
///   and the accessory's acquisition date, shown in several formats ("Dates
///   Cell" acquired 2024-03-01, shown as 3/1/2024), a row whose text date
///   `03/04/2024` is ambiguous, a "Notes" sheet the report names as skipped,
///   and an empty sheet it doesn't.
/// - `import-written-dates.csv`: dates written in the accepted forms, one
///   ambiguous and one with a two-digit year.
/// - `import-no-table.xlsx`: only a "Notes" sheet, so the import stops.
fn write_date_and_sheet_import_samples(dir: &Path, firearm_row: &RowBuilder) {
    use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, Worksheet};

    let firearm = |make: &str, model: &str, serial: &str, extra: &[(&str, &str)]| {
        let mut cells = vec![
            ("make", make),
            ("model", model),
            ("serial_number", serial),
            ("no_serial_attested", "FALSE"),
            ("caliber", "9mm"),
            ("firearm_type", "Handgun"),
        ];
        cells.extend_from_slice(extra);
        firearm_row(&cells)
    };
    let text_row = |sheet: &mut Worksheet, row: u32, cells: &[String]| {
        for (column, value) in cells.iter().enumerate() {
            if !value.is_empty() {
                sheet.write_string(row, column as u16, value).expect("write a cell");
            }
        }
    };
    let date = |sheet: &mut Worksheet, row: u32, column: &str, ymd: (u16, u8, u8), shown: &str| {
        let columns: &[&str] = if FIREARM_COLUMNS.contains(&column) && sheet.name() != "Accessories"
        {
            FIREARM_COLUMNS
        } else {
            ACCESSORY_COLUMNS
        };
        let at = columns.iter().position(|c| *c == column).expect("a date column") as u16;
        let day = ExcelDateTime::from_ymd(ymd.0, ymd.1, ymd.2).expect("a real day");
        sheet
            .write_datetime_with_format(row, at, &day, &Format::new().set_num_format(shown))
            .expect("write a date cell");
    };
    let header = |sheet: &mut Worksheet, columns: &[&str]| {
        for (column, name) in columns.iter().enumerate() {
            sheet.write_string(0, column as u16, *name).expect("write a header");
        }
    };

    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Firearms").expect("name a sheet");
    header(sheet, FIREARM_COLUMNS);
    text_row(sheet, 1, &firearm("Dates", "Cell", "DC-001", &[]));
    date(sheet, 1, "acquisition_date", (2024, 3, 1), "m/d/yyyy");
    let disposed = [
        ("status", "disposed"),
        ("disposition_type", "sold"),
        ("disposition_recipient", "Sam Seller"),
    ];
    text_row(sheet, 2, &firearm("Dates", "Disposed", "DC-002", &disposed));
    date(sheet, 2, "acquisition_date", (2019, 5, 4), "d-mmm-yy");
    date(sheet, 2, "disposition_date", (2024, 2, 10), "dddd, mmmm d, yyyy");
    let registered = [("registered_as", "Suppressor"), ("registration_form", "Form 4")];
    text_row(sheet, 3, &firearm("Dates", "Registered", "DC-003", &registered));
    date(sheet, 3, "registration_approved", (2023, 8, 17), "yyyy-mm-dd");
    text_row(
        sheet,
        4,
        &firearm("Dates", "Ambiguous", "DC-004", &[("acquisition_date", "03/04/2024")]),
    );
    let sheet = workbook.add_worksheet();
    sheet.set_name("Accessories").expect("name a sheet");
    header(sheet, ACCESSORY_COLUMNS);
    let accessory: Vec<String> = ACCESSORY_COLUMNS
        .iter()
        .map(|column| {
            match *column {
                "kind" => "Optic",
                "make" => "Dates",
                "model" => "Scope",
                "status" => "active",
                _ => "",
            }
            .to_owned()
        })
        .collect();
    text_row(sheet, 1, &accessory);
    date(sheet, 1, "acquisition_date", (2022, 2, 28), "d mmmm yyyy");
    let sheet = workbook.add_worksheet();
    sheet.set_name("Notes").expect("name a sheet");
    sheet.write_string(0, 0, "Notes").expect("write a cell");
    sheet
        .write_string(1, 0, "Typed in a spreadsheet program, dates and all.")
        .expect("write a cell");
    workbook.add_worksheet().set_name("Empty").expect("name a sheet");
    workbook.save(dir.join("import-dates-and-sheets.xlsx")).expect("save the dates sample");

    let mut writer = csv::Writer::from_path(dir.join("import-written-dates.csv"))
        .expect("create the written dates sample");
    writer.write_record(FIREARM_COLUMNS).expect("write the header");
    for (model, serial, written) in [
        ("Slash", "WD-001", "2024/03/01"),
        ("Long", "WD-002", "1 March 2024"),
        ("Month First", "WD-003", "Mar 1, 2024"),
        ("Day First", "WD-004", "13/04/2024"),
        ("Ambiguous", "WD-005", "03/04/2024"),
        ("Short Year", "WD-006", "3/1/24"),
    ] {
        writer
            .write_record(firearm("Written", model, serial, &[("acquisition_date", written)]))
            .expect("write a row");
    }
    writer.flush().expect("flush the written dates sample");

    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Notes").expect("name a sheet");
    sheet.write_string(0, 0, "Notes").expect("write a cell");
    sheet.write_string(1, 0, "No table here.").expect("write a cell");
    workbook.save(dir.join("import-no-table.xlsx")).expect("save the no-table sample");
}

/// 016 US1, US2, US4: the policy table. Pick the two files together:
/// - `import-policies.csv`: every policy column is filled across its rows.
///   Rows by the sheet's numbers, the header being row 1 (issue #360):
///   - Row 2: a new blanket policy, dated clear of the seeded blankets.
///   - Row 3: a new schedule-only policy.
///   - Row 4: the seeded "Collector Schedule" by name, in other case, with a
///     new agent contact, which is a decision to keep or replace (two
///     choices only).
///   - Row 5: a policy without its policy number, which fails.
/// - `import-policies-firearms.csv`:
///   - Row 2: a firearm scheduled under row 3's new policy.
///   - Row 3: a firearm naming row 5's policy, which fails naming that row.
fn write_policy_import_samples(dir: &Path, firearm_row: &RowBuilder) {
    let row = |cells: &[(&str, &str)]| -> Vec<String> {
        for (name, _) in cells {
            assert!(POLICY_COLUMNS.contains(name), "unknown spreadsheet column {name}");
        }
        POLICY_COLUMNS
            .iter()
            .map(|column| {
                cells.iter().find(|(name, _)| name == column).map_or("", |(_, v)| *v).to_owned()
            })
            .collect()
    };
    let write = |name: &str, columns: &[&str], rows: &[Vec<String>]| {
        let mut writer = csv::Writer::from_path(dir.join(name)).expect("create an import sample");
        writer.write_record(columns).expect("write the header");
        for record in rows {
            writer.write_record(record).expect("write a row");
        }
        writer.flush().expect("flush an import sample");
    };

    write(
        "import-policies.csv",
        POLICY_COLUMNS,
        &[
            row(&[
                ("record_id", "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c41"),
                ("name", "Homeowners Blanket 2031"),
                ("policy_number", "HB-2031-10457"),
                ("insurance_company", "Cascade Mutual"),
                ("unscheduled_coverage_limit", "40000"),
                ("limit_per_firearm_or_accessory", "2500"),
                ("mounted_accessories_share_limit", "TRUE"),
                ("covers_unattached_accessories", "FALSE"),
                // 029 FR-012: one name to a line, each added if no location has it.
                ("covers_every_storage_location", "FALSE"),
                ("covered_storage_locations", "Home\nCabin\nStorage unit"),
                ("effective_start_date", "2031-01-01"),
                ("effective_end_date", "2032-01-01"),
                ("company_contact", "1-800-555-0142"),
                ("agent_name", "Pat Alvarez"),
                ("agent_contact", "pat.alvarez@example.com"),
                ("notes", "Quoted for the year after next."),
            ]),
            row(&[
                ("name", "Gun Show Rider"),
                ("policy_number", "GS-20417"),
                ("insurance_company", "Heritage Fine Arts"),
                ("effective_start_date", "2026-03-01"),
                ("effective_end_date", "2027-03-01"),
            ]),
            row(&[
                ("name", "collector schedule"),
                ("policy_number", "CS-771204"),
                ("insurance_company", "Heritage Fine Arts"),
                ("effective_start_date", "2026-01-01"),
                ("effective_end_date", "2027-01-01"),
                ("agent_contact", "claims@heritage.example.com"),
            ]),
            row(&[
                ("name", "Range Day Rider"),
                ("insurance_company", "Cascade Mutual"),
                ("effective_start_date", "2026-05-01"),
                ("effective_end_date", "2027-05-01"),
            ]),
        ],
    );
    write(
        "import-policies-firearms.csv",
        FIREARM_COLUMNS,
        &[
            firearm_row(&[
                ("make", "Henry"),
                ("model", "Big Boy"),
                ("serial_number", "BB-20417"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".44 Magnum"),
                ("firearm_type", "Rifle"),
                ("insurance_policy_name", "Gun Show Rider"),
                ("scheduled_coverage_amount", "950"),
                ("storage_location", "Cabin"),
            ]),
            firearm_row(&[
                ("make", "Marlin"),
                ("model", "1894"),
                ("serial_number", "MR-1894-07"),
                ("no_serial_attested", "FALSE"),
                ("caliber", ".357 Magnum"),
                ("firearm_type", "Rifle"),
                ("insurance_policy_name", "Range Day Rider"),
                ("scheduled_coverage_amount", "700"),
            ]),
        ],
    );
}

/// 029 FR-012: the storage locations table, which is a file of its own.
/// - `import-storage-locations.csv`: a location the database has, with other
///   notes (a warning that they weren't changed), one it hasn't (made), a second
///   row for a name (a row error), and a row with no name (a row error).
fn write_location_import_samples(dir: &Path) {
    let mut writer =
        csv::Writer::from_path(dir.join("import-storage-locations.csv")).expect("create a sample");
    writer.write_record(STORAGE_LOCATION_COLUMNS).expect("write the header");
    for record in [
        ["Home", "Another note, which isn't used: Home is already here."],
        ["Lake house", "Boat shed, behind the padlocked door."],
        ["lake house", "A second row for the same place."],
        ["", "A row with no name."],
    ] {
        writer.write_record(record).expect("write a row");
    }
    writer.flush().expect("flush an import sample");
}

/// Record identifiers the accessory samples name each other by. They are
/// fixed so a sample's rows can be mounted on one another; they exist in no
/// seeded database, so no sample matches a seeded record by identifier.
mod sample_ids {
    pub const RIFLE: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c01";
    pub const SUPPRESSOR: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c02";
    pub const OPTIC: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c11";
    pub const MAGAZINE: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c12";
    pub const BARREL: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c13";
    pub const SLING: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c14";
    pub const UPPER: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c15";
    pub const RAIL: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c16";
    /// Held by no record anywhere.
    pub const NOBODY: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7cff";
    pub const WARN_A: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c21";
    pub const WARN_DISPOSED: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c22";
    pub const WARN_LOOP_1: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c23";
    pub const WARN_LOOP_2: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c24";
    pub const WARN_ITEM: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c25";
    pub const ERROR_TWICE: &str = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c31";
}

/// 038: the `label` column, which links rows of one import with no record ID.
/// Pick the two files together.
/// - `import-label-firearms.csv` + `import-label-accessories.csv`: a rifle and
///   a suppressor on it, each accessory mounted on a label (one in another
///   letter case, one on an accessory), and one of each warning: no row has
///   the label, the labelled row failed, two rows have it.
fn write_label_import_samples(dir: &Path, firearm_row: &RowBuilder) {
    let accessory_row = |cells: &[(&str, &str)]| -> Vec<String> {
        ACCESSORY_COLUMNS
            .iter()
            .map(|column| {
                cells.iter().find(|(name, _)| name == column).map_or("", |(_, v)| *v).to_owned()
            })
            .collect()
    };
    let write = |name: &str, columns: &[&str], rows: Vec<Vec<String>>| {
        let mut writer = csv::Writer::from_path(dir.join(name)).expect("create an import sample");
        writer
            .write_record(columns.iter().copied().chain(IMPORT_ONLY_COLUMNS.iter().copied()))
            .expect("write the header");
        for record in rows {
            writer.write_record(record).expect("write a row");
        }
        writer.flush().expect("flush an import sample");
    };
    // `label` is the last column of both tables, after the export columns.
    let labelled = |mut row: Vec<String>, label: &str| {
        row.push(label.to_owned());
        row
    };
    let firearm = |make: &str, model: &str, serial: &str, kind: &str, extra: &[(&str, &str)]| {
        let mut cells = vec![
            ("make", make),
            ("model", model),
            ("serial_number", serial),
            ("no_serial_attested", "FALSE"),
            ("caliber", "5.56mm"),
            ("firearm_type", kind),
        ];
        cells.extend_from_slice(extra);
        firearm_row(&cells)
    };
    write(
        "import-label-firearms.csv",
        FIREARM_COLUMNS,
        vec![
            labelled(firearm("Daniel Defense", "DDM4 Label", "DD-80011", "Rifle", &[]), "rifle"),
            // A firearm mounted on a labelled firearm.
            labelled(
                firearm(
                    "Dead Air",
                    "Wolfman Label",
                    "DA-80021",
                    "Suppressor",
                    &[("mounted_on", "rifle")],
                ),
                "can",
            ),
            // Two rows with one label: an accessory naming it is left unmounted.
            labelled(firearm("Ruger", "10/22 Label", "RG-80031", "Rifle", &[]), "twin"),
            labelled(firearm("Savage", "Axis Label", "SV-80041", "Rifle", &[]), "twin"),
            // A row that fails (no model): an accessory naming it is left unmounted.
            labelled(firearm("Glock", "", "GL-80051", "Handgun", &[]), "broken"),
        ],
    );
    write(
        "import-label-accessories.csv",
        ACCESSORY_COLUMNS,
        vec![
            labelled(
                accessory_row(&[
                    ("kind", "Optic"),
                    ("make", "Aimpoint"),
                    ("model", "T-2 Label"),
                    ("mounted_on", "rifle"),
                ]),
                "",
            ),
            // Another letter case finds the same label.
            labelled(
                accessory_row(&[
                    ("kind", "Light or laser"),
                    ("make", "Surefire"),
                    ("model", "M600 Label"),
                    ("mounted_on", "RIFLE"),
                ]),
                "",
            ),
            // An accessory on an accessory of this file.
            labelled(
                accessory_row(&[
                    ("kind", "Mount or rail"),
                    ("make", "Midwest"),
                    ("model", "Rail Label"),
                ]),
                "rail",
            ),
            labelled(
                accessory_row(&[
                    ("kind", "Optic"),
                    ("make", "Holosun"),
                    ("model", "503 Label"),
                    ("mounted_on", "rail"),
                ]),
                "",
            ),
            // The three warnings.
            labelled(
                accessory_row(&[
                    ("kind", "Sling"),
                    ("make", "Magpul"),
                    ("model", "Sling No Label"),
                    ("mounted_on", "rifel"),
                ]),
                "",
            ),
            labelled(
                accessory_row(&[
                    ("kind", "Sling"),
                    ("make", "Blue Force"),
                    ("model", "Sling Failed Label"),
                    ("mounted_on", "broken"),
                ]),
                "",
            ),
            labelled(
                accessory_row(&[
                    ("kind", "Sling"),
                    ("make", "Viking"),
                    ("model", "Sling Twin Label"),
                    ("mounted_on", "twin"),
                ]),
                "",
            ),
        ],
    );
}

/// 006 US5: the accessory table and the record
/// identifier and mount columns of both tables.
/// - `import-mounts-firearms.csv` + `import-accessories.csv`: pick the two
///   files together. A rifle, an optic on it, a suppressor on an upper, and
///   more; every accessory column but the export-only ones is filled.
/// - `import-collection.xlsx`: both tables as the two sheets of one workbook.
/// - `import-accessory-mount-warnings.csv`: each of the four mount warnings
///   and a disposed record that can't be mounted.
/// - `import-accessory-errors.csv`: accessory row errors.
fn write_accessory_import_samples(dir: &Path, firearm_row: &RowBuilder) {
    use sample_ids as id;

    let row = |cells: &[(&str, &str)]| -> Vec<String> {
        for (name, _) in cells {
            assert!(ACCESSORY_COLUMNS.contains(name), "unknown spreadsheet column {name}");
        }
        ACCESSORY_COLUMNS
            .iter()
            .map(|column| {
                cells.iter().find(|(name, _)| name == column).map_or("", |(_, v)| *v).to_owned()
            })
            .collect()
    };
    let write = |name: &str, columns: &[&str], rows: &[Vec<String>]| {
        let mut writer = csv::Writer::from_path(dir.join(name)).expect("create an import sample");
        writer.write_record(columns).expect("write the header");
        for record in rows {
            writer.write_record(record).expect("write a row");
        }
        writer.flush().expect("flush an import sample");
    };

    let firearms = vec![
        firearm_row(&[
            ("record_id", id::RIFLE),
            ("make", "Daniel Defense"),
            ("model", "DDM4 V7"),
            ("serial_number", "DD-70011"),
            ("no_serial_attested", "FALSE"),
            ("caliber", "5.56mm"),
            ("firearm_type", "Rifle"),
            ("estimated_value", "1800"),
            // 023 FR-020.
            ("value_updated", "2025-11-02"),
            ("last_verified", "2026-01-15"),
            // 029 FR-012: what is mounted on it is wherever it is.
            ("storage_location", "Home"),
        ]),
        // A firearm on an accessory (an upper) of the accessory file.
        firearm_row(&[
            ("record_id", id::SUPPRESSOR),
            ("make", "Dead Air"),
            ("model", "Wolfman"),
            ("serial_number", "DA-60021"),
            ("no_serial_attested", "FALSE"),
            ("caliber", ".30"),
            ("firearm_type", "Suppressor"),
            ("estimated_value", "950"),
            ("mounted_on", id::UPPER),
        ]),
    ];
    write("import-mounts-firearms.csv", FIREARM_COLUMNS, &firearms);

    let accessories = vec![
        // Every column but the export-only ones, on an optic mounted on the rifle.
        row(&[
            ("record_id", id::OPTIC),
            ("kind", "Optic"),
            ("make", "Leupold"),
            ("model", "VX-5HD"),
            ("serial_number", "OP-5521"),
            ("caliber", ".308 Winchester"),
            ("cartridge", ".308 Winchester"),
            ("notes", "Mounted for the match season."),
            ("status", "active"),
            ("estimated_value", "1100"),
            // 023 FR-020.
            ("value_updated", "2025-04-20"),
            ("last_verified", "2026-02-11"),
            ("acquisition_type", "traded"),
            ("acquisition_source", "Online"),
            ("acquisition_date", "2023-05-01"),
            ("acquisition_price", "1000"),
            ("insurance_policy_name", "Vault Schedule"),
            ("scheduled_coverage_amount", "900"),
            ("mounted_on", id::RIFLE),
            // 029 FR-012: a mounted row's own location is not used, and the report
            // says so, since the rifle it is on is at home.
            ("storage_location", "Cabin"),
        ]),
        // A blank caliber, worked out from the cartridge and listed in the
        // report.
        row(&[
            ("record_id", id::MAGAZINE),
            ("kind", "Magazine"),
            ("make", "Magpul"),
            ("model", "PMAG"),
            ("cartridge", "9x19mm Parabellum"),
            ("estimated_value", "20"),
            // 029 FR-012: a name no location has yet is added.
            ("storage_location", "Range locker"),
        ]),
        row(&[
            ("record_id", id::BARREL),
            ("kind", "Barrel"),
            ("make", "Criterion"),
            ("model", "Hybrid barrel"),
        ]),
        // A disposed accessory, with its disposition.
        row(&[
            ("record_id", id::SLING),
            ("kind", "Sling"),
            ("make", "Blue Force Gear"),
            ("model", "Vickers sling"),
            ("status", "disposed"),
            ("disposition_type", "sold"),
            ("disposition_recipient", "Sam Example"),
            ("disposition_date", "2025-07-01"),
            ("disposition_price", "15"),
        ]),
        row(&[
            ("record_id", id::UPPER),
            ("kind", "Upper receiver"),
            ("make", "Daniel Defense"),
            ("model", "DDM4 Upper"),
            ("estimated_value", "700"),
        ]),
        // An accessory on an accessory.
        row(&[
            ("record_id", id::RAIL),
            ("kind", "Mount or rail"),
            ("make", "ADM"),
            ("model", "AD-RECON mount"),
            ("mounted_on", id::OPTIC),
        ]),
        // No identifier: gets a new one. The kind is matched ignoring case.
        row(&[("kind", "case"), ("make", "Pelican"), ("model", "1750")]),
    ];
    write("import-accessories.csv", ACCESSORY_COLUMNS, &accessories);

    // Both tables in one workbook (006 FR-022), the accessory sheet mounted on
    // the firearm sheet and the reverse.
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for (name, columns, rows) in
        [("Firearms", FIREARM_COLUMNS, &firearms), ("Accessories", ACCESSORY_COLUMNS, &accessories)]
    {
        let sheet = workbook.add_worksheet();
        sheet.set_name(name).expect("name a sheet");
        for (c, header) in columns.iter().enumerate() {
            sheet.write_string(0, c as u16, *header).expect("write a header");
        }
        for (r, record) in rows.iter().enumerate() {
            for (c, cell) in record.iter().enumerate() {
                sheet.write_string((r + 1) as u32, c as u16, cell).expect("write a cell");
            }
        }
    }
    workbook.save(dir.join("import-collection.xlsx")).expect("save the sample workbook");

    // Each mount warning, in the report's Warnings (006 FR-023). Every row
    // imports, unmounted.
    let disposed = [
        ("status", "disposed"),
        ("disposition_type", "gifted"),
        ("disposition_recipient", "Sam Example"),
        ("disposition_date", "2025-07-01"),
    ];
    let mut host_gone = vec![
        ("record_id", id::WARN_DISPOSED),
        ("kind", "Sling"),
        ("make", "Magpul"),
        ("model", "MS1 sling"),
    ];
    host_gone.extend_from_slice(&disposed);
    let mut item_gone = vec![
        ("record_id", id::WARN_ITEM),
        ("kind", "Optic"),
        ("make", "Burris"),
        ("model", "Fullfield IV"),
    ];
    item_gone.extend_from_slice(&disposed);
    item_gone.push(("mounted_on", id::WARN_A));
    write(
        "import-accessory-mount-warnings.csv",
        ACCESSORY_COLUMNS,
        &[
            // No record has this identifier.
            row(&[
                ("record_id", id::WARN_A),
                ("kind", "Optic"),
                ("make", "Nikon"),
                ("model", "Monarch 3"),
                ("mounted_on", id::NOBODY),
            ]),
            row(&host_gone),
            // Its host is disposed.
            row(&[
                ("kind", "Optic"),
                ("make", "Bushnell"),
                ("model", "Elite 4500"),
                ("mounted_on", id::WARN_DISPOSED),
            ]),
            // Not an identifier, and no row of the file has it as a label (038).
            row(&[
                ("kind", "Optic"),
                ("make", "Sig Sauer"),
                ("model", "Romeo5"),
                ("mounted_on", "not-a-record-id"),
            ]),
            // Two rows mounted on each other: the later is left unmounted.
            row(&[
                ("record_id", id::WARN_LOOP_1),
                ("kind", "Light or laser"),
                ("make", "Streamlight"),
                ("model", "TLR-1"),
                ("mounted_on", id::WARN_LOOP_2),
            ]),
            row(&[
                ("record_id", id::WARN_LOOP_2),
                ("kind", "Light or laser"),
                ("make", "Crimson Trace"),
                ("model", "LiNQ"),
                ("mounted_on", id::WARN_LOOP_1),
            ]),
            // A disposed record is never mounted.
            row(&item_gone),
        ],
    );

    write(
        "import-accessory-errors.csv",
        ACCESSORY_COLUMNS,
        &[
            row(&[("make", "No Kind Given"), ("model", "X")]),
            row(&[("kind", "Optic"), ("model", "No Make Given")]),
            row(&[("kind", "Optic"), ("make", "No Model Given")]),
            row(&[("kind", "Frobnicator"), ("make", "Unknown Kind"), ("model", "X")]),
            row(&[
                ("kind", "Optic"),
                ("make", "Fractional"),
                ("model", "X"),
                ("estimated_value", "12.50"),
            ]),
            row(&[
                ("kind", "Optic"),
                ("make", "Bad Date"),
                ("model", "X"),
                ("acquisition_date", "next week"),
            ]),
            row(&[
                ("record_id", "xyz"),
                ("kind", "Optic"),
                ("make", "Bad Record ID"),
                ("model", "X"),
            ]),
            row(&[
                ("record_id", id::ERROR_TWICE),
                ("kind", "Optic"),
                ("make", "First Use"),
                ("model", "X"),
            ]),
            row(&[
                ("record_id", id::ERROR_TWICE),
                ("kind", "Optic"),
                ("make", "Second Use"),
                ("model", "X"),
            ]),
            row(&[
                ("kind", "Optic"),
                ("make", "Disposed Without Details"),
                ("model", "X"),
                ("status", "disposed"),
            ]),
            row(&[("kind", "Optic"), ("make", "Good Row Among The Bad"), ("model", "X")]),
        ],
    );
}

// ---------------------------------------------------------------------------
// Read-back summary
// ---------------------------------------------------------------------------

/// Reads the result back through the same queries the app's views use, so
/// what is printed is what the app will show.
fn print_summary(conn: &Connection) {
    let listing = must(
        firearm_ops::list_firearms(
            conn,
            &ListFirearmsInput { include_disposed: true, ..Default::default() },
        ),
        "the read-back listing",
    );
    let all: Vec<_> = listing.groups.iter().flat_map(|g| &g.firearms).collect();
    let active = all.iter().filter(|f| f.status == FirearmStatus::Active).count();
    println!("Seeded {} firearms ({} active, {} disposed)", all.len(), active, all.len() - active);

    let mut by_warning = std::collections::BTreeMap::<String, Vec<String>>::new();
    for f in all.iter().filter(|f| f.status == FirearmStatus::Active) {
        let key = format!("{:?}", f.insurance_warning);
        by_warning.entry(key).or_default().push(format!("{} {}", f.make, f.model));
    }
    for (warning, names) in &by_warning {
        let shown: Vec<_> = names.iter().take(4).cloned().collect();
        let more = names.len().saturating_sub(shown.len());
        let tail = if more > 0 { format!(", +{more} more") } else { String::new() };
        println!("  {warning:<13} {:>3}  {}{tail}", names.len(), shown.join("; "));
    }

    let value = must(insurance_ops::get_value_summary(conn), "the value summary");
    println!("Collection value: ${}", value.collection_total);
    if let Some(blanket) = value.unscheduled.into_iter().next() {
        println!(
            "Unscheduled coverage ({}): ${} counted of ${} limit across {} firearms, \
             {} over the limit per record, ${} short",
            blanket.policy_name,
            blanket.counted_total,
            blanket.limit,
            blanket.firearm_count,
            blanket.over_limit_per_record.len(),
            blanket.shortfall
        );
    }
}
