//! The blank import spreadsheet (015 FR-002 to FR-006): the firearm,
//! accessory and policy tables' header rows (016 contracts/spreadsheet-format.md
//! "Blank spreadsheet"), with the columns import reads and no data row, for the
//! user to fill in and import. In a workbook each header carries
//! a note saying what the column takes, and every column is formatted as text
//! so a spreadsheet tool keeps what is typed as typed (015 research.md §4).
//! A note is not a cell, and the import reads only cells, so no note is ever
//! imported. Written with export's writers (`services::spreadsheet`).

use std::io::{Seek, Write};

use rusqlite::Connection;
use rust_xlsxwriter::{Format, Note, Workbook};

use crate::commands::CommandError;
use crate::models::firearm::{AcquisitionType, Condition, Origin};
use crate::services::spreadsheet::{
    ACCESSORY_COLUMNS, EXPORT_ONLY_COLUMNS, FIREARM_COLUMNS, IMPORT_ONLY_COLUMNS, POLICY_COLUMNS,
    STORAGE_LOCATION_COLUMNS, TableKind, export_error, write_csv_table,
};

/// The fixed lists the notes name, read from the open database so a note
/// can't name a value its import refuses (015 data-model.md).
#[derive(Debug, Clone, Default)]
pub struct TemplateLists {
    pub firearm_types: Vec<String>,
    pub action_types: Vec<String>,
    /// The kinds still offered.
    pub accessory_kinds: Vec<String>,
    /// The classifications still offered.
    pub registration_classes: Vec<String>,
}

impl TemplateLists {
    pub fn read(conn: &Connection) -> Result<Self, CommandError> {
        let names = |sql: &str| -> Result<Vec<String>, CommandError> {
            let mut stmt = conn.prepare(sql).map_err(CommandError::from_db)?;
            let rows = stmt.query_map([], |row| row.get(0)).map_err(CommandError::from_db)?;
            rows.collect::<Result<_, _>>().map_err(CommandError::from_db)
        };
        Ok(Self {
            firearm_types: names("SELECT name FROM firearm_types ORDER BY sort_order")?,
            action_types: names("SELECT name FROM action_types ORDER BY sort_order")?,
            accessory_kinds: names(
                "SELECT name FROM accessory_kinds WHERE offered ORDER BY sort_order",
            )?,
            registration_classes: names(
                "SELECT name FROM registration_classes WHERE offered ORDER BY sort_order",
            )?,
        })
    }
}

/// A table's columns in the template: its column list without the
/// export-only ones, in order (015 FR-003), and then, for the firearm and
/// accessory tables, the import-only ones (038 FR-015).
pub fn columns(table: TableKind) -> Vec<&'static str> {
    let (all, import_only) = match table {
        TableKind::Firearms => (FIREARM_COLUMNS, IMPORT_ONLY_COLUMNS),
        TableKind::Accessories => (ACCESSORY_COLUMNS, IMPORT_ONLY_COLUMNS),
        TableKind::Policies => (POLICY_COLUMNS, &[][..]),
        TableKind::StorageLocations => (STORAGE_LOCATION_COLUMNS, &[][..]),
    };
    all.iter()
        .copied()
        .filter(|column| !EXPORT_ONLY_COLUMNS.contains(column))
        .chain(import_only.iter().copied())
        .collect()
}

/// The tables in the order they are written, with the workbook's sheet names
/// (006 contracts/spreadsheet-format.md "Two tables", 016 FR-001).
const TABLES: [(TableKind, &str); 4] = [
    (TableKind::Firearms, "Firearms"),
    (TableKind::Accessories, "Accessories"),
    (TableKind::Policies, "Policies"),
    (TableKind::StorageLocations, "Storage locations"),
];

const DOLLARS: &str =
    "Whole dollars, for example 450. A $ sign and commas are fine; cents are not.";

const DATE: &str = "as YYYY-MM-DD, for example 2024-03-01. Not a future date.";

const ORIGIN_MARKS: &str =
    "Optional. The original maker's marks, only when origin is Imported or Re-imported.";

fn one_of(values: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let values: Vec<String> = values.into_iter().map(|v| v.as_ref().to_owned()).collect();
    format!("One of: {}.", values.join(", "))
}

/// What a header's note says about its column (015 FR-005,
/// contracts/spreadsheet-format.md "The notes"), or `None` for a column the
/// template doesn't have.
pub fn note(table: TableKind, column: &str, lists: &TemplateLists) -> Option<String> {
    use TableKind::{Accessories, Firearms, Policies, StorageLocations};
    let text = match (table, column) {
        (Firearms, "record_id") => "Optional. Leave blank for a new firearm; HoploDex gives it an ID. \
             The ID of a firearm you already have matches that firearm. To mount an accessory on a \
             firearm in this file, give the firearm a label and put the same word in the \
             accessory's mounted_on."
            .to_owned(),
        (Accessories, "record_id") => "Optional. Leave blank for a new accessory; HoploDex gives it an \
             ID. The ID of an accessory you already have matches that accessory."
            .to_owned(),
        // 016 contracts/spreadsheet-format.md "Blank spreadsheet".
        (Policies, "record_id") => "Optional. Leave blank for a new policy; HoploDex gives it an \
             ID. The ID of a policy you already have matches that policy."
            .to_owned(),
        (Policies, "name") => "Required. A name of your own for the policy, different from every \
             other policy's. Firearms and accessories name it in insurance_policy_name."
            .to_owned(),
        (Policies, "policy_number") => "Required. As on the policy.".to_owned(),
        (Policies, "insurance_company") => "Required. The insurer.".to_owned(),
        (Policies, "unscheduled_coverage_limit") => format!(
            "Optional. The unscheduled coverage limit. Leave blank for a policy that covers only \
             what is scheduled under it. {DOLLARS}"
        ),
        // 026 contracts/spreadsheet-format.md "Header notes".
        (Policies, "limit_per_firearm_or_accessory") => format!(
            "Required with unscheduled coverage; otherwise blank. The most the policy pays for \
             each unscheduled firearm or accessory. {DOLLARS}"
        ),
        (Policies, "mounted_accessories_share_limit") => "Required with unscheduled coverage; \
             otherwise blank. TRUE when a firearm and its mounted accessories share one limit; \
             FALSE when each has its own."
            .to_owned(),
        (Policies, "covers_unattached_accessories") => "Required with unscheduled coverage; \
             otherwise blank. TRUE when the policy covers accessories not mounted on a firearm; \
             otherwise FALSE."
            .to_owned(),
        // 029 contracts/spreadsheet-format.md "Blank spreadsheet".
        (Policies, "covers_every_storage_location") => "Required with unscheduled coverage; \
             otherwise blank. TRUE when the coverage applies at every storage location, records \
             with none included; FALSE when only at the locations in covered_storage_locations."
            .to_owned(),
        (Policies, "covered_storage_locations") => "Required when covers_every_storage_location is \
             FALSE; otherwise blank. The names of the storage locations, one to a line. A name \
             nothing has yet is added."
            .to_owned(),
        (StorageLocations, "storage_location_name") => "Required. A name for the place, different \
             from every other storage location's. Firearms, accessories and policies name it in \
             storage_location and covered_storage_locations."
            .to_owned(),
        (StorageLocations, "storage_location_notes") => "Optional. For example an address or how \
             it is secured. Notes of a location you already have are kept as they are."
            .to_owned(),
        (Policies, "effective_start_date") => {
            "Required. The date coverage starts, as YYYY-MM-DD, for example 2024-03-01.".to_owned()
        }
        (Policies, "effective_end_date") => {
            "Required. The date coverage ends, as YYYY-MM-DD, after the start date.".to_owned()
        }
        (Policies, "company_contact") => {
            "Optional. The insurer's phone number, email or address.".to_owned()
        }
        (Policies, "agent_name") => "Optional. The agent's name.".to_owned(),
        (Policies, "agent_contact") => "Optional. The agent's phone number or email.".to_owned(),
        (_, "make") => "Required. The maker, for example Ruger.".to_owned(),
        (_, "model") => "Required. For example 10/22.".to_owned(),
        (Firearms, "nickname") => {
            "Optional. A name of your own for it, different from every other active firearm's."
                .to_owned()
        }
        (Firearms, "serial_number") => "Required, unless no_serial_attested is TRUE; then leave it \
             blank. As marked, leading zeros included."
            .to_owned(),
        (Accessories, "serial_number") => {
            "Optional. As marked, leading zeros included.".to_owned()
        }
        (Firearms, "no_serial_attested") => {
            "Optional. TRUE when the firearm has no serial number; otherwise FALSE or blank."
                .to_owned()
        }
        (Firearms, "caliber") => "Required, unless cartridge is given and the caliber can be worked \
             out from it (never for a Suppressor). For example 9mm."
            .to_owned(),
        (Accessories, "caliber") => {
            "Optional. Worked out from cartridge when blank, if it can be.".to_owned()
        }
        (_, "cartridge") => {
            "Optional. The cartridge it is chambered for, for example 9x19mm Parabellum.".to_owned()
        }
        (Firearms, "action_type") => format!(
            "Optional. {} It must suit firearm_type; a Suppressor has none.",
            one_of(&lists.action_types)
        ),
        (Firearms, "firearm_type") => format!("Required. {}", one_of(&lists.firearm_types)),
        (Accessories, "kind") => format!("Required. {}", one_of(&lists.accessory_kinds)),
        (_, "notes") => "Optional. Any text.".to_owned(),
        (Firearms, "accessories") => "Optional. Any text, such as a list separated by semicolons. To \
             record an accessory as an item of its own, use the Accessories sheet."
            .to_owned(),
        (_, "status") => "Optional. active (the default) or disposed.".to_owned(),
        (_, "estimated_value") => format!("Optional. {DOLLARS}"),
        // 023 contracts/spreadsheet-format.md "The blank import spreadsheet".
        (_, "value_updated") => format!(
            "Optional. The day the estimated value was set or last checked, {DATE} Leave blank to use the import's day."
        ),
        (_, "last_verified") => format!(
            "Optional. The day you last saw the item in person, {DATE} Leave blank if never."
        ),
        (_, "acquisition_type") => format!(
            "Optional. How it was acquired. {}",
            one_of(AcquisitionType::ALL.iter().map(AcquisitionType::as_str))
        ),
        (_, "acquisition_source") => {
            "Optional. Who or where it came from, for example a shop or a person.".to_owned()
        }
        (_, "acquisition_date") => format!("Optional. The date it was acquired, {DATE}"),
        (_, "acquisition_price") => format!("Optional. {DOLLARS}"),
        (_, "disposition_type") => {
            "Required when status is disposed. One of: sold, traded, gifted, destroyed, lost_stolen."
                .to_owned()
        }
        (_, "disposition_recipient") => {
            "Required when status is disposed. Who it went to.".to_owned()
        }
        (_, "disposition_date") => "Required when status is disposed. YYYY-MM-DD, not a future date \
             and not before acquisition_date."
            .to_owned(),
        (_, "disposition_price") => format!("Optional, even when disposed. {DOLLARS}"),
        (_, "insurance_policy_name") => "Optional. The name of an insurance policy in this database or \
             on the Policies sheet, to schedule it under that policy."
            .to_owned(),
        (_, "scheduled_coverage_amount") => format!(
            "Required when insurance_policy_name is given; blank otherwise. {DOLLARS}"
        ),
        (Firearms, "barrel_length_in") => "Optional. Inches, up to two decimal places, for example \
             16.25. Not for a Suppressor."
            .to_owned(),
        (Firearms, "overall_length_in") => {
            "Optional. Inches, up to two decimal places, for example 36.5.".to_owned()
        }
        (Firearms, "weight_oz") => {
            "Optional. Ounces, up to one decimal place, for example 40.5.".to_owned()
        }
        (Firearms, "capacity") => {
            "Optional. A whole number of rounds, 1 or more. Not for a Suppressor.".to_owned()
        }
        (Firearms, "finish") => "Optional. For example Blued.".to_owned(),
        (Firearms, "condition") => {
            format!("Optional. {}", one_of(Condition::ALL.iter().map(Condition::label)))
        }
        (Firearms, "origin") => format!(
            "Optional. {} Blank when not known.",
            one_of([Origin::Domestic, Origin::Imported, Origin::Reimported].map(|o| o.label()))
        ),
        (Firearms, "year_of_manufacture") => {
            "Optional. A four-digit year, for example 1943.".to_owned()
        }
        (Firearms, "country_of_manufacture") => "Optional. Only when origin is Imported.".to_owned(),
        (Firearms, "importer_name") => {
            "Optional. Only when origin is Imported or Re-imported.".to_owned()
        }
        (Firearms, "original_make" | "original_model" | "original_serial_number") => {
            ORIGIN_MARKS.to_owned()
        }
        (Firearms, "registered_as") => format!("Optional. {}", one_of(&lists.registration_classes)),
        (Firearms, "registration_form") => {
            "Optional. For example Form 4. Needs registered_as.".to_owned()
        }
        (Firearms, "registration_approved") => {
            format!("Optional. The date it was approved, {DATE} Needs registered_as.")
        }
        (Firearms, "registered_to") => {
            "Optional. Who it is registered to. Needs registered_as.".to_owned()
        }
        (Firearms | Accessories, "storage_location") => "Optional. The name of the storage location \
             it is kept in; a name nothing has yet is added. A mounted item is wherever the item \
             it is mounted on is."
            .to_owned(),
        (Firearms, "mounted_on") => "Optional. To record this firearm as mounted on another item: \
             that item's record_id, from either sheet or from your collection, or the label of a \
             row in this file, from either sheet."
            .to_owned(),
        (Accessories, "mounted_on") => "Optional. The record_id of the firearm or accessory it is \
             mounted on, from either sheet or from your collection, or the label of a row in this \
             file, from either sheet. To mount it on a firearm in this file, give that firearm a \
             label and use the same word here. Or leave it blank and mount it in HoploDex after \
             the import."
            .to_owned(),
        // 038 FR-015.
        (Firearms | Accessories, "label") => "Optional. A word of your own for this row, so that \
             another row can name it in mounted_on without a record_id. Give each row you want to \
             name a different word. HoploDex uses it for this import only and doesn't save it."
            .to_owned(),
        _ => return None,
    };
    Some(text)
}

/// The template as a workbook: a "Firearms", an "Accessories" and a "Policies" sheet, each
/// with its header row and no data row, a note on every header, and every
/// column formatted as text (015 FR-005, FR-006).
pub fn workbook(lists: &TemplateLists) -> Result<Workbook, CommandError> {
    let failed = |e| export_error("Failed writing the blank spreadsheet", e);
    let mut workbook = Workbook::new();
    // Excel's built-in Text format (`@`), which every spreadsheet tool knows by number.
    let text = Format::new().set_num_format_index(49);
    for (table, name) in TABLES {
        let sheet = workbook.add_worksheet();
        sheet.set_name(name).map_err(failed)?;
        for (col, column) in columns(table).into_iter().enumerate() {
            let col = col as u16;
            let note = note(table, column, lists).ok_or_else(|| {
                CommandError::new("INTERNAL_ERROR", format!("The column {column} has no note."))
            })?;
            // Room for the text at a note's small type, about 48 characters a line.
            let height = 20 + 13 * (note.chars().count() as u32 / 48 + 1);
            sheet.set_column_format(col, &text).map_err(failed)?;
            sheet.set_column_width(col, column.len().max(10) as f64 + 2.0).map_err(failed)?;
            sheet.write_string(0, col, column).map_err(failed)?;
            let note = Note::new(note).add_author_prefix(false).set_width(320).set_height(height);
            sheet.insert_note(0, col, &note).map_err(failed)?;
        }
    }
    Ok(workbook)
}

/// Writes [`workbook`] to `out`, a file created new for it.
pub fn write_workbook(
    out: impl Write + Seek + Send,
    lists: &TemplateLists,
) -> Result<(), CommandError> {
    workbook(lists)?
        .save_to_writer(out)
        .map_err(|e| export_error("Failed saving the blank spreadsheet", e))
}

/// Writes the template as CSV: each table's header line, and nothing else
/// (015 FR-005), to files created new for them, one per table (016 FR-001).
pub fn write_csv(
    firearms: impl Write,
    accessories: impl Write,
    policies: impl Write,
    storage_locations: impl Write,
) -> Result<(), CommandError> {
    write_csv_table::<0>(firearms, &columns(TableKind::Firearms), std::iter::empty())?;
    write_csv_table::<0>(accessories, &columns(TableKind::Accessories), std::iter::empty())?;
    write_csv_table::<0>(policies, &columns(TableKind::Policies), std::iter::empty())?;
    write_csv_table::<0>(
        storage_locations,
        &columns(TableKind::StorageLocations),
        std::iter::empty(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::spreadsheet::{TableRows, read_table};

    fn lists() -> TemplateLists {
        TemplateLists {
            firearm_types: vec!["TypeA".into(), "TypeB".into()],
            action_types: vec!["ActionA".into()],
            accessory_kinds: vec!["KindA".into(), "KindB".into()],
            registration_classes: vec!["ClassA".into()],
        }
    }

    #[test]
    fn the_template_has_every_column_but_the_export_only_ones_in_order() {
        // 015 FR-003.
        let firearms = columns(TableKind::Firearms);
        // 038 FR-015: and then the import-only column.
        assert_eq!(firearms.len(), FIREARM_COLUMNS.len() - 2 + 1);
        assert_eq!(firearms.first(), Some(&"record_id"));
        assert_eq!(firearms.last(), Some(&"label"));
        assert_eq!(firearms[firearms.len() - 2], "storage_location");
        assert!(!firearms.contains(&"photo_filenames"));
        let accessories = columns(TableKind::Accessories);
        assert_eq!(accessories.len(), ACCESSORY_COLUMNS.len() - 2 + 1);
        assert_eq!(accessories.last(), Some(&"label"));
        assert!(!accessories.contains(&"photo_filenames"));
        for table in [TableKind::Firearms, TableKind::Accessories, TableKind::Policies] {
            assert!(!columns(table).contains(&"document_filenames"));
        }
        // 025 FR-006: the policy table's last column is export-only.
        assert_eq!(columns(TableKind::Policies), POLICY_COLUMNS[..POLICY_COLUMNS.len() - 1]);
        // 038 FR-015: the other two tables have no import-only column.
        assert!(!columns(TableKind::Policies).contains(&"label"));
        assert!(!columns(TableKind::StorageLocations).contains(&"label"));
        for (table, all) in
            [(TableKind::Firearms, FIREARM_COLUMNS), (TableKind::Accessories, ACCESSORY_COLUMNS)]
        {
            let mut kept: Vec<&str> =
                all.iter().copied().filter(|c| !EXPORT_ONLY_COLUMNS.contains(c)).collect();
            kept.extend(IMPORT_ONLY_COLUMNS);
            assert_eq!(columns(table), kept);
        }
    }

    #[test]
    fn import_reads_every_column_of_the_template() {
        // 015 SC-004: a value in every template column reaches the import's row,
        // so the template has no column import ignores. One import reads that
        // isn't in the column list panics in `from_cells`, so it can't be missed.
        for (table, _) in TABLES {
            let headers: Vec<String> = columns(table).into_iter().map(str::to_owned).collect();
            let values: Vec<String> = (0..headers.len()).map(|i| format!("value{i}x")).collect();
            let read =
                read_table(&headers, std::iter::once(values.clone()), "t.csv".into()).unwrap().rows;
            let row = match (table, &read) {
                (TableKind::Firearms, TableRows::Firearms(rows)) => format!("{:?}", rows[0]),
                (TableKind::Accessories, TableRows::Accessories(rows)) => {
                    format!("{:?}", rows[0])
                }
                (TableKind::Policies, TableRows::Policies(rows)) => format!("{:?}", rows[0]),
                (TableKind::StorageLocations, TableRows::StorageLocations(rows)) => {
                    format!("{:?}", rows[0])
                }
                _ => panic!("{table:?} read as another table"),
            };
            for (value, column) in values.iter().zip(&headers) {
                assert!(row.contains(&format!("\"{value}\"")), "{table:?} {column} isn't read");
            }
        }
    }

    #[test]
    fn every_column_of_the_template_has_a_note() {
        // 015 FR-005.
        for (table, _) in TABLES {
            for column in columns(table) {
                let note = note(table, column, &lists());
                assert!(note.is_some_and(|n| n.len() > 10), "{table:?} {column}");
            }
        }
        assert_eq!(note(TableKind::Firearms, "photo_filenames", &lists()), None);
        assert_eq!(note(TableKind::Accessories, "firearm_type", &lists()), None);
        assert_eq!(note(TableKind::Policies, "kind", &lists()), None);
    }

    #[test]
    fn the_notes_describe_linking_by_label_and_no_longer_ask_for_a_made_up_id() {
        // 038 US4-2, US4-3, FR-015, FR-016
        let lists = lists();
        let note = |table, column| note(table, column, &lists).unwrap();
        for table in [TableKind::Firearms, TableKind::Accessories] {
            let label = note(table, "label");
            assert!(label.starts_with("Optional."), "{label}");
            assert!(label.contains("mounted_on"), "{label}");
            assert!(label.contains("doesn't save it"), "{label}");
        }
        for (table, column) in [
            (TableKind::Firearms, "record_id"),
            (TableKind::Firearms, "mounted_on"),
            (TableKind::Accessories, "mounted_on"),
        ] {
            let text = note(table, column);
            assert!(text.contains("label"), "{table:?} {column}: {text}");
            assert!(!text.contains("made-up") && !text.contains("UUID"), "{table:?} {column}");
        }
        assert!(note(TableKind::Accessories, "mounted_on").contains("record_id"));
    }

    #[test]
    fn the_notes_name_the_lists_they_are_given() {
        // 015 FR-005: the fixed lists come from the open database.
        let lists = lists();
        let note = |table, column| note(table, column, &lists).unwrap();
        assert!(note(TableKind::Firearms, "firearm_type").contains("One of: TypeA, TypeB."));
        assert!(note(TableKind::Firearms, "action_type").contains("One of: ActionA."));
        assert!(note(TableKind::Accessories, "kind").contains("One of: KindA, KindB."));
        assert!(note(TableKind::Firearms, "registered_as").contains("One of: ClassA."));
        assert!(note(TableKind::Firearms, "condition").contains("New in box, Like new"));
        assert!(note(TableKind::Firearms, "origin").contains("Domestic, Imported, Re-imported"));
    }
}
