//! Keeps the human-testing seed (`examples/human_seed.rs`, run by
//! `scripts/human-testing.sh`) in step with the data model. The seed builds
//! its records through the same `ops` layer as the app, so a new column
//! compiles fine and quietly stays empty; a person testing by hand would then
//! never see the feature. This runs the real seed into a temporary sandbox
//! and fails when any column is empty in every row of both seeded databases,
//! still at its default in every row, or never holds one of the values a
//! `CHECK ... IN` allows, and when an import sample leaves a spreadsheet
//! column blank. Both databases, and the newest seeded backup, count
//! together: the single-row tables (`collection_settings`, `app_state`,
//! `pending_changes`) can hold only one value per database, and the backup
//! stamp (`app_state.backup_made_at`, `backup_of_name`) is only ever set in
//! a backup.
//!
//! When it fails, seed a record that uses the new field in
//! `examples/human_seed.rs` (and add it to the import samples there). Only
//! list something in `NEVER_SEEDED` when it truly cannot be seeded, and say why.

use std::collections::BTreeSet;

use crate::support;

use hoplodex_lib::db;
use hoplodex_lib::services::machine_settings::{MachineIdentity, MachineSettings};
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::spreadsheet::{
    ACCESSORY_COLUMNS, FIREARM_COLUMNS, IMPORT_ONLY_COLUMNS, POLICY_COLUMNS,
    STORAGE_LOCATION_COLUMNS,
};
use rusqlite::Connection;
use tempfile::TempDir;

#[allow(dead_code)]
#[path = "../examples/human_seed.rs"]
mod human_seed;

/// `(table, column)` pairs the seed cannot populate, each with the reason.
const NEVER_SEEDED: &[(&str, &str)] = &[
    // A single-row table: its id is always its default, 1.
    ("collection_settings", "id"),
    // Set only inside a changes file (041), never in a collection.
    ("link_change", "ref"),
    ("link_fingerprint", "sha256"),
];

/// `(table, column)` pairs whose allowed values need not all appear:
/// - a retained disposition (001 FR-033) uses the values
///   `firearms.disposition_type` is checked against;
/// - `pending_changes` holds at most one row per database (003 FR-039), and the
///   forms each kind and mode come from are seeded as ordinary records;
/// - `collection_settings` holds one row per database, so each review period
///   can show at most two of its six values (023 FR-013): a year in Main
///   collection and another in Shared collection.
const PARTIAL_VALUES_OK: &[(&str, &str)] = &[
    ("disposition_history", "disposition_type"),
    ("pending_changes", "kind"),
    ("pending_changes", "mode"),
    ("collection_settings", "value_review_months"),
    ("collection_settings", "verification_review_months"),
];

/// Spreadsheet columns no import sample needs: `photo_filenames` and
/// `document_filenames` are written on export and ignored on import
/// (001 FR-019, 025 FR-006).
const NOT_IMPORTED: &[&str] = &["photo_filenames", "document_filenames"];

/// Tables that hold no user data: migration bookkeeping, the seeded lookup
/// lists (firearm types, 004's action types and their mapping, 004 research.md
/// §10, 005's registration classifications, 005 research.md §14, and 006's
/// accessory kinds, 006 research.md §15), and the full-text indexes' shadow tables.
fn is_user_table(name: &str) -> bool {
    !(name.starts_with("sqlite_")
        || name.starts_with("firearms_fts")
        || name.starts_with("accessories_fts")
        // 007 data-model.md: the third index, over
        // document names, and its shadow tables.
        || name.starts_with("document_names_fts")
        // 024 data-model.md: the policy search index.
        || name.starts_with("insurance_policies_fts")
        || name == "accessory_kinds"
        || name == "schema_migrations"
        || name == "firearm_types"
        || name == "registration_classes"
        || name == "action_types"
        || name == "firearm_type_actions")
}

struct Column {
    name: String,
    /// The column's `DEFAULT`, as SQL text.
    default: Option<String>,
}

fn user_tables(conn: &Connection) -> Vec<(String, String)> {
    let mut stmt = conn
        .prepare("SELECT name, sql FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .filter(|(name, _)| is_user_table(name))
        .collect()
}

fn columns(conn: &Connection, table: &str) -> Vec<Column> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).unwrap();
    stmt.query_map([], |row| Ok(Column { name: row.get(1)?, default: row.get(4)? }))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The values, as SQL literals, that a `CHECK (<column> IN ('a', 'b', ...))`
/// or `CHECK (<column> IN (0, 1))` allows, if the table's SQL has one for
/// this column.
fn allowed_values(table_sql: &str, column: &str) -> Vec<String> {
    let needle = format!("{column} IN (");
    let Some(start) = table_sql.find(&needle) else {
        return Vec::new();
    };
    let list = &table_sql[start + needle.len()..];
    let list = &list[..list.find(')').unwrap_or(list.len())];
    list.split(',')
        .map(str::trim)
        .filter(|item| {
            (item.starts_with('\'') && item.ends_with('\'')) || item.parse::<i64>().is_ok()
        })
        .map(str::to_owned)
        .collect()
}

/// The sum of a count over every seeded database.
fn count(conns: &[Connection], sql: &str) -> i64 {
    conns.iter().map(|conn| conn.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap()).sum()
}

#[test]
fn the_seed_uses_every_column_of_every_table() {
    let dir = TempDir::new().unwrap();
    let paths = human_seed::seed_sandbox(dir.path(), 0, None, false);
    let open = |path| {
        // "Shared collection" is marked open on another computer.
        let machine = MachineIdentity { id: "1".repeat(32), display_name: "Test machine".into() };
        db::open_database(
            path,
            &Passphrase::from_input(human_seed::PASSPHRASE.into()),
            &machine,
            true,
        )
        .unwrap()
        .expect_ready()
    };
    let mut seeded_backups: Vec<_> = std::fs::read_dir(&paths.main_backups)
        .expect("the seed makes backups of the main database")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "hoplodex"))
        .collect();
    seeded_backups.sort();
    assert_eq!(
        seeded_backups.len(),
        3,
        "yesterday's and today's backups, and one made a minute later before an upgrade (009 FR-013)"
    );
    assert!(
        seeded_backups
            .last()
            .unwrap()
            .to_string_lossy()
            .ends_with(&format!(" before {}.hoplodex", hoplodex_lib::APP_VERSION)),
        "the newest seeded backup is the one made before an upgrade"
    );
    // A linked copy opens only on its own installation, the sandbox's (041).
    let installation = MachineSettings::load(&paths.config).unwrap().identity();
    let linked = db::open_database(
        &paths.linked,
        &Passphrase::from_input(human_seed::PASSPHRASE.into()),
        &installation,
        false,
    )
    .unwrap()
    .expect_ready();
    let conns =
        [open(&paths.main), open(&paths.shared), open(seeded_backups.last().unwrap()), linked];

    let mut unseeded = Vec::new();
    for (table, sql) in user_tables(&conns[0]) {
        for column in columns(&conns[0], &table) {
            let name = &column.name;
            if NEVER_SEEDED.contains(&(table.as_str(), name.as_str())) {
                continue;
            }
            // A column that has a default is only exercised by a row that
            // differs from it.
            let used = match &column.default {
                Some(default) => format!(
                    "SELECT COUNT(*) FROM {table} WHERE {name} IS NOT NULL AND {name} IS NOT ({default})"
                ),
                None => format!("SELECT COUNT(*) FROM {table} WHERE {name} IS NOT NULL"),
            };
            if count(&conns, &used) == 0 {
                unseeded.push(format!("{table}.{name} is empty in every seeded row"));
                continue;
            }
            if PARTIAL_VALUES_OK.contains(&(table.as_str(), name.as_str())) {
                continue;
            }
            for value in allowed_values(&sql, name) {
                let has = format!("SELECT COUNT(*) FROM {table} WHERE {name} = {value}");
                if count(&conns, &has) == 0 {
                    unseeded.push(format!("{table}.{name} is never {value}"));
                }
            }
        }
    }

    assert!(
        unseeded.is_empty(),
        "examples/human_seed.rs leaves data model fields unexercised, so a person testing by \
         hand would never see them. Seed a record that uses each one:\n  {}",
        unseeded.join("\n  ")
    );
}

#[test]
fn the_import_samples_use_every_spreadsheet_column() {
    let dir = TempDir::new().unwrap();
    human_seed::write_import_samples(dir.path());

    // Import reads columns by header (004 FR-023), so one sample may be shaped
    // like a sheet exported before `cartridge` and `action_type` existed, one
    // like a sheet exported before the four registration columns (005 US4-8),
    // and one like a sheet exported before `record_id` and `mounted_on`
    // (006 US5-7). A sheet is the firearm, accessory or policy table by its
    // header (006 FR-022, 016 FR-007). The firearm and accessory tables may
    // end with the import-only `label` column (038 FR-001). No other header
    // is allowed.
    let with_import_only = |columns: &[&'static str]| -> Vec<&'static str> {
        columns.iter().copied().chain(IMPORT_ONLY_COLUMNS.iter().copied()).collect()
    };
    const REGISTRATION: [&str; 4] =
        ["registered_as", "registration_form", "registration_approved", "registered_to"];
    let firearm_headers: Vec<Vec<&str>> = vec![
        FIREARM_COLUMNS.to_vec(),
        with_import_only(FIREARM_COLUMNS),
        FIREARM_COLUMNS
            .iter()
            .copied()
            .filter(|c| !matches!(*c, "cartridge" | "action_type"))
            .collect(),
        FIREARM_COLUMNS.iter().copied().filter(|c| !REGISTRATION.contains(c)).collect(),
        FIREARM_COLUMNS
            .iter()
            .copied()
            .filter(|c| !matches!(*c, "record_id" | "mounted_on"))
            .collect(),
    ];
    let mut firearm_used: BTreeSet<String> = BTreeSet::new();
    let mut accessory_used: BTreeSet<String> = BTreeSet::new();
    let mut policy_used: BTreeSet<String> = BTreeSet::new();
    let mut location_used: BTreeSet<String> = BTreeSet::new();
    let mut files = 0;
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "csv") {
            continue;
        }
        files += 1;
        let mut reader = csv::Reader::from_path(&path).unwrap();
        let headers: Vec<String> = reader.headers().unwrap().iter().map(str::to_owned).collect();
        let is_accessory_table =
            headers == ACCESSORY_COLUMNS || headers == with_import_only(ACCESSORY_COLUMNS);
        let is_policy_table = headers == POLICY_COLUMNS;
        let is_location_table = headers == STORAGE_LOCATION_COLUMNS;
        assert!(
            is_accessory_table
                || is_policy_table
                || is_location_table
                || firearm_headers.iter().any(|known| &headers == known),
            "{} does not have any table's columns",
            path.display()
        );
        let used = if is_accessory_table {
            &mut accessory_used
        } else if is_policy_table {
            &mut policy_used
        } else if is_location_table {
            &mut location_used
        } else {
            &mut firearm_used
        };
        for record in reader.records() {
            for (header, cell) in headers.iter().zip(record.unwrap().iter()) {
                if !cell.trim().is_empty() {
                    used.insert(header.clone());
                }
            }
        }
    }
    assert!(files > 0, "no import samples were written");

    for (table, columns, used) in [
        ("firearm", with_import_only(FIREARM_COLUMNS), &firearm_used),
        ("accessory", with_import_only(ACCESSORY_COLUMNS), &accessory_used),
        ("policy", POLICY_COLUMNS.to_vec(), &policy_used),
        ("storage locations", STORAGE_LOCATION_COLUMNS.to_vec(), &location_used),
    ] {
        let blank: Vec<_> = columns
            .iter()
            .filter(|name| !used.contains(**name) && !NOT_IMPORTED.contains(name))
            .copied()
            .collect();
        assert!(
            blank.is_empty(),
            "no import sample in examples/human_seed.rs fills these {table} table columns: {blank:?}"
        );
    }
}

/// The cartridge import sample does what its comments in the seed say, so a
/// person trying File > Import sees each section of the report.
#[test]
fn the_cartridges_import_sample_shows_each_part_of_the_report() {
    use hoplodex_lib::commands::firearms::ops as firearm_ops;
    use hoplodex_lib::commands::import_export::{ImportSessionStore, ops as import_export_ops};
    use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;

    let dir = TempDir::new().unwrap();
    human_seed::write_import_samples(dir.path());
    let db = support::TestDb::new();
    firearm_ops::create_firearm(
        &db.conn,
        &support::firearm("Smith & Wesson", "Model 10", "S-1"),
        false,
        None,
    )
    .unwrap();

    let import = |name: &str| {
        import_export_ops::import_collection(
            &db.conn,
            support::read_import(dir.path().join(name), SpreadsheetFormat::Csv),
            &ImportSessionStore::new(),
            &mut |_, _| {},
        )
        .unwrap()
    };

    let result = import("import-cartridges.csv");
    assert_eq!(result.imported_count, 3, "{:?}", result.row_errors);
    assert_eq!(result.row_errors.iter().map(|e| e.row).collect::<Vec<_>>(), [5, 6, 7]);
    assert_eq!(result.derived_calibers.len(), 2);
    assert_eq!(result.snapped_values.len(), 2, "{:?}", result.snapped_values);

    let legacy = import("import-before-cartridges.csv");
    assert_eq!(legacy.imported_count, 1, "{:?}", legacy.row_errors);

    // 005 US4: the registration samples.
    let registrations = import("import-registrations.csv");
    assert_eq!(registrations.imported_count, 3, "{:?}", registrations.row_errors);
    assert!(!registrations.snapped_values.is_empty(), "{:?}", registrations.snapped_values);

    let errors = import("import-registration-errors.csv");
    assert_eq!(errors.imported_count, 0, "{:?}", errors.row_errors);
    assert_eq!(errors.row_errors.iter().map(|e| e.row).collect::<Vec<_>>(), [2, 3, 4, 5, 6]);
    // A Suppressor's caliber isn't worked out from its rated cartridge.
    assert_eq!(
        errors.row_errors[4].message,
        "caliber: Caliber is required; a Suppressor's isn't worked out from its cartridge."
    );
    assert!(errors.derived_calibers.is_empty());

    let before = import("import-before-registrations.csv");
    assert_eq!(before.imported_count, 1, "{:?}", before.row_errors);
}

/// The accessory import samples do what their comments in the seed say
/// (006 US5), so a person trying File > Import sees
/// the pair of tables, the workbook, each mount warning and the row errors.
#[test]
fn the_accessory_import_samples_show_each_part_of_the_report() {
    use hoplodex_lib::commands::import_export::ops as import_export_ops;
    use hoplodex_lib::commands::import_export::{ImportFile, ImportSessionStore};
    use hoplodex_lib::commands::insurance::ops as insurance;
    use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;

    let dir = TempDir::new().unwrap();
    human_seed::write_import_samples(dir.path());
    let fresh = || {
        let db = support::TestDb::new();
        insurance::create_policy(
            &db.conn,
            &support::policy("Vault Schedule", "2020-01-01", "2099-01-01", None),
        )
        .unwrap();
        db
    };
    let file = |name: &str| {
        let path = dir.path().join(name);
        let format =
            if name.ends_with(".xlsx") { SpreadsheetFormat::Xlsx } else { SpreadsheetFormat::Csv };
        ImportFile { file_path: path, format }
    };
    let import = |db: &support::TestDb, names: &[&str]| {
        let files: Vec<ImportFile> = names.iter().map(|name| file(name)).collect();
        import_export_ops::import_collection(
            &db.conn,
            support::read_files(&files),
            &ImportSessionStore::new(),
            &mut |_, _| {},
        )
        .unwrap()
    };
    let count = |db: &support::TestDb, sql: &str| -> i64 {
        db.conn.query_row(sql, [], |row| row.get(0)).unwrap()
    };

    // The two files together, and the same two tables as one workbook.
    for names in [
        vec!["import-mounts-firearms.csv", "import-accessories.csv"],
        vec!["import-collection.xlsx"],
    ] {
        let db = fresh();
        let result = import(&db, &names);
        assert!(result.row_errors.is_empty(), "{names:?}: {:?}", result.row_errors);
        // 029 FR-012: the optic's own location differs from its host's.
        let warnings: Vec<&str> = result.warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(
            warnings,
            ["storage_location: this record is mounted, so it is where its host is."],
            "{names:?}"
        );
        assert_eq!((result.imported_count, result.imported_accessory_count), (9, 7), "{names:?}");
        // The optic on the rifle, the rail on the optic, the suppressor on the upper.
        assert_eq!(count(&db, "SELECT COUNT(*) FROM mounts"), 3, "{names:?}");
        assert_eq!(result.derived_calibers.len(), 1, "{names:?}");
    }

    let db = fresh();
    let warnings = import(&db, &["import-accessory-mount-warnings.csv"]);
    assert_eq!(warnings.imported_count, 7, "{:?}", warnings.row_errors);
    assert_eq!(
        warnings.warnings.iter().map(|w| w.row).collect::<Vec<_>>(),
        [2, 4, 5, 7, 8],
        "{:?}",
        warnings.warnings
    );
    assert_eq!(count(&db, "SELECT COUNT(*) FROM mounts"), 1, "only the loop's first row mounts");

    let db = fresh();
    let errors = import(&db, &["import-accessory-errors.csv"]);
    assert_eq!(errors.imported_count, 2, "{:?}", errors.row_errors);
    assert_eq!(
        errors.row_errors.iter().map(|e| e.row).collect::<Vec<_>>(),
        [2, 3, 4, 5, 6, 7, 8, 10, 11]
    );

    let db = fresh();
    let before = import(&db, &["import-before-accessories.csv"]);
    assert_eq!(before.imported_count, 1, "{:?}", before.row_errors);
}

/// The policy import samples do what their comments in the seed say
/// (016 US1, US2, US4): two new policies, a decision on "Collector Schedule"
/// with two choices, a failed policy row, and the firearm rows naming each.
#[test]
fn the_policy_import_samples_show_each_part_of_the_report() {
    use hoplodex_lib::commands::import_export::ops as import_export_ops;
    use hoplodex_lib::commands::import_export::{ImportFile, ImportSessionStore};
    use hoplodex_lib::commands::insurance::ops as insurance;
    use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;

    let dir = TempDir::new().unwrap();
    human_seed::write_import_samples(dir.path());
    let db = support::TestDb::new();
    insurance::create_policy(
        &db.conn,
        &support::policy("Collector Schedule", "2020-01-01", "2099-01-01", None),
    )
    .unwrap();
    let files: Vec<ImportFile> = ["import-policies.csv", "import-policies-firearms.csv"]
        .iter()
        .map(|name| ImportFile { file_path: dir.path().join(name), format: SpreadsheetFormat::Csv })
        .collect();

    let result = import_export_ops::import_collection(
        &db.conn,
        support::read_files(&files),
        &ImportSessionStore::new(),
        &mut |_, _| {},
    )
    .unwrap();

    let errors: Vec<(String, usize)> = result
        .row_errors
        .iter()
        .map(|e| (serde_json::to_value(e.table).unwrap().as_str().unwrap().to_owned(), e.row))
        .collect();
    assert_eq!(
        errors,
        [("policies".to_owned(), 5), ("firearms".to_owned(), 3)],
        "{:?}",
        result.row_errors
    );
    assert!(result.row_errors[1].message.contains("(Policies, row 5)"), "{:?}", result.row_errors);
    assert_eq!((result.imported_count, result.imported_policy_count), (3, 2));
    assert_eq!(result.conflicts.len(), 1);
    assert_eq!(result.conflicts[0].row, 4);
    assert!(!result.conflicts[0].duplicate_allowed);
    let scheduled: Option<String> = db
        .conn
        .query_row(
            "SELECT p.name FROM firearms f JOIN insurance_policies p ON p.id = f.insurance_policy_id
             WHERE f.make = 'Henry'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(scheduled.as_deref(), Some("Gun Show Rider"));
}

/// Issue #56: `import-dispose-receiver.csv`, imported into the seeded main
/// database, matches the "Stripped lower" and lists the four records below
/// it, so choosing "Replace existing" asks about each.
#[test]
fn the_dispose_receiver_sample_lists_everything_mounted_on_the_receiver() {
    use hoplodex_lib::commands::import_export::{ImportFile, ImportSessionStore, ops};
    use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;

    let dir = TempDir::new().unwrap();
    let paths = human_seed::seed_sandbox_unlinked(dir.path(), 0, None, false);
    let samples = human_seed::write_import_samples(&dir.path().join("import-samples"));
    let machine = MachineIdentity { id: "1".repeat(32), display_name: "Test machine".into() };
    let conn = db::open_database(
        &paths.main,
        &Passphrase::from_input(human_seed::PASSPHRASE.into()),
        &machine,
        true,
    )
    .unwrap()
    .expect_ready();

    let result = ops::import_collection(
        &conn,
        support::read_files(&[ImportFile {
            file_path: samples.join("import-dispose-receiver.csv"),
            format: SpreadsheetFormat::Csv,
        }]),
        &ImportSessionStore::new(),
        &mut |_, _| {},
    )
    .unwrap();

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.conflicts.len(), 1);
    let below: Vec<(&str, u32)> = result.conflicts[0]
        .mounted
        .iter()
        .map(|entry| (entry.label.model.as_str(), entry.depth))
        .collect();
    assert_eq!(
        below,
        [("RECCE-16 upper", 1), ("SLx 1-6x24", 2), ("HS403B micro red dot", 3), ("M300A Scout", 2)]
    );
}

/// 008 FR-015, FR-016: the shared collection's seeded pending changes were
/// kept by this build (a form version it knows) unless `--pending-from`
/// names another version, whose form version it doesn't know.
#[test]
fn the_seeded_pending_changes_name_the_version_that_kept_them() {
    let machine = MachineIdentity { id: "1".repeat(32), display_name: "Test machine".into() };
    for (pending_from, saved_by, resumable_form) in
        [(None, hoplodex_lib::APP_VERSION, true), (Some("1.2.0"), "1.2.0", false)]
    {
        let dir = TempDir::new().unwrap();
        let paths = human_seed::seed_sandbox_unlinked(dir.path(), 0, pending_from, false);
        let conn = db::open_database(
            &paths.shared,
            &Passphrase::from_input(human_seed::PASSPHRASE.into()),
            &machine,
            true,
        )
        .unwrap()
        .expect_ready();

        let (label, form_version, saved): (String, i64, Option<String>) = conn
            .query_row(
                "SELECT label, form_version, (SELECT last_saved_version FROM app_state)
                 FROM pending_changes",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();

        assert_eq!(label, "Beretta 92FS — edit");
        assert_eq!(saved.as_deref(), Some(saved_by), "{pending_from:?}");
        assert_eq!(
            // FirearmForm's FORM_VERSION, 7 since 029 (029 FR-004).
            form_version == 7,
            resumable_form,
            "{pending_from:?}: the form version is the current one only without the option"
        );
    }
}

/// The 018 import samples do what their comment in the seed says, so a person
/// trying File > Import sees date cells read, a skipped sheet, the ambiguous
/// and two-digit-year messages, and the stop for a workbook with no table.
#[test]
fn the_date_and_sheet_import_samples_show_each_part_of_the_report() {
    use hoplodex_lib::commands::import_export::ops as import_export_ops;
    use hoplodex_lib::commands::import_export::{ImportFile, ImportSessionStore};
    use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;

    let dir = TempDir::new().unwrap();
    let samples = human_seed::write_import_samples(dir.path());
    let import = |name: &str| {
        let format =
            if name.ends_with(".xlsx") { SpreadsheetFormat::Xlsx } else { SpreadsheetFormat::Csv };
        let db = support::TestDb::new();
        let files = [ImportFile { file_path: samples.join(name), format }];
        let result = support::try_read_files(&files).and_then(|tables| {
            import_export_ops::import_collection(
                &db.conn,
                tables,
                &ImportSessionStore::new(),
                &mut |_, _| {},
            )
        });
        (db, result)
    };

    let (db, result) = import("import-dates-and-sheets.xlsx");
    let result = result.unwrap();
    assert_eq!(result.imported_count, 4, "{:?}", result.row_errors);
    assert_eq!(result.row_errors.len(), 1);
    assert!(result.row_errors[0].message.contains("could be 3 April 2024 or March 4, 2024"));
    let skipped: Vec<_> = result.skipped_sheets.iter().map(|s| s.sheet.as_str()).collect();
    assert_eq!(skipped, ["Notes"]);
    let acquired: String = db
        .conn
        .query_row("SELECT acquisition_date FROM firearms WHERE model = 'Cell'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(acquired, "2024-03-01");

    let (_, result) = import("import-written-dates.csv");
    let result = result.unwrap();
    assert_eq!(result.imported_count, 4, "{:?}", result.row_errors);
    assert_eq!(result.row_errors.len(), 2);

    let (_, result) = import("import-no-table.xlsx");
    assert!(
        result.unwrap_err().message.contains(
            "no sheet is a HoploDex firearm, accessory, policy or storage location table"
        )
    );
}

/// 008 FR-006: `import-refused-too-many-sheets.xlsx` is over the import's
/// sheet limit, so a person trying File > Import sees the refusal, and the
/// reader names the file and the limit.
#[test]
fn the_over_limit_sample_is_refused_for_its_sheets() {
    use hoplodex_lib::commands::import_export::ImportFile;
    use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;

    let dir = TempDir::new().unwrap();
    let samples = human_seed::write_import_samples(dir.path());

    let error = support::try_read_files(&[ImportFile {
        file_path: samples.join("import-refused-too-many-sheets.xlsx"),
        format: SpreadsheetFormat::Xlsx,
    }])
    .unwrap_err();

    assert_eq!(error.code, "IMPORT_LIMIT_EXCEEDED");
    assert!(
        error.message.contains("import-refused-too-many-sheets.xlsx")
            && error.message.contains("more than 16 sheets"),
        "{}",
        error.message
    );
}

/// 011 FR-017: with `--fixed-times` the seed's backups, last open and
/// documents carry times the store shots show the same on any day: today at
/// 10:30 local for the first two, and a fixed date for the documents.
#[test]
fn fixed_times_stamp_the_backups_the_last_open_and_the_documents() {
    let dir = TempDir::new().unwrap();
    let paths = human_seed::seed_sandbox_unlinked(dir.path(), 0, None, true);
    let machine = MachineIdentity { id: "1".repeat(32), display_name: "Test machine".into() };
    let conn = db::open_database(
        &paths.main,
        &Passphrase::from_input(human_seed::PASSPHRASE.into()),
        &machine,
        true,
    )
    .unwrap()
    .expect_ready();

    let dates: Vec<String> = conn
        .prepare("SELECT DISTINCT created_at FROM document_attachments")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(dates, ["2025-09-15 14:20:00"]);

    let machine_json: serde_json::Value = serde_json::from_slice(
        &std::fs::read(paths.config.join("machine.json")).expect("machine.json"),
    )
    .unwrap();
    let opened = machine_json["recentDatabases"][0]["lastOpenedAt"]
        .as_str()
        .unwrap()
        .parse::<jiff::Timestamp>()
        .unwrap()
        .to_zoned_datetime(jiff::tz::TimeZone::system());
    assert_eq!(opened.date(), jiff::ZonedDateTime::now().date());
    assert_eq!((opened.hour(), opened.minute(), opened.second()), (10, 30, 0));

    // The database's own record of its last backup is the same moment.
    let last_backup: String =
        conn.query_row("SELECT last_backup_at FROM app_state", [], |row| row.get(0)).unwrap();
    assert_eq!(last_backup, machine_json["recentDatabases"][0]["lastOpenedAt"].as_str().unwrap());
}

/// The showcase collection (`human_seed --showcase`, docs/development/
/// screenshots.md "The showcase"): a photo on every firearm and accessory,
/// handguns, rifles, a shotgun and a suppressor, and policies whose status
/// is the same on every day until December 2028, so the shots never show a
/// day-dependent "Expires in" (checked on fixed days, not today).
#[test]
fn the_showcase_collection_has_photos_variety_and_steady_policies() {
    use hoplodex_lib::services::insurance_status::load_context_as_of;
    use jiff::ToSpan;

    let dir = TempDir::new().unwrap();
    let paths = human_seed::seed_sandbox_with(
        dir.path(),
        None,
        true,
        false,
        human_seed::showcase_collection::seed_showcase,
    );
    let machine = MachineIdentity { id: "1".repeat(32), display_name: "Test machine".into() };
    let conn = db::open_database(
        &paths.main,
        &Passphrase::from_input(human_seed::PASSPHRASE.into()),
        &machine,
        true,
    )
    .unwrap()
    .expect_ready();

    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
    assert_eq!(
        count(
            "SELECT COUNT(*) FROM firearms f WHERE f.status = 'active'
             AND NOT EXISTS (SELECT 1 FROM photos p WHERE p.firearm_id = f.id)"
        ),
        0,
        "an active firearm without a photo"
    );
    assert_eq!(
        count(
            "SELECT COUNT(*) FROM accessories a WHERE a.status = 'active'
             AND NOT EXISTS (SELECT 1 FROM photos p WHERE p.accessory_id = a.id)"
        ),
        0,
        "an active accessory without a photo"
    );
    assert!(count("SELECT COUNT(*) FROM accessories") > 0);
    let types: BTreeSet<String> = conn
        .prepare("SELECT DISTINCT t.name FROM firearms f JOIN firearm_types t ON t.id = f.firearm_type_id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for wanted in ["Handgun", "Rifle", "Shotgun", "Suppressor"] {
        assert!(types.contains(wanted), "no {wanted} in {types:?}");
    }

    // The site's footer says its photos are public domain and CC0: every stored
    // photo is a file in seed-photos/ that its README's table licenses so.
    let photos_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/seed-photos");
    let readme = std::fs::read_to_string(photos_dir.join("README.md")).unwrap();
    let license = |file: &str| {
        readme.lines().find_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            (cells.len() == 5 && cells[1] == format!("`{file}`")).then(|| cells[3].to_string())
        })
    };
    let files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&photos_dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect();
    let stored: Vec<Vec<u8>> = conn
        .prepare("SELECT original_bytes FROM photos")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(!stored.is_empty());
    for bytes in &stored {
        let (file, _) = files
            .iter()
            .find(|(_, file_bytes)| file_bytes == bytes)
            .expect("a photo that is no file in seed-photos/");
        let license =
            license(file).unwrap_or_else(|| panic!("{file} is not in the seed photos' README"));
        assert!(
            license.starts_with("Public domain") || license.starts_with("CC0"),
            "{file} is {license}"
        );
    }

    let first = jiff::civil::date(2026, 11, 25);
    let last = jiff::civil::date(2028, 11, 30);
    for day in first.series(1.day()).take_while(|day| *day <= last) {
        let context = load_context_as_of(&conn, day).unwrap();
        for status in context.policies.values() {
            assert!(
                status.is_expired || (status.is_in_force && !status.is_expiring_soon),
                "{} on {day}: {status:?}",
                status.name
            );
        }
    }
}

// 042 quickstart M1 to M3, M6: the seeded "Linked collection" is on the recent
// list with its exchange folder, a report of a new copy waits to be answered,
// one change conflicts with its own, and a copy put back as it was is a problem.
#[test]
fn a_seed_asked_to_skip_the_linked_collection_makes_none() {
    let dir = TempDir::new().unwrap();
    let paths = human_seed::seed_sandbox_unlinked(dir.path(), 0, None, false);
    assert!(!paths.linked.parent().unwrap().exists(), "the linked collection was made");
    let machine = MachineSettings::load(&paths.config).unwrap();
    assert!(machine.recent_entry(&paths.linked).is_none());
    assert!(paths.main.exists() && paths.shared.exists());
}

#[test]
fn the_linked_collection_has_a_report_a_conflict_and_a_problem_waiting() {
    use hoplodex_lib::services::link::{self, Problem, Status};

    let dir = TempDir::new().unwrap();
    let paths = human_seed::seed_sandbox(dir.path(), 0, None, false);
    let machine = MachineSettings::load(&paths.config).unwrap();
    let entry = machine.recent_entry(&paths.linked).expect("it is on the recent list");
    let folder = entry.exchange_folder.expect("its exchange folder is chosen");
    let conn = db::open_database(
        &paths.linked,
        &Passphrase::from_input(human_seed::PASSPHRASE.into()),
        &machine.identity(),
        false,
    )
    .unwrap()
    .expect_ready();

    let found = link::compare(&conn, &folder).unwrap();
    assert!(
        link::notices(&conn).unwrap().iter().any(|n| n.needs_answer),
        "a report of a new copy waits"
    );
    assert!(found.problems.iter().any(|p| matches!(p, Problem::Numbering { .. })), "{found:?}");
    for notice in link::notices(&conn).unwrap().iter().filter(|n| n.needs_answer) {
        link::answer(&conn, &folder, &notice.id, link::Answer::Accept).unwrap();
    }
    let found = link::compare(&conn, &folder).unwrap();
    assert_eq!(
        found.changes.iter().filter(|c| c.status == Status::Conflict).count(),
        1,
        "{found:?}"
    );
}
