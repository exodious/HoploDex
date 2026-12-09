//! CSV/XLSX export (`rust_xlsxwriter`/`csv`) and the recognition of an
//! imported table's rows per 001 contracts/spreadsheet-format.md. Reading the file
//! itself is `services::import_reader`'s, in a confined child (feature 008).
//! Kept in the Rust backend
//! (001 research.md §6) so the business logic that must be tested against a
//! real SQLCipher DB — matching, validation, conflict resolution — never
//! crosses the IPC boundary mid-computation.

use jiff::civil::Date;

use crate::services::review_dates::{day, parse_day};
use rust_xlsxwriter::Workbook;
use std::borrow::Cow;

use crate::commands::CommandError;
use crate::services::disk_space;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpreadsheetFormat {
    Csv,
    Xlsx,
}

impl SpreadsheetFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }
}

/// Column order per 001 contracts/spreadsheet-format.md. `photo_filenames` is
/// export-only (ignored on import, 001 FR-019). Spec 002 adds seven columns
/// after `condition` and before `photo_filenames` (002 contracts/spreadsheet-format.md's
/// "New columns"); spec 004 adds `cartridge` and `action_type` directly after
/// `caliber` (004 FR-022); spec 005 adds four registration columns after
/// `original_serial_number` (005 FR-019); spec 006 puts `record_id` first and
/// `mounted_on` before `photo_filenames`; 025 puts `document_filenames` last in all three
/// tables. Import finds columns by header, not by position, so this order is the export's only.
pub const FIREARM_COLUMNS: &[&str] = &[
    "record_id",
    "make",
    "model",
    "nickname",
    "serial_number",
    "no_serial_attested",
    "caliber",
    "cartridge",
    "action_type",
    "firearm_type",
    "notes",
    "accessories",
    "status",
    "estimated_value",
    "value_updated",
    "acquisition_type",
    "acquisition_source",
    "acquisition_date",
    "acquisition_price",
    "last_verified",
    "disposition_type",
    "disposition_recipient",
    "disposition_date",
    "disposition_price",
    "insurance_policy_name",
    "scheduled_coverage_amount",
    "barrel_length_in",
    "overall_length_in",
    "weight_oz",
    "capacity",
    "finish",
    "condition",
    "origin",
    "year_of_manufacture",
    "country_of_manufacture",
    "importer_name",
    "original_make",
    "original_model",
    "original_serial_number",
    "registered_as",
    "registration_form",
    "registration_approved",
    "registered_to",
    "mounted_on",
    "storage_location",
    "photo_filenames",
    "document_filenames",
];

/// The columns export writes and import ignores (001 FR-019), which the blank
/// import spreadsheet leaves out (015 FR-003).
pub const EXPORT_ONLY_COLUMNS: &[&str] = &["photo_filenames", "document_filenames"];

/// The columns import reads and export never writes, which the blank import
/// spreadsheet ends the firearm and accessory tables with (038 FR-001,
/// FR-011, FR-015).
pub const IMPORT_ONLY_COLUMNS: &[&str] = &["label"];

/// The accessory table's columns, in export order
/// (006 contracts/spreadsheet-format.md "Accessory
/// table: columns"). Read by header on import, like the firearm table's.
pub const ACCESSORY_COLUMNS: &[&str] = &[
    "record_id",
    "kind",
    "make",
    "model",
    "serial_number",
    "caliber",
    "cartridge",
    "notes",
    "status",
    "estimated_value",
    "value_updated",
    "acquisition_type",
    "acquisition_source",
    "acquisition_date",
    "acquisition_price",
    "last_verified",
    "disposition_type",
    "disposition_recipient",
    "disposition_date",
    "disposition_price",
    "insurance_policy_name",
    "scheduled_coverage_amount",
    "mounted_on",
    "storage_location",
    "photo_filenames",
    "document_filenames",
];

/// The policy table's columns, in export order, which is the policy form's
/// (016 contracts/spreadsheet-format.md "Policy table: columns"). Read by
/// header on import, like the other two tables'.
pub const POLICY_COLUMNS: &[&str] = &[
    "record_id",
    "name",
    "policy_number",
    "insurance_company",
    "unscheduled_coverage_limit",
    "limit_per_firearm_or_accessory",
    "mounted_accessories_share_limit",
    "covers_unattached_accessories",
    "covers_every_storage_location",
    "covered_storage_locations",
    "effective_start_date",
    "effective_end_date",
    "company_contact",
    "agent_name",
    "agent_contact",
    "notes",
    "document_filenames",
];

/// The storage locations table's columns, in export order (029 FR-012,
/// 029 contracts/spreadsheet-format.md). Read by header on import.
pub const STORAGE_LOCATION_COLUMNS: &[&str] = &["storage_location_name", "storage_location_notes"];

/// One exported storage location row (029 FR-012).
#[derive(Debug, Clone, Default)]
pub struct StorageLocationExportRow {
    pub name: String,
    pub notes: String,
}

impl StorageLocationExportRow {
    fn as_fields(&self) -> [&str; 2] {
        [&self.name, &self.notes]
    }
}

/// One raw storage location row, as [`RawPolicyRow`] is one raw policy row.
#[derive(Debug, Clone, Default)]
pub struct RawStorageLocationRow {
    /// Issue #360: the row's number in its sheet, as a spreadsheet tool shows
    /// it: the header's row and every row above it counted, from 1.
    pub row: usize,
    pub name: Option<String>,
    pub notes: Option<String>,
}

impl RawStorageLocationRow {
    fn from_cells(row: usize, mut cells: Cells<'_>) -> Self {
        Self {
            row,
            name: cells.take("storage_location_name"),
            notes: cells.take("storage_location_notes"),
        }
    }
}

/// One exported row — every cell already formatted as display text (blank
/// string for an absent value), per 001 contracts/spreadsheet-format.md.
#[derive(Debug, Clone, Default)]
pub struct FirearmExportRow {
    /// 006 FR-019: the record's identifier, never
    /// blank.
    pub record_id: String,
    pub make: String,
    pub model: String,
    pub nickname: String,
    pub serial_number: String,
    pub no_serial_attested: String,
    pub caliber: String,
    /// 004 FR-022: the recorded cartridge, or
    /// blank.
    pub cartridge: String,
    /// The action's name (`Bolt action`), or blank.
    pub action_type: String,
    pub firearm_type: String,
    pub notes: String,
    pub accessories: String,
    pub status: String,
    pub estimated_value: String,
    /// 023 FR-020: the value date, `YYYY-MM-DD`, or blank.
    pub value_updated: String,
    /// 027 FR-015: the stored value, or blank.
    pub acquisition_type: String,
    pub acquisition_source: String,
    pub acquisition_date: String,
    pub acquisition_price: String,
    /// 023 FR-020: the verification date, `YYYY-MM-DD`, or blank.
    pub last_verified: String,
    pub disposition_type: String,
    pub disposition_recipient: String,
    pub disposition_date: String,
    pub disposition_price: String,
    pub insurance_policy_name: String,
    pub scheduled_coverage_amount: String,
    pub barrel_length_in: String,
    pub overall_length_in: String,
    pub weight_oz: String,
    pub capacity: String,
    pub finish: String,
    pub condition: String,
    /// specs/002-firearm-identification: the origin's display label
    /// (`Domestic`/`Imported`/`Re-imported`), or blank for not specified.
    pub origin: String,
    pub year_of_manufacture: String,
    /// Always blank for a Re-imported firearm: the United States is
    /// displayed, never stored (002 data-model.md).
    pub country_of_manufacture: String,
    pub importer_name: String,
    pub original_make: String,
    pub original_model: String,
    pub original_serial_number: String,
    /// 005 FR-019: the classification's name, the
    /// form, the approved date (`YYYY-MM-DD`) and "Registered to", each
    /// blank when there is none.
    pub registered_as: String,
    pub registration_form: String,
    pub registration_approved: String,
    pub registered_to: String,
    /// The direct host's identifier, a firearm's or an accessory's, or blank
    /// (006 FR-023).
    pub mounted_on: String,
    /// 029 FR-012: the location's name, or blank for none.
    pub storage_location: String,
    pub photo_filenames: String,
    /// 025 FR-002: the record's written document names, `;`-separated.
    pub document_filenames: String,
}

impl FirearmExportRow {
    fn as_fields(&self) -> [&str; 47] {
        [
            &self.record_id,
            &self.make,
            &self.model,
            &self.nickname,
            &self.serial_number,
            &self.no_serial_attested,
            &self.caliber,
            &self.cartridge,
            &self.action_type,
            &self.firearm_type,
            &self.notes,
            &self.accessories,
            &self.status,
            &self.estimated_value,
            &self.value_updated,
            &self.acquisition_type,
            &self.acquisition_source,
            &self.acquisition_date,
            &self.acquisition_price,
            &self.last_verified,
            &self.disposition_type,
            &self.disposition_recipient,
            &self.disposition_date,
            &self.disposition_price,
            &self.insurance_policy_name,
            &self.scheduled_coverage_amount,
            &self.barrel_length_in,
            &self.overall_length_in,
            &self.weight_oz,
            &self.capacity,
            &self.finish,
            &self.condition,
            &self.origin,
            &self.year_of_manufacture,
            &self.country_of_manufacture,
            &self.importer_name,
            &self.original_make,
            &self.original_model,
            &self.original_serial_number,
            &self.registered_as,
            &self.registration_form,
            &self.registration_approved,
            &self.registered_to,
            &self.mounted_on,
            &self.storage_location,
            &self.photo_filenames,
            &self.document_filenames,
        ]
    }
}

/// One exported accessory row, every cell display text
/// (006 contracts/spreadsheet-format.md "Accessory table: columns").
#[derive(Debug, Clone, Default)]
pub struct AccessoryExportRow {
    pub record_id: String,
    /// The kind's name, e.g. `Optic`.
    pub kind: String,
    pub make: String,
    pub model: String,
    pub serial_number: String,
    pub caliber: String,
    pub cartridge: String,
    pub notes: String,
    pub status: String,
    pub estimated_value: String,
    /// 023 FR-020: the value date, `YYYY-MM-DD`, or blank.
    pub value_updated: String,
    /// 027 FR-015: the stored value, or blank.
    pub acquisition_type: String,
    pub acquisition_source: String,
    pub acquisition_date: String,
    pub acquisition_price: String,
    /// 023 FR-020: the verification date, `YYYY-MM-DD`, or blank.
    pub last_verified: String,
    pub disposition_type: String,
    pub disposition_recipient: String,
    pub disposition_date: String,
    pub disposition_price: String,
    pub insurance_policy_name: String,
    pub scheduled_coverage_amount: String,
    pub mounted_on: String,
    /// 029 FR-012: the location's name, or blank for none.
    pub storage_location: String,
    pub photo_filenames: String,
    pub document_filenames: String,
}

impl AccessoryExportRow {
    fn as_fields(&self) -> [&str; 26] {
        [
            &self.record_id,
            &self.kind,
            &self.make,
            &self.model,
            &self.serial_number,
            &self.caliber,
            &self.cartridge,
            &self.notes,
            &self.status,
            &self.estimated_value,
            &self.value_updated,
            &self.acquisition_type,
            &self.acquisition_source,
            &self.acquisition_date,
            &self.acquisition_price,
            &self.last_verified,
            &self.disposition_type,
            &self.disposition_recipient,
            &self.disposition_date,
            &self.disposition_price,
            &self.insurance_policy_name,
            &self.scheduled_coverage_amount,
            &self.mounted_on,
            &self.storage_location,
            &self.photo_filenames,
            &self.document_filenames,
        ]
    }
}

/// One exported policy row, every cell display text (016 FR-002).
#[derive(Debug, Clone, Default)]
pub struct PolicyExportRow {
    pub record_id: String,
    pub name: String,
    pub policy_number: String,
    pub insurance_company: String,
    /// Blank for a policy with no blanket coverage.
    pub blanket_coverage_limit: String,
    /// 026 FR-016: these three go with unscheduled coverage; `TRUE`, `FALSE`
    /// or blank for the two choices.
    pub limit_per_firearm_or_accessory: String,
    pub mounted_accessories_share_limit: String,
    pub covers_unattached_accessories: String,
    /// 029 FR-012: `TRUE` or `FALSE`, blank without unscheduled coverage or when
    /// not recorded.
    pub covers_every_storage_location: String,
    /// The chosen locations' names, one per line, when it is `FALSE`.
    pub covered_storage_locations: String,
    pub effective_start_date: String,
    pub effective_end_date: String,
    pub company_contact: String,
    pub agent_name: String,
    pub agent_contact: String,
    pub notes: String,
    pub document_filenames: String,
}

impl PolicyExportRow {
    fn as_fields(&self) -> [&str; 17] {
        [
            &self.record_id,
            &self.name,
            &self.policy_number,
            &self.insurance_company,
            &self.blanket_coverage_limit,
            &self.limit_per_firearm_or_accessory,
            &self.mounted_accessories_share_limit,
            &self.covers_unattached_accessories,
            &self.covers_every_storage_location,
            &self.covered_storage_locations,
            &self.effective_start_date,
            &self.effective_end_date,
            &self.company_contact,
            &self.agent_name,
            &self.agent_contact,
            &self.notes,
            &self.document_filenames,
        ]
    }
}

/// One raw imported row — every cell as the string found in the source
/// file (or `None` if the column was blank/absent), before any validation
/// or type coercion. `photo_filenames` and `document_filenames` are
/// deliberately omitted: ignored on import per 001 FR-019 and 025 FR-006.
#[derive(Debug, Clone, Default)]
pub struct RawImportRow {
    /// Issue #360: the row's number in its sheet, as a spreadsheet tool shows
    /// it: the header's row and every row above it counted, from 1.
    pub row: usize,
    /// 006 FR-022: the identifier cell, as found
    /// (trimmed, `None` when blank or the column is absent).
    pub record_id: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub nickname: Option<String>,
    pub serial_number: Option<String>,
    pub no_serial_attested: Option<String>,
    pub caliber: Option<String>,
    pub cartridge: Option<String>,
    pub action_type: Option<String>,
    pub firearm_type: Option<String>,
    pub notes: Option<String>,
    pub accessories: Option<String>,
    pub status: Option<String>,
    pub estimated_value: Option<String>,
    /// 023 FR-021: the value date as read; blank follows 023 FR-002.
    pub value_updated: Option<String>,
    /// 023 FR-021: blank means never verified.
    pub last_verified: Option<String>,
    pub acquisition_type: Option<String>,
    pub acquisition_source: Option<String>,
    pub acquisition_date: Option<String>,
    pub acquisition_price: Option<String>,
    pub disposition_type: Option<String>,
    pub disposition_recipient: Option<String>,
    pub disposition_date: Option<String>,
    pub disposition_price: Option<String>,
    pub insurance_policy_name: Option<String>,
    pub scheduled_coverage_amount: Option<String>,
    pub barrel_length_in: Option<String>,
    pub overall_length_in: Option<String>,
    pub weight_oz: Option<String>,
    pub capacity: Option<String>,
    pub finish: Option<String>,
    pub condition: Option<String>,
    pub origin: Option<String>,
    pub year_of_manufacture: Option<String>,
    pub country_of_manufacture: Option<String>,
    pub importer_name: Option<String>,
    pub original_make: Option<String>,
    pub original_model: Option<String>,
    pub original_serial_number: Option<String>,
    pub registered_as: Option<String>,
    pub registration_form: Option<String>,
    pub registration_approved: Option<String>,
    pub registered_to: Option<String>,
    /// The host's identifier cell (006 FR-023), as found.
    pub mounted_on: Option<String>,
    /// 029 FR-012.
    pub storage_location: Option<String>,
    /// 038 FR-001: the row's `label` cell, as found.
    pub label: Option<String>,
}

/// One raw accessory row, as [`RawImportRow`] is one raw firearm row.
#[derive(Debug, Clone, Default)]
pub struct RawAccessoryRow {
    /// Issue #360: the row's number in its sheet, as a spreadsheet tool shows
    /// it: the header's row and every row above it counted, from 1.
    pub row: usize,
    pub record_id: Option<String>,
    pub kind: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub caliber: Option<String>,
    pub cartridge: Option<String>,
    pub notes: Option<String>,
    pub status: Option<String>,
    pub estimated_value: Option<String>,
    /// 023 FR-021: the value date as read; blank follows 023 FR-002.
    pub value_updated: Option<String>,
    /// 023 FR-021: blank means never verified.
    pub last_verified: Option<String>,
    pub acquisition_type: Option<String>,
    pub acquisition_source: Option<String>,
    pub acquisition_date: Option<String>,
    pub acquisition_price: Option<String>,
    pub disposition_type: Option<String>,
    pub disposition_recipient: Option<String>,
    pub disposition_date: Option<String>,
    pub disposition_price: Option<String>,
    pub insurance_policy_name: Option<String>,
    pub scheduled_coverage_amount: Option<String>,
    pub mounted_on: Option<String>,
    /// 029 FR-012.
    pub storage_location: Option<String>,
    /// 038 FR-001: the row's `label` cell, as found.
    pub label: Option<String>,
}

/// One raw policy row, as [`RawImportRow`] is one raw firearm row
/// (016 FR-007).
#[derive(Debug, Clone, Default)]
pub struct RawPolicyRow {
    /// Issue #360: the row's number in its sheet, as a spreadsheet tool shows
    /// it: the header's row and every row above it counted, from 1.
    pub row: usize,
    pub record_id: Option<String>,
    pub name: Option<String>,
    pub policy_number: Option<String>,
    pub insurance_company: Option<String>,
    pub blanket_coverage_limit: Option<String>,
    pub limit_per_firearm_or_accessory: Option<String>,
    pub mounted_accessories_share_limit: Option<String>,
    pub covers_unattached_accessories: Option<String>,
    /// 029 FR-012.
    pub covers_every_storage_location: Option<String>,
    pub covered_storage_locations: Option<String>,
    pub effective_start_date: Option<String>,
    pub effective_end_date: Option<String>,
    pub company_contact: Option<String>,
    pub agent_name: Option<String>,
    pub agent_contact: Option<String>,
    pub notes: Option<String>,
}

fn non_blank(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

/// Which column of a table each column of the file is, by header
/// (004 research.md §12): trimmed and in any letter case. A header that is not a
/// known column maps to `None` and its cells are ignored; a known column the
/// file does not have reads as blank on every row.
struct HeaderMap {
    /// The table's columns, then any import-only ones (038 FR-001).
    columns: Vec<&'static str>,
    /// For each column of the file, its index in `columns`.
    map: Vec<Option<usize>>,
}

/// A header cell as compared: a byte-order mark starts some spreadsheets'
/// first header.
fn header_name(header: &str) -> String {
    header.trim_start_matches('\u{feff}').trim().to_lowercase()
}

impl HeaderMap {
    /// Fails, naming the column, when two headers are the same known column
    /// (004 contracts/spreadsheet-format.md "Columns are read by header"), and
    /// naming `source` (the file, and the sheet of a workbook that holds
    /// several), since one import can take several files (006 FR-022).
    fn new<'a>(
        columns: &'static [&'static str],
        import_only: &'static [&'static str],
        headers: impl Iterator<Item = &'a str>,
        source: &str,
    ) -> Result<Self, CommandError> {
        let columns: Vec<&'static str> = columns.iter().chain(import_only).copied().collect();
        let mut seen = vec![false; columns.len()];
        let mut map = Vec::new();
        for header in headers {
            let header = header_name(header);
            let column = columns.iter().position(|known| *known == header);
            if let Some(column) = column
                && std::mem::replace(&mut seen[column], true)
            {
                return Err(CommandError::new(
                    "VALIDATION_ERROR",
                    format!("{source}: the header has two \"{}\" columns.", columns[column]),
                ));
            }
            map.push(column);
        }
        Ok(Self { columns, map })
    }

    /// The row's cells by position in `columns`, blank cells as `None`.
    fn cells(&self, cells: &[String]) -> Cells<'_> {
        let mut by_column: Vec<Option<String>> = vec![None; self.columns.len()];
        for (cell, column) in cells.iter().zip(&self.map) {
            if let Some(column) = column {
                by_column[*column] = non_blank(cell);
            }
        }
        Cells { columns: &self.columns, by_column }
    }
}

/// One row's cells, taken out by column name.
struct Cells<'a> {
    columns: &'a [&'static str],
    by_column: Vec<Option<String>>,
}

impl Cells<'_> {
    fn take(&mut self, name: &str) -> Option<String> {
        let column = self.columns.iter().position(|known| *known == name).expect("a known column");
        self.by_column[column].take()
    }
}

impl RawImportRow {
    fn from_cells(row: usize, mut cells: Cells<'_>) -> Self {
        let mut take = |name: &str| cells.take(name);
        RawImportRow {
            row,
            record_id: take("record_id"),
            make: take("make"),
            model: take("model"),
            nickname: take("nickname"),
            serial_number: take("serial_number"),
            no_serial_attested: take("no_serial_attested"),
            caliber: take("caliber"),
            cartridge: take("cartridge"),
            action_type: take("action_type"),
            firearm_type: take("firearm_type"),
            notes: take("notes"),
            accessories: take("accessories"),
            status: take("status"),
            estimated_value: take("estimated_value"),
            value_updated: take("value_updated"),
            last_verified: take("last_verified"),
            acquisition_type: take("acquisition_type"),
            acquisition_source: take("acquisition_source"),
            acquisition_date: take("acquisition_date"),
            acquisition_price: take("acquisition_price"),
            disposition_type: take("disposition_type"),
            disposition_recipient: take("disposition_recipient"),
            disposition_date: take("disposition_date"),
            disposition_price: take("disposition_price"),
            insurance_policy_name: take("insurance_policy_name"),
            scheduled_coverage_amount: take("scheduled_coverage_amount"),
            barrel_length_in: take("barrel_length_in"),
            overall_length_in: take("overall_length_in"),
            weight_oz: take("weight_oz"),
            capacity: take("capacity"),
            finish: take("finish"),
            condition: take("condition"),
            origin: take("origin"),
            year_of_manufacture: take("year_of_manufacture"),
            country_of_manufacture: take("country_of_manufacture"),
            importer_name: take("importer_name"),
            original_make: take("original_make"),
            original_model: take("original_model"),
            original_serial_number: take("original_serial_number"),
            registered_as: take("registered_as"),
            registration_form: take("registration_form"),
            registration_approved: take("registration_approved"),
            registered_to: take("registered_to"),
            mounted_on: take("mounted_on"),
            storage_location: take("storage_location"),
            label: take("label"),
        }
    }
}

impl RawAccessoryRow {
    fn from_cells(row: usize, mut cells: Cells<'_>) -> Self {
        let mut take = |name: &str| cells.take(name);
        RawAccessoryRow {
            row,
            record_id: take("record_id"),
            kind: take("kind"),
            make: take("make"),
            model: take("model"),
            serial_number: take("serial_number"),
            caliber: take("caliber"),
            cartridge: take("cartridge"),
            notes: take("notes"),
            status: take("status"),
            estimated_value: take("estimated_value"),
            value_updated: take("value_updated"),
            last_verified: take("last_verified"),
            acquisition_type: take("acquisition_type"),
            acquisition_source: take("acquisition_source"),
            acquisition_date: take("acquisition_date"),
            acquisition_price: take("acquisition_price"),
            disposition_type: take("disposition_type"),
            disposition_recipient: take("disposition_recipient"),
            disposition_date: take("disposition_date"),
            disposition_price: take("disposition_price"),
            insurance_policy_name: take("insurance_policy_name"),
            scheduled_coverage_amount: take("scheduled_coverage_amount"),
            mounted_on: take("mounted_on"),
            storage_location: take("storage_location"),
            label: take("label"),
        }
    }
}

impl RawPolicyRow {
    fn from_cells(row: usize, mut cells: Cells<'_>) -> Self {
        let mut take = |name: &str| cells.take(name);
        RawPolicyRow {
            row,
            record_id: take("record_id"),
            name: take("name"),
            policy_number: take("policy_number"),
            insurance_company: take("insurance_company"),
            blanket_coverage_limit: take("unscheduled_coverage_limit"),
            limit_per_firearm_or_accessory: take("limit_per_firearm_or_accessory"),
            mounted_accessories_share_limit: take("mounted_accessories_share_limit"),
            covers_unattached_accessories: take("covers_unattached_accessories"),
            covers_every_storage_location: take("covers_every_storage_location"),
            covered_storage_locations: take("covered_storage_locations"),
            effective_start_date: take("effective_start_date"),
            effective_end_date: take("effective_end_date"),
            company_contact: take("company_contact"),
            agent_name: take("agent_name"),
            agent_contact: take("agent_contact"),
            notes: take("notes"),
        }
    }
}

/// Formats a whole-dollar amount as plain digits (`1250`: no `$`, no
/// thousands separator, no decimals), or `""` when absent — the
/// 001 contracts/spreadsheet-format.md "Amounts" convention (001 FR-037).
pub fn dollars_to_string(dollars: Option<i64>) -> String {
    dollars.map(|d| d.to_string()).unwrap_or_default()
}

/// Parses an amount cell into whole dollars (001 FR-037). A leading `$`,
/// thousands commas and whitespace are dropped, and a zero fraction
/// (`450.00`) is accepted; a value with non-zero cents, a sign, or any other
/// text is an `Err` naming `column`, never rounded. A blank cell is `None`.
pub fn parse_whole_dollars(column: &str, value: &Option<String>) -> Result<Option<i64>, String> {
    let Some(raw) = value.as_deref() else {
        return Ok(None);
    };
    let cleaned: String =
        raw.chars().filter(|c| !c.is_whitespace() && *c != '$' && *c != ',').collect();
    if cleaned.is_empty() && raw.trim().is_empty() {
        return Ok(None);
    }

    let (whole, fraction) = match cleaned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (cleaned.as_str(), None),
    };
    let digits_only = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    if !digits_only(whole) || fraction.is_some_and(|f| !digits_only(f)) {
        return Err(format!("{column}: {raw:?} is not a whole-dollar amount"));
    }
    if fraction.is_some_and(|f| f.chars().any(|c| c != '0')) {
        return Err(format!("{column}: whole dollars only, but {raw:?} has cents"));
    }
    whole
        .parse::<i64>()
        .map(Some)
        .map_err(|_| format!("{column}: {raw:?} is too large to be an amount"))
}

/// The strftime patterns a written date is tried against (018 FR-005,
/// 018 research.md §3): the date library reads it, not code of our own (owner,
/// 2026-11-28). Day first comes before month first, so an ambiguous date's
/// first reading is its day-first one (018 research.md §4). jiff's `%B` reads
/// only a full month name, so each pattern with one is followed by its `%b`
/// twin for the short name, which chrono's `%B` read as well.
const WRITTEN_DATE_PATTERNS: [&str; 23] = [
    "%Y-%m-%d",
    "%Y/%m/%d",
    "%Y.%m.%d",
    "%d %B %Y",
    "%d %b %Y",
    "%d-%B-%Y",
    "%d-%b-%Y",
    "%d %B. %Y",
    "%d %b. %Y",
    "%B %d, %Y",
    "%b %d, %Y",
    "%B %d %Y",
    "%b %d %Y",
    "%B. %d, %Y",
    "%b. %d, %Y",
    "%B. %d %Y",
    "%b. %d %Y",
    "%d/%m/%Y",
    "%m/%d/%Y",
    "%d-%m-%Y",
    "%m-%d-%Y",
    "%d.%m.%Y",
    "%m.%d.%Y",
];

/// What a date column's text reads as (018 FR-005 to FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrittenDate {
    Date(Date),
    /// Two real, different readings: day first, then month first.
    Ambiguous(Date, Date),
    /// Read only with a year of this many digits, below four (018 FR-006a).
    ShortYear(usize),
    NotADate,
}

/// Reads a written date (018 FR-005): `text`, without its surrounding spaces,
/// tried against every pattern of [`WRITTEN_DATE_PATTERNS`], its whitespace
/// read as [`parse_day`] does. `%Y` takes one to four digits, so a year written short reads as a year below
/// 1000 (018 FR-006a).
pub fn read_written_date(text: &str) -> WrittenDate {
    let text = text.trim();
    let runs: Vec<&str> =
        text.split(|c: char| !c.is_ascii_digit()).filter(|run| !run.is_empty()).collect();
    let mut readings: Vec<Date> = Vec::new();
    let mut short_year = None;
    for pattern in WRITTEN_DATE_PATTERNS {
        let Some(date) = parse_day(text, pattern) else {
            continue;
        };
        if date.year() < 1000 {
            let year = if pattern.starts_with("%Y") { runs.first() } else { runs.last() };
            short_year = year.map(|run| run.len()).or(short_year);
        } else if !readings.contains(&date) {
            readings.push(date);
        }
    }
    // A space in a pattern also matches no space, so `%B %d %Y` reads
    // `March 2024` as day 20 of the year 24: only text whose every run of
    // digits is at most three long holds a short year.
    let short_year = short_year.filter(|_| runs.iter().all(|run| run.len() <= 3));
    match (&readings[..], short_year) {
        ([], Some(digits)) => WrittenDate::ShortYear(digits),
        ([], None) => WrittenDate::NotADate,
        ([date], _) => WrittenDate::Date(*date),
        ([day_first, month_first, ..], _) => WrittenDate::Ambiguous(*day_first, *month_first),
    }
}

/// Reads a date column's cell for import (018 FR-001, FR-005 to FR-007): a
/// written date becomes `YYYY-MM-DD`; text that is no date is left as it is,
/// for the column's validation to refuse with its usual message; an ambiguous
/// date or a year of fewer than four digits is an `Err` naming `column` (018
/// FR-006, FR-006a).
/// A blank cell is `None`.
pub fn parse_import_date(column: &str, value: &Option<String>) -> Result<Option<String>, String> {
    let Some(raw) = value.as_deref() else {
        return Ok(None);
    };
    let text = raw.trim();
    match read_written_date(text) {
        WrittenDate::Date(date) => Ok(Some(day(date))),
        WrittenDate::NotADate => Ok(value.clone()),
        WrittenDate::Ambiguous(day_first, month_first) => Err(format!(
            "{column}: {text} could be {} or {}. Write it as {} or {}.",
            day_first.strftime("%-d %B %Y"),
            month_first.strftime("%B %-d, %Y"),
            day(day_first),
            day(month_first),
        )),
        WrittenDate::ShortYear(digits) => Err(format!(
            "{column}: {text} has a {}-digit year. Write the year in full, as in 2024-03-01.",
            ["one", "two", "three"][digits - 1]
        )),
    }
}

/// Formats a stored scaled integer (`1625` hundredths, `405` tenths) as a
/// plain decimal with no trailing zeros (`16.25`, `18`, `40.5`), or `""` when
/// absent — the 001 contracts/spreadsheet-format.md "Physical details" convention (001 FR-039).
pub fn scaled_to_string(value: Option<i64>, places: u32) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let scale = 10_i64.pow(places);
    let (whole, fraction) = (value / scale, value % scale);
    if fraction == 0 {
        return whole.to_string();
    }
    let fraction = format!("{fraction:0width$}", width = places as usize);
    format!("{whole}.{}", fraction.trim_end_matches('0'))
}

/// Parses a physical-detail cell into a positive integer scaled by
/// `10^places` (001 FR-039): `16.25` with 2 places is 1625. More precision than
/// `places` is rounded half up to the nearest storable unit (`16.255` is
/// 1626, `40.54` with 1 place is 405); a sign, zero (including a value that
/// rounds to zero) or any other text is an `Err` naming `column`. A blank
/// cell is `None`. With 0 places it parses a whole number (a capacity),
/// where a fraction is an `Err`, since half a round means nothing.
pub fn parse_scaled_decimal(
    column: &str,
    value: &Option<String>,
    places: u32,
) -> Result<Option<i64>, String> {
    let Some(raw) = value.as_deref().map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(None);
    };
    let (whole, fraction) = match raw.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (raw, ""),
    };
    let digits = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    let well_formed = !whole.is_empty()
        && digits(whole)
        && digits(fraction)
        && (!raw.contains('.') || !fraction.is_empty());
    if !well_formed {
        return Err(format!("{column}: {raw:?} is not a number"));
    }
    let (kept, beyond) = fraction.split_at(fraction.len().min(places as usize));
    if places == 0 && beyond.chars().any(|c| c != '0') {
        return Err(format!("{column}: {raw:?} must be a whole number"));
    }
    let padded = format!("{kept:0<width$}", width = places as usize);
    let too_large = || format!("{column}: {raw:?} is too large");
    let truncated = format!("{whole}{padded}").parse::<i64>().map_err(|_| too_large())?;
    let round_up = beyond.starts_with(|c: char| c >= '5');
    let scaled = if round_up { truncated.checked_add(1).ok_or_else(too_large)? } else { truncated };
    if scaled == 0 {
        return Err(format!("{column}: {raw:?} must be greater than 0"));
    }
    Ok(Some(scaled))
}

/// A failure writing the export; a full disk is `DISK_FULL`, whichever
/// writer reported it. The workbook and CSV writers hold their I/O errors
/// without exposing them as a `source`, so they are looked for by variant.
pub(crate) fn export_error(what: &str, e: impl std::error::Error + 'static) -> CommandError {
    let any: &(dyn std::error::Error + 'static) = &e;
    let full = match any.downcast_ref::<rust_xlsxwriter::XlsxError>() {
        Some(rust_xlsxwriter::XlsxError::IoError(io)) => disk_space::is_disk_full(io),
        Some(rust_xlsxwriter::XlsxError::ZipError(zip)) => disk_space::chain_is_disk_full(zip),
        _ => match any.downcast_ref::<csv::Error>().map(csv::Error::kind) {
            Some(csv::ErrorKind::Io(io)) => disk_space::is_disk_full(io),
            _ => disk_space::chain_is_disk_full(any),
        },
    };
    if full {
        CommandError::disk_full(None)
    } else {
        CommandError::new("INTERNAL_ERROR", format!("{what}: {e}"))
    }
}

/// The characters that make a spreadsheet program read a cell as a formula.
const FORMULA_TRIGGERS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// Where a new cell can start inside a cell's text, for a program that splits
/// fields on `;`: after a `;`, and after a line break, since such a program
/// doesn't see this file's quoting.
const CELL_BREAKS: [char; 3] = [';', '\n', '\r'];

/// Whether `part` needs the guard before it: a formula trigger, possibly behind
/// quotes (`"=1` reads as `=1` to such a program). `'` counts as a quote here,
/// so that a text's own `'` survives the round trip.
fn needs_guard(part: &str) -> bool {
    part.trim_start_matches(['\'', '"']).starts_with(FORMULA_TRIGGERS)
}

/// Protects one CSV text cell against formula injection (Constitution V,
/// 006 contracts/spreadsheet-format.md): at its start and after each of
/// [`CELL_BREAKS`], text that [`needs_guard`] gets a leading `'`.
/// `unprotect_csv_cell` is its exact inverse for every cell.
fn protect_csv_cell(cell: &str) -> Cow<'_, str> {
    if !cell.split_inclusive(CELL_BREAKS).any(needs_guard) {
        return Cow::Borrowed(cell);
    }
    let mut protected = String::with_capacity(cell.len() + 1);
    for part in cell.split_inclusive(CELL_BREAKS) {
        if needs_guard(part) {
            protected.push('\'');
        }
        protected.push_str(part);
    }
    Cow::Owned(protected)
}

/// Removes each `'` that `protect_csv_cell` adds.
pub fn unprotect_csv_cell(cell: &str) -> Cow<'_, str> {
    fn plain(part: &str) -> &str {
        match part.strip_prefix('\'') {
            Some(rest) if needs_guard(rest) => rest,
            _ => part,
        }
    }
    if cell.split_inclusive(CELL_BREAKS).all(|part| plain(part) == part) {
        return Cow::Borrowed(cell);
    }
    Cow::Owned(cell.split_inclusive(CELL_BREAKS).map(plain).collect())
}

pub(crate) fn write_csv_table<const N: usize>(
    out: impl std::io::Write,
    columns: &[&str],
    rows: impl Iterator<Item = [String; N]>,
) -> Result<(), CommandError> {
    // Every field is quoted, so that `;` or a space never stands bare (006
    // contracts/spreadsheet-format.md).
    let mut writer =
        csv::WriterBuilder::new().quote_style(csv::QuoteStyle::Always).from_writer(out);
    writer.write_record(columns).map_err(|e| export_error("Failed writing export header", e))?;
    for row in rows {
        writer
            .write_record(row.iter().map(|cell| protect_csv_cell(cell).into_owned()))
            .map_err(|e| export_error("Failed writing export row", e))?;
    }
    writer.flush().map_err(|e| export_error("Failed saving the export file", e))
}

/// Writes the firearm table as CSV to `out`, a file the export created
/// exclusively (issue #74), so no existing file is ever opened or truncated.
pub fn write_firearm_csv(
    out: impl std::io::Write,
    rows: &[FirearmExportRow],
) -> Result<(), CommandError> {
    write_csv_table(out, FIREARM_COLUMNS, rows.iter().map(|row| row.as_fields().map(str::to_owned)))
}

/// Writes the accessory table as CSV to `out`, as [`write_firearm_csv`].
pub fn write_accessory_csv(
    out: impl std::io::Write,
    rows: &[AccessoryExportRow],
) -> Result<(), CommandError> {
    write_csv_table(
        out,
        ACCESSORY_COLUMNS,
        rows.iter().map(|row| row.as_fields().map(str::to_owned)),
    )
}

/// Writes the policy table as CSV to `out`, as [`write_firearm_csv`]
/// (016 FR-001).
pub fn write_policy_csv(
    out: impl std::io::Write,
    rows: &[PolicyExportRow],
) -> Result<(), CommandError> {
    write_csv_table(out, POLICY_COLUMNS, rows.iter().map(|row| row.as_fields().map(str::to_owned)))
}

/// Writes the storage locations table as CSV to `out`, as [`write_firearm_csv`]
/// (029 FR-012).
pub fn write_storage_location_csv(
    out: impl std::io::Write,
    rows: &[StorageLocationExportRow],
) -> Result<(), CommandError> {
    write_csv_table(
        out,
        STORAGE_LOCATION_COLUMNS,
        rows.iter().map(|row| row.as_fields().map(str::to_owned)),
    )
}

fn write_sheet<'a>(
    workbook: &mut Workbook,
    name: &str,
    columns: &[&str],
    rows: impl Iterator<Item = Vec<&'a str>>,
) -> Result<(), CommandError> {
    let sheet = workbook.add_worksheet();
    sheet.set_name(name).map_err(|e| export_error("Failed naming a sheet", e))?;
    for (col, header) in columns.iter().enumerate() {
        sheet
            .write_string(0, col as u16, *header)
            .map_err(|e| export_error("Failed writing export header", e))?;
    }
    for (row_index, row) in rows.enumerate() {
        for (col, value) in row.iter().enumerate() {
            sheet
                .write_string((row_index + 1) as u32, col as u16, *value)
                .map_err(|e| export_error("Failed writing export row", e))?;
        }
    }
    Ok(())
}

/// Writes one workbook: the "Firearms" sheet, the "Accessories" sheet when
/// `accessories` is given (006 contracts/spreadsheet-format.md "Two
/// tables"), and the "Policies" sheet after them when `policies` is given
/// (016 FR-001), then the "Storage locations" sheet when `storage_locations`
/// is given (029 FR-012). The workbook goes to `out`, a file the export created
/// exclusively (issue #74).
pub fn write_workbook(
    out: impl std::io::Write + std::io::Seek + Send,
    firearms: &[FirearmExportRow],
    accessories: Option<&[AccessoryExportRow]>,
    policies: Option<&[PolicyExportRow]>,
    storage_locations: Option<&[StorageLocationExportRow]>,
) -> Result<(), CommandError> {
    let mut workbook = Workbook::new();
    write_sheet(
        &mut workbook,
        "Firearms",
        FIREARM_COLUMNS,
        firearms.iter().map(|row| row.as_fields().to_vec()),
    )?;
    if let Some(accessories) = accessories {
        write_sheet(
            &mut workbook,
            "Accessories",
            ACCESSORY_COLUMNS,
            accessories.iter().map(|row| row.as_fields().to_vec()),
        )?;
    }
    if let Some(policies) = policies {
        write_sheet(
            &mut workbook,
            "Policies",
            POLICY_COLUMNS,
            policies.iter().map(|row| row.as_fields().to_vec()),
        )?;
    }
    if let Some(locations) = storage_locations {
        write_sheet(
            &mut workbook,
            "Storage locations",
            STORAGE_LOCATION_COLUMNS,
            locations.iter().map(|row| row.as_fields().to_vec()),
        )?;
    }
    workbook.save_to_writer(out).map_err(|e| export_error("Failed saving the export file", e))
}

/// The rows of one recognized table, or a workbook's sheet that is no table
/// and was skipped (018 FR-009).
#[derive(Debug)]
pub enum TableRows {
    Firearms(Vec<RawImportRow>),
    Accessories(Vec<RawAccessoryRow>),
    Policies(Vec<RawPolicyRow>),
    /// 029 FR-012.
    StorageLocations(Vec<RawStorageLocationRow>),
    Skipped(NotATable),
}

/// Which table a sheet is (006 contracts/spreadsheet-format.md "Recognizing a
/// table on import"; 016 FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableKind {
    Firearms,
    Accessories,
    Policies,
    /// 029 FR-012.
    StorageLocations,
}

/// A recognized table and where it was read from: the file, and the sheet of
/// a workbook that holds several, kept apart as 008 contracts/tauri-commands.md
/// keeps `details.file` and `details.sheet`.
#[derive(Debug)]
pub struct ReadTable {
    pub file: String,
    pub sheet: Option<String>,
    pub rows: TableRows,
}

impl ReadTable {
    /// Where the table was read from, as the stop messages name it.
    pub fn source(&self) -> String {
        source(&self.file, self.sheet.as_deref())
    }
}

/// `inventory.xlsx`, or `inventory.xlsx, sheet "Firearms"`.
pub fn source(file: &str, sheet: Option<&str>) -> String {
    match sheet {
        Some(sheet) => format!("{file}, sheet \"{sheet}\""),
        None => file.to_owned(),
    }
}

/// Why a header row makes no table (006 FR-022, 016 FR-007, 018 FR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotATable {
    NeitherColumn,
    /// More than one of the columns that tell the tables apart: which of
    /// [`TELLING_COLUMNS`] it has, as bits.
    Clash(u8),
}

/// The columns that tell the tables apart (006 FR-022, 016 FR-007, 029
/// FR-012), in the order messages name them.
const TELLING_COLUMNS: [(&str, TableKind); 4] = [
    ("firearm_type", TableKind::Firearms),
    ("kind", TableKind::Accessories),
    ("policy_number", TableKind::Policies),
    ("storage_location_name", TableKind::StorageLocations),
];

impl NotATable {
    /// Why a workbook's sheet was skipped, as the import report says it
    /// (018 FR-011).
    pub fn notice(self) -> String {
        match self {
            Self::NeitherColumn => {
                "Its header has no firearm_type, kind, policy_number or storage_location_name column."
                    .to_owned()
            }
            Self::Clash(found) => {
                format!("Its header has {}; a table has only one of them.", clashing(&named(found)))
            }
        }
    }

    /// 006 FR-022, 018 FR-015: a CSV file whose header makes no table stops
    /// the import, naming `source` and the columns that clash.
    fn stop(self, source: &str) -> CommandError {
        let message = match self {
            Self::NeitherColumn => format!(
                "{source}: this isn't a HoploDex firearm, accessory, policy or storage location \
                 table. Its header needs a firearm_type, a kind, a policy_number or a \
                 storage_location_name column."
            ),
            Self::Clash(found) => {
                format!("{source} has {}; a table has only one of them.", clashing(&named(found)))
            }
        };
        CommandError::new("VALIDATION_ERROR", message)
    }
}

/// The names of the telling columns a clash's bits stand for.
fn named(bits: u8) -> Vec<&'static str> {
    TELLING_COLUMNS
        .iter()
        .enumerate()
        .filter(|(index, _)| bits & (1 << index) != 0)
        .map(|(_, (name, _))| *name)
        .collect()
}

/// "both kind and policy_number", or "firearm_type, kind and policy_number".
fn clashing(found: &[&str]) -> String {
    match found {
        [one, other] => format!("both {one} and {other}"),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
        [] => String::new(),
    }
}

/// 006 FR-022, 016 FR-007, 029 FR-012: the header row decides. Exactly one of
/// `firearm_type` (the firearm table), `kind` (the accessory table),
/// `policy_number` (the policy table) and `storage_location_name` (the storage
/// locations table) makes a table; none, or more than one, is not a table.
fn recognize(headers: &[String]) -> Result<TableKind, NotATable> {
    let names: Vec<String> = headers.iter().map(|h| header_name(h)).collect();
    let present: Vec<(usize, TableKind)> = TELLING_COLUMNS
        .iter()
        .enumerate()
        .filter(|(_, (column, _))| names.iter().any(|name| name == column))
        .map(|(index, (_, kind))| (index, *kind))
        .collect();
    match present.as_slice() {
        [] => Err(NotATable::NeitherColumn),
        [(_, kind)] => Ok(*kind),
        several => {
            Err(NotATable::Clash(several.iter().fold(0, |bits, (index, _)| bits | 1 << index)))
        }
    }
}

/// One sheet's header and data rows, as text, read from `file`.
pub fn read_table(
    headers: &[String],
    data: impl Iterator<Item = Vec<String>>,
    file: String,
) -> Result<ReadTable, CommandError> {
    let mut reader = TableReader::new();
    reader.push_row(headers.to_vec());
    for row in data {
        reader.push_row(row);
    }
    reader
        .finish(file, None)?
        .ok_or_else(|| CommandError::new("VALIDATION_ERROR", "The table has no header row."))
}

fn is_blank_header(headers: &[String]) -> bool {
    headers.iter().all(|h| h.trim().is_empty())
}

/// How a [`TableReader`] treats the rows after its header.
enum Rows {
    /// No row yet.
    Waiting,
    /// A header with no name in it: the sheet is ignored.
    Blank,
    /// The header is no table: a workbook's sheet is skipped (018 FR-009), a
    /// CSV file stops the import. No row is kept.
    NotATable(NotATable),
    /// The header is a table's but names a column twice. The reason is made
    /// by `finish`, which knows the source's name, and no row is kept.
    Failed,
    Firearms(HeaderMap, Vec<RawImportRow>),
    Accessories(HeaderMap, Vec<RawAccessoryRow>),
    Policies(HeaderMap, Vec<RawPolicyRow>),
    StorageLocations(HeaderMap, Vec<RawStorageLocationRow>),
    /// A table of a kind the import already has one of, which is an error
    /// (006 FR-022) whose message needs only the source: its rows are not kept.
    Discarded(TableKind),
}

/// The table a header row of `kind` makes, or why it can't.
fn start(kind: TableKind, headers: &[String], source: &str) -> Result<Rows, CommandError> {
    let header_refs = || headers.iter().map(String::as_str);
    Ok(match kind {
        TableKind::Firearms => Rows::Firearms(
            HeaderMap::new(FIREARM_COLUMNS, IMPORT_ONLY_COLUMNS, header_refs(), source)?,
            Vec::new(),
        ),
        TableKind::Accessories => Rows::Accessories(
            HeaderMap::new(ACCESSORY_COLUMNS, IMPORT_ONLY_COLUMNS, header_refs(), source)?,
            Vec::new(),
        ),
        TableKind::Policies => {
            Rows::Policies(HeaderMap::new(POLICY_COLUMNS, &[], header_refs(), source)?, Vec::new())
        }
        TableKind::StorageLocations => Rows::StorageLocations(
            HeaderMap::new(STORAGE_LOCATION_COLUMNS, &[], header_refs(), source)?,
            Vec::new(),
        ),
    })
}

/// One sheet's rows turned into import rows as they arrive, batch by batch,
/// so the cells of a large table are not held beside the rows made of them
/// (008 research.md §9). The first row is the header: it decides the table
/// (006 FR-022), and each later row is mapped through it and its cells dropped.
///
/// A sheet whose header row is blank, or that has no row, is ignored
/// (`finish` gives `None`). A header that is no table, or names a column
/// twice, is an error only `finish` makes, since the error names the source
/// (the file, and the sheet of a workbook that holds several), which is known
/// only once every sheet has been read.
pub struct TableReader {
    headers: Vec<String>,
    rows: Rows,
    /// The sheet's number of the last row given, or skipped (issue #360).
    row: usize,
}

impl Default for TableReader {
    fn default() -> Self {
        Self::new()
    }
}

impl TableReader {
    pub fn new() -> Self {
        Self { headers: Vec::new(), rows: Rows::Waiting, row: 0 }
    }

    /// Issue #360: `n` rows of the sheet that hold nothing and aren't given
    /// come before the next row, which is numbered past them.
    pub fn skip(&mut self, n: usize) {
        self.row = self.row.saturating_add(n);
    }

    /// The next row of the sheet: its header, the first time.
    pub fn push_row(&mut self, cells: Vec<String>) {
        self.row = self.row.saturating_add(1);
        let row = self.row;
        match &mut self.rows {
            Rows::Waiting => {
                self.rows = if is_blank_header(&cells) {
                    Rows::Blank
                } else {
                    match recognize(&cells) {
                        Err(reason) => Rows::NotATable(reason),
                        // The error, if any, is made again by `finish`, with
                        // the real source.
                        Ok(kind) => start(kind, &cells, "").unwrap_or(Rows::Failed),
                    }
                };
                self.headers = cells;
            }
            Rows::Blank | Rows::NotATable(_) | Rows::Failed | Rows::Discarded(_) => {}
            Rows::Firearms(map, rows) => {
                rows.push(RawImportRow::from_cells(row, map.cells(&cells)))
            }
            Rows::Accessories(map, rows) => {
                rows.push(RawAccessoryRow::from_cells(row, map.cells(&cells)));
            }
            Rows::Policies(map, rows) => {
                rows.push(RawPolicyRow::from_cells(row, map.cells(&cells)));
            }
            Rows::StorageLocations(map, rows) => {
                rows.push(RawStorageLocationRow::from_cells(row, map.cells(&cells)));
            }
        }
    }

    /// Which table the header made this, once there is a header that does.
    pub fn kind(&self) -> Option<TableKind> {
        match &self.rows {
            Rows::Firearms(..) => Some(TableKind::Firearms),
            Rows::Accessories(..) => Some(TableKind::Accessories),
            Rows::Policies(..) => Some(TableKind::Policies),
            Rows::StorageLocations(..) => Some(TableKind::StorageLocations),
            Rows::Discarded(kind) => Some(*kind),
            Rows::Waiting | Rows::Blank | Rows::NotATable(_) | Rows::Failed => None,
        }
    }

    /// Why the header makes no table, once there is one that makes none.
    pub fn not_a_table(&self) -> Option<NotATable> {
        match self.rows {
            Rows::NotATable(reason) => Some(reason),
            _ => None,
        }
    }

    /// Keeps none of the rows from now on, and none so far: the import
    /// already has a table of this kind, and two are an error whatever they
    /// hold, so a workbook of many such sheets is not held in memory.
    pub fn discard_rows(&mut self) {
        if let Some(kind) = self.kind() {
            self.rows = Rows::Discarded(kind);
        }
    }

    /// Has a header with a name in it been given, so that `finish` gives a
    /// table or an error rather than `None`?
    pub fn has_header(&self) -> bool {
        !matches!(self.rows, Rows::Waiting | Rows::Blank)
    }

    /// The table, read from `file` and `sheet`; `None` for a sheet with no
    /// header; an error naming them for a header that is no table (a CSV
    /// file's: a workbook's sheet is skipped before this, 018 FR-009) or that
    /// names a column twice.
    pub fn finish(
        self,
        file: String,
        sheet: Option<String>,
    ) -> Result<Option<ReadTable>, CommandError> {
        let rows = match self.rows {
            Rows::Waiting | Rows::Blank => return Ok(None),
            Rows::NotATable(reason) => return Err(reason.stop(&source(&file, sheet.as_deref()))),
            Rows::Failed => {
                let source = source(&file, sheet.as_deref());
                return Err(
                    match recognize(&self.headers).map(|kind| start(kind, &self.headers, &source)) {
                        Ok(Err(err)) => err,
                        _ => CommandError::new("INTERNAL_ERROR", "A table's header changed."),
                    },
                );
            }
            Rows::Discarded(TableKind::Firearms) => TableRows::Firearms(Vec::new()),
            Rows::Discarded(TableKind::Accessories) => TableRows::Accessories(Vec::new()),
            Rows::Discarded(TableKind::Policies) => TableRows::Policies(Vec::new()),
            Rows::Discarded(TableKind::StorageLocations) => TableRows::StorageLocations(Vec::new()),
            Rows::Firearms(_, rows) => TableRows::Firearms(rows),
            Rows::Accessories(_, rows) => TableRows::Accessories(rows),
            Rows::Policies(_, rows) => TableRows::Policies(rows),
            Rows::StorageLocations(_, rows) => TableRows::StorageLocations(rows),
        };
        Ok(Some(ReadTable { file, sheet, rows }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i16, month: i8, day: i8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    #[test]
    fn every_accepted_written_form_reads_as_its_date() {
        // 018 US3-1, US3-2, FR-005.
        for text in [
            "2024-03-01",
            "2024-3-1",
            "2024/03/01",
            "2024.3.1",
            "1 March 2024",
            "1 Mar 2024",
            "01 Mar 2024",
            "1-Mar-2024",
            "1-March-2024",
            "1 Mar. 2024",
            "March 1, 2024",
            "Mar 1, 2024",
            "Mar 1 2024",
            "Mar. 1, 2024",
            "Mar. 1 2024",
            "1 MARCH 2024",
            "march 1, 2024",
            "  1 mar 2024  ",
        ] {
            assert_eq!(read_written_date(text), WrittenDate::Date(day(2024, 3, 1)), "{text:?}");
        }
        // Day and month as numbers: read when only one order makes a day.
        for text in ["13/04/2024", "04/13/2024", "13-04-2024", "4.13.2024"] {
            assert_eq!(read_written_date(text), WrittenDate::Date(day(2024, 4, 13)), "{text:?}");
        }
        // #197: a no-break space reads as a space, as it did under chrono.
        assert_eq!(read_written_date("1\u{a0}Mar\u{a0}2024"), WrittenDate::Date(day(2024, 3, 1)));
        assert_eq!(read_written_date("March\u{a0}1, 2024"), WrittenDate::Date(day(2024, 3, 1)));
        assert_eq!(read_written_date("1 September 2024"), WrittenDate::Date(day(2024, 9, 1)));
        assert_eq!(read_written_date("1 Sep 2024"), WrittenDate::Date(day(2024, 9, 1)));
    }

    #[test]
    fn what_no_accepted_form_reads_is_not_a_date() {
        // 018 US3-3, FR-005, FR-007; `Sept` is dropped, since the date library
        // doesn't know it (018 research.md §3).
        for text in [
            "",
            "2024-02-30",
            "31 April 2024",
            "Marchember 1, 2024",
            "March 2024",
            "45352",
            "20240301",
            "1 Sept 2024",
            "Friday, March 1, 2024",
            "2024-03-01 14:30",
            "2024-03-01T14:30:00",
            "1st March 2024",
            "1 mars 2024",
            // #197 (owner, 2026-12-03): past the date library's 9999.
            "+12024-03-01",
            "soon",
        ] {
            assert_eq!(read_written_date(text), WrittenDate::NotADate, "{text:?}");
        }
    }

    #[test]
    fn a_date_two_orders_read_differently_is_ambiguous() {
        // 018 US4-1 to US4-3, FR-006.
        for text in ["03/04/2024", "03-04-2024", "03.04.2024", "3/4/2024"] {
            assert_eq!(
                read_written_date(text),
                WrittenDate::Ambiguous(day(2024, 4, 3), day(2024, 3, 4)),
                "{text:?}"
            );
        }
        assert_eq!(read_written_date("04/04/2024"), WrittenDate::Date(day(2024, 4, 4)));
    }

    #[test]
    fn a_year_of_fewer_than_four_digits_is_never_read() {
        // 018 FR-006a.
        for text in ["3/1/24", "1-Mar-24", "24-03-01", "Mar 1, 24", "1 March 99", "13/04/24"] {
            assert_eq!(read_written_date(text), WrittenDate::ShortYear(2), "{text:?}");
        }
        for text in ["13/04/202", "1 Mar 202", "Mar 1, 202", "202-03-01"] {
            assert_eq!(read_written_date(text), WrittenDate::ShortYear(3), "{text:?}");
        }
        for text in ["1/3/4", "13/04/2", "25 March 5", "Mar 15, 2"] {
            assert_eq!(read_written_date(text), WrittenDate::ShortYear(1), "{text:?}");
        }
        assert_eq!(read_written_date("02/02/02"), WrittenDate::ShortYear(2));
        // A year below 1000 split out of a longer run of digits is no date.
        for text in ["March 2024", "March 12024", "0024-03-01"] {
            assert_eq!(read_written_date(text), WrittenDate::NotADate, "{text:?}");
        }
    }

    #[test]
    fn an_import_date_cell_becomes_yyyy_mm_dd_or_a_message_naming_its_column() {
        // 018 FR-006, FR-006a, FR-007, contracts/tauri-commands.md.
        let cell = |text: &str| Some(text.to_owned());
        assert_eq!(parse_import_date("acquisition_date", &None), Ok(None));
        assert_eq!(
            parse_import_date("acquisition_date", &cell(" Mar 1, 2024 ")),
            Ok(cell("2024-03-01"))
        );
        assert_eq!(parse_import_date("acquisition_date", &cell("soon")), Ok(cell("soon")));
        assert_eq!(
            parse_import_date("acquisition_date", &cell(" 03/04/2024 ")),
            Err("acquisition_date: 03/04/2024 could be 3 April 2024 or March 4, 2024. \
                 Write it as 2024-04-03 or 2024-03-04."
                .to_owned())
        );
        assert_eq!(
            parse_import_date("disposition_date", &cell("3/1/24")),
            Err("disposition_date: 3/1/24 has a two-digit year. \
                 Write the year in full, as in 2024-03-01."
                .to_owned())
        );
        for text in ["13/04/202", "1 Mar 202", "Mar 1, 202"] {
            assert_eq!(
                parse_import_date("acquisition_date", &cell(text)),
                Err(format!(
                    "acquisition_date: {text} has a three-digit year. \
                     Write the year in full, as in 2024-03-01."
                )),
                "{text:?}"
            );
        }
    }

    fn header(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_header_with_neither_or_both_table_columns_is_no_table() {
        // 018 FR-009, FR-011.
        let mut neither = TableReader::new();
        neither.push_row(header(&["Notes", "make"]));
        assert_eq!(neither.not_a_table(), Some(NotATable::NeitherColumn));
        assert_eq!(neither.kind(), None);
        assert!(neither.has_header());
        let mut both = TableReader::new();
        both.push_row(header(&["firearm_type", "kind", "make"]));
        assert_eq!(both.not_a_table(), Some(NotATable::Clash(0b11)));
        // A CSV file's stops the import, as before (018 FR-015).
        let err = neither.finish("t.csv".into(), None).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
        assert!(err.message.starts_with(
            "t.csv: this isn't a HoploDex firearm, accessory, policy or storage location table."
        ));
    }

    #[test]
    fn a_table_whose_header_names_a_column_twice_still_stops_and_a_blank_one_is_ignored() {
        // 018 FR-010, FR-014.
        let mut twice = TableReader::new();
        twice.push_row(header(&["make", "firearm_type", "make"]));
        assert_eq!(twice.not_a_table(), None);
        let err = twice.finish("t.xlsx".into(), Some("Firearms".into())).unwrap_err();
        assert!(err.message.contains("two \"make\" columns"), "{}", err.message);
        let mut blank = TableReader::new();
        blank.push_row(header(&["", " "]));
        assert_eq!(blank.not_a_table(), None);
        assert!(blank.finish("t.xlsx".into(), None).unwrap().is_none());
    }

    const TRIGGERS: [&str; 6] = ["=", "+", "-", "@", "\t", "\r"];

    #[test]
    fn a_cell_starting_with_each_trigger_character_gets_a_leading_apostrophe() {
        for trigger in TRIGGERS {
            let cell = format!("{trigger}SUM(A1)");
            assert_eq!(protect_csv_cell(&cell), format!("'{cell}"), "{trigger:?}");
        }
    }

    #[test]
    fn a_trigger_after_a_semicolon_gets_an_apostrophe_too() {
        for trigger in TRIGGERS {
            assert_eq!(
                protect_csv_cell(&format!("x;{trigger}1+1;{trigger}")),
                format!("x;'{trigger}1+1;'{trigger}"),
                "{trigger:?}"
            );
        }
        assert_eq!(protect_csv_cell("=a;=b;;=c"), "'=a;'=b;;'=c");
    }

    #[test]
    fn a_trigger_after_a_line_break_or_behind_a_quote_gets_an_apostrophe_too() {
        for trigger in TRIGGERS {
            for before in ["x\n", "x\r", "x;", ""] {
                let cell = format!("{before}\"{trigger}1");
                assert_eq!(protect_csv_cell(&cell), format!("{before}'\"{trigger}1"), "{cell:?}");
            }
            assert_eq!(
                protect_csv_cell(&format!("x\n{trigger}1")),
                format!("x\n'{trigger}1"),
                "{trigger:?}"
            );
        }
        assert_eq!(protect_csv_cell("- one\r\n- two"), "'- one\r\n'- two");
    }

    #[test]
    fn other_cells_are_written_as_they_are() {
        for cell in [
            "",
            "plain",
            "a=b",
            "x-1",
            "'quoted",
            "'",
            "1-2",
            " =lead",
            "a; =b",
            "a;b",
            "a;'b;",
            "a\n =b",
            "a\nb",
            "\"quoted\"",
            "a\"=b",
            "a;\"b",
        ] {
            assert_eq!(protect_csv_cell(cell), cell, "{cell:?}");
        }
    }

    #[test]
    fn reading_removes_one_apostrophe_only_where_the_guard_goes() {
        for trigger in TRIGGERS {
            assert_eq!(unprotect_csv_cell(&format!("'{trigger}x")), format!("{trigger}x"));
            assert_eq!(unprotect_csv_cell(&format!("''{trigger}x")), format!("'{trigger}x"));
            assert_eq!(unprotect_csv_cell(&format!("a;'{trigger}x")), format!("a;{trigger}x"));
        }
        for cell in ["'quoted", "'", "''", "plain", "", "'a=b", "a;'b", "a='=b", "a; '=b", "a\"'=b"]
        {
            assert_eq!(unprotect_csv_cell(cell), cell, "{cell:?}");
        }
    }

    #[test]
    fn every_cell_survives_protect_then_unprotect() {
        // Every text of up to five of the characters the guard looks at, and
        // one it doesn't.
        let alphabet = ["=", "+", "-", "@", "\t", "\r", "\n", "'", "\"", ";", "x"];
        let mut cells = vec![String::new()];
        let mut from = 0;
        for _ in 0..5 {
            let to = cells.len();
            for at in from..to {
                for next in alphabet {
                    cells.push(format!("{}{next}", cells[at]));
                }
            }
            from = to;
        }
        for cell in &cells {
            assert_eq!(unprotect_csv_cell(&protect_csv_cell(cell)), cell.as_str(), "{cell:?}");
        }
    }

    /// 016 FR-007: exactly one of the three telling columns makes a table.
    #[test]
    fn each_table_is_recognized_by_its_one_telling_column() {
        for (names, kind) in [
            (&["make", "firearm_type"][..], TableKind::Firearms),
            (&["make", "Kind"][..], TableKind::Accessories),
            (&["name", " POLICY_NUMBER "][..], TableKind::Policies),
        ] {
            assert_eq!(recognize(&header(names)).unwrap(), kind, "{names:?}");
        }
    }

    /// 016 US4-6: a header with two telling columns, or none, is no table.
    #[test]
    fn a_header_with_two_telling_columns_or_none_is_no_table() {
        for (names, message) in [
            (
                &["policy_number", "Firearm_Type"][..],
                "t.csv has both firearm_type and policy_number; a table has only one of them.",
            ),
            (
                &["policy_number", "kind"][..],
                "t.csv has both kind and policy_number; a table has only one of them.",
            ),
            (
                &["kind", "firearm_type"][..],
                "t.csv has both firearm_type and kind; a table has only one of them.",
            ),
            (
                &["firearm_type", "kind", "policy_number"][..],
                "t.csv has firearm_type, kind and policy_number; a table has only one of them.",
            ),
            (
                &["make", "model"][..],
                "t.csv: this isn't a HoploDex firearm, accessory, policy or storage location \
                 table. Its header needs a firearm_type, a kind, a policy_number or a \
                 storage_location_name column.",
            ),
        ] {
            let mut reader = TableReader::new();
            reader.push_row(header(names));
            let err = reader.finish("t.csv".into(), None).unwrap_err();
            assert_eq!(err.message, message, "{names:?}");
        }
    }

    #[test]
    fn a_policy_table_reads_its_cells_by_header() {
        let mut reader = TableReader::new();
        reader.push_row(header(&["Notes", "policy_number", "name", "unknown"]));
        reader.push_row(header(&["  a note ", "P-1", "Home", "x"]));
        let table = reader.finish("t.csv".into(), None).unwrap().unwrap();
        let TableRows::Policies(rows) = table.rows else { panic!("not the policy table") };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name.as_deref(), Some("Home"));
        assert_eq!(rows[0].policy_number.as_deref(), Some("P-1"));
        assert_eq!(rows[0].notes.as_deref(), Some("a note"));
        assert_eq!(rows[0].insurance_company, None);
    }

    #[test]
    fn the_csv_file_holds_the_protected_text_and_reading_returns_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.csv");
        let rows =
            vec![["=1+1".to_owned(), "\tTab".to_owned(), "\rCR".to_owned(), "ok".to_owned()]];
        write_csv_table(
            std::fs::File::create(&path).unwrap(),
            &["a", "b", "c", "d"],
            rows.into_iter(),
        )
        .unwrap();

        let raw = std::fs::read_to_string(&path).unwrap();
        assert_eq!(raw, "\"a\",\"b\",\"c\",\"d\"\n\"'=1+1\",\"'\tTab\",\"'\rCR\",\"ok\"\n");

        let mut reader = csv::Reader::from_path(&path).unwrap();
        let record = reader.records().next().unwrap().unwrap();
        let read: Vec<_> = record.iter().map(unprotect_csv_cell).collect();
        assert_eq!(read, ["=1+1", "\tTab", "\rCR", "ok"]);
    }

    #[test]
    fn a_full_disk_while_writing_a_csv_row_is_disk_full() {
        struct FullDisk;
        impl std::io::Write for FullDisk {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        // Larger than the CSV writer's buffer, so writing the row itself fails.
        let row = ["x".repeat(64 * 1024)];
        let after_row = std::iter::from_fn(|| panic!("writing the first row should have failed"));
        let err =
            write_csv_table(FullDisk, &["a"], std::iter::once(row).chain(after_row)).unwrap_err();
        assert_eq!(err.code, "DISK_FULL", "{}", err.message);
    }
}
