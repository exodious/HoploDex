use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, Transaction, named_params};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

use crate::commands::CommandError;
use crate::commands::accessories::ops as accessory_ops;
use crate::commands::documents::ops::IdlePause;
use crate::commands::firearms::{DisposeWith, Disposition, ListFirearmsInput, ops as firearm_ops};
use crate::commands::insurance::ops as insurance_ops;
use crate::commands::mounts::ops as mount_ops;
use crate::models::accessory::{AccessoryInput, validate_accessory_input};
use crate::models::database::OperationKind;
use crate::models::firearm::{
    AcquisitionType, Condition, DispositionType, FirearmInput, FirearmStatus, Origin,
    validate_firearm_input,
};
use crate::models::insurance_policy::{InsurancePolicyInput, validate_insurance_policy_input};
use crate::models::record::{DocumentOwner, MountedEntry, RecordLabel, RecordRef};
use crate::models::storage_location::{
    StorageLocationInput, check_name as check_location_name, validate_storage_location_input,
};
use crate::services::attachments::safe_basename;
use crate::services::cartridges::{CaliberSource, derive_caliber};
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::consent::{Consent, ConsentAnswer, ConsentRequest};
use crate::services::disk_space;
use crate::services::entry_text::{EntryField, check_entry_text};
use crate::services::import_matching::RecordIdOwner;
use crate::services::import_reader::limits::{ImportLimit, MAX_MOUNTED_ENTRIES};
use crate::services::import_reader::read_files;
use crate::services::import_template::{self, TemplateLists};
use crate::services::mounts::{self, MountGraph};
use crate::services::record_id;
use crate::services::sandbox::{Need, Reach};
use crate::services::spreadsheet::{
    self, AccessoryExportRow, FirearmExportRow, PolicyExportRow, RawAccessoryRow, RawImportRow,
    RawPolicyRow, RawStorageLocationRow, ReadTable, SpreadsheetFormat, StorageLocationExportRow,
    TableKind, TableRows, dollars_to_string, parse_import_date, parse_scaled_decimal,
    parse_whole_dollars, scaled_to_string, write_accessory_csv, write_firearm_csv,
    write_policy_csv, write_storage_location_csv, write_workbook,
};
use crate::services::storage_locations;
use crate::services::suggestions::{FieldVocabulary, SheetSpellings, snap_for_import};
use crate::session::grants::PickKind;
use crate::session::operations::{OperationGuard, Operations};
use crate::session::scoped::ScopedSession;
use crate::session::{Session, SessionId};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub spreadsheet_path: PathBuf,
    /// 006 FR-020: the second CSV file. `None` for a
    /// workbook (its second sheet is in `spreadsheet_path`) and when the
    /// export holds no accessory.
    pub accessory_spreadsheet_path: Option<PathBuf>,
    /// 016 FR-001: the policy CSV file. `None` for a workbook (its "Policies"
    /// sheet is in `spreadsheet_path`) and when the export holds no policy.
    pub policy_spreadsheet_path: Option<PathBuf>,
    /// 029 FR-012: the storage locations CSV file. `None` for a workbook (its
    /// "Storage locations" sheet is in `spreadsheet_path`) and when the export
    /// holds no location.
    pub storage_location_spreadsheet_path: Option<PathBuf>,
    pub photos_folder_path: PathBuf,
    pub exported_firearm_count: usize,
    pub exported_accessory_count: usize,
    pub exported_policy_count: usize,
    pub exported_storage_location_count: usize,
    /// Firearm and accessory photos together.
    pub exported_photo_count: usize,
    pub documents_folder_path: PathBuf,
    /// 025 FR-008: firearm, accessory and policy documents together.
    pub exported_document_count: usize,
}

/// What `save_import_template` wrote (015 contracts/tauri-commands.md): the
/// workbook, or the firearm, accessory and policy CSV files (016 FR-001),
/// under the names used.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportTemplateResult {
    pub spreadsheet_path: PathBuf,
    /// `None` for a workbook, which holds every sheet.
    pub accessory_spreadsheet_path: Option<PathBuf>,
    /// `None` for a workbook (016 FR-001).
    pub policy_spreadsheet_path: Option<PathBuf>,
    /// `None` for a workbook (029 FR-012).
    pub storage_location_spreadsheet_path: Option<PathBuf>,
}

/// The records an export writes (006 FR-020, 016 FR-003): `ops::export_records`.
#[derive(Debug, Clone, Default)]
pub struct ExportRecords {
    pub firearm_ids: Vec<i64>,
    pub accessory_ids: Vec<i64>,
    pub policy_ids: Vec<i64>,
    /// 029 FR-012: every location for the whole collection; for a filtered
    /// export, those its records and policies name.
    pub storage_location_ids: Vec<i64>,
}

/// What a confirmation counted: its listing, and the identifier each of its
/// ids held then, for firearms, accessories and policies in turn.
#[derive(Debug)]
pub struct ConfirmedExport {
    records: ExportRecords,
    uids: [HashMap<i64, String>; 3],
}

/// `get_export_scope`'s output: what the export dialog counts and discloses.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportScope {
    pub firearm_count: usize,
    pub accessory_count: usize,
    /// 016 FR-005: the policies the export holds, which the dialog names.
    pub policy_count: usize,
    /// 005 FR-020's disclosure: some exported firearm has a classification.
    pub includes_registration: bool,
    /// 006 FR-021's disclosure: the export holds an accessory.
    pub includes_accessories: bool,
    /// 029 FR-013's disclosure: the export holds a storage location, with its
    /// name and notes.
    pub includes_storage_locations: bool,
}

/// Which table a row, and so a report entry, belongs to (006 FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportTable {
    Firearms,
    Accessories,
    /// 016 FR-007, FR-013.
    Policies,
    /// 029 FR-012.
    StorageLocations,
}

impl ImportTable {
    /// The table as a message names it ("also used by Accessories, row 3").
    fn heading(self) -> &'static str {
        match self {
            Self::Firearms => "Firearms",
            Self::Accessories => "Accessories",
            Self::Policies => "Policies",
            Self::StorageLocations => "Storage locations",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowError {
    pub table: ImportTable,
    /// The row's number in its sheet, as a spreadsheet tool shows it, the
    /// header's row counted (issue #360).
    pub row: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportConflict {
    pub conflict_id: String,
    pub table: ImportTable,
    pub row: usize,
    /// The firearm or accessory the row matched, by its identifier or, for a
    /// firearm row, by make, model and serial number. `None` for a policy row
    /// (016 FR-009), which `policy` names.
    pub existing_record: Option<RecordRef>,
    /// Whether "create a duplicate" may be offered: false where 001 FR-032 would
    /// block the resulting record (001 FR-026). Always true for an accessory,
    /// and always false for a policy (016 FR-010).
    pub duplicate_allowed: bool,
    /// The row's policy, for a policy row (016 FR-013); `None` otherwise.
    /// `make` and `model` are empty for a policy row.
    pub policy: Option<PolicyConflictLabel>,
    pub make: String,
    pub model: String,
    pub serial_number: Option<String>,
    /// An accessory row's kind name; `None` for a firearm.
    pub kind_name: Option<String>,
    /// Issue #56: when the row would dispose of an active record that has
    /// records mounted on it, everything below that record, as the dispose
    /// dialog lists it, so replacing it can ask which go with it. Empty
    /// otherwise.
    pub mounted: Vec<MountedEntry>,
}

/// A matching policy row as the report names it (016 FR-013): the row's own
/// values.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PolicyConflictLabel {
    pub name: String,
    pub insurance_company: String,
    pub policy_number: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub session_id: String,
    /// Every table's rows.
    pub imported_count: usize,
    /// The accessory rows among `imported_count`.
    pub imported_accessory_count: usize,
    /// The policy rows among `imported_count` (016 FR-013).
    pub imported_policy_count: usize,
    /// 029 FR-012: the storage locations the import created, by its Storage
    /// locations table or by a name another row used. Not in `imported_count`.
    pub imported_storage_location_count: usize,
    pub updated_count: usize,
    pub skipped_count: usize,
    pub row_errors: Vec<RowError>,
    pub conflicts: Vec<ImportConflict>,
    /// 002 FR-009: rows whose original marks
    /// match another active firearm's, imported anyway (002 US4-6); and
    /// 006 FR-023: mounts that couldn't be made.
    /// Disjoint from `row_errors` — a row appears here only when it did not
    /// fail.
    pub warnings: Vec<RowError>,
    /// 004 FR-025: rows whose blank caliber was
    /// filled in from the cartridge. Imported and conflict rows only, never
    /// failed ones.
    pub derived_calibers: Vec<DerivedCaliberReport>,
    /// 004 FR-026, SC-007: every value the import changed to a spelling already
    /// in use. Imported and conflict rows only.
    pub snapped_values: Vec<SnappedValue>,
    /// 018 FR-009, FR-011: each workbook sheet that is no table, in the order
    /// the files hold them. Nothing on them was read as a record.
    pub skipped_sheets: Vec<SkippedSheet>,
}

/// A workbook's sheet the import skipped, and why (018 FR-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedSheet {
    pub file: String,
    pub sheet: String,
    pub message: String,
}

/// A caliber worked out from the row's cartridge (004 FR-025).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DerivedCaliberReport {
    pub table: ImportTable,
    pub row: usize,
    /// As recorded (after snapping).
    pub cartridge: String,
    /// As recorded.
    pub caliber: String,
    pub source: CaliberSource,
}

/// A value changed to the spelling in use (004 FR-026).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnappedValue {
    pub table: ImportTable,
    pub row: usize,
    pub field: EntryField,
    /// As in the sheet, trimmed.
    pub sheet_value: String,
    pub recorded_value: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictResolution {
    pub conflict_id: String,
    pub action: String,
    /// Issue #56: for an `overwrite` that disposes of the record, the
    /// records of its `mounted` list to dispose of with it, taking the row's
    /// type, recipient and date and no price. The rest are kept (006 FR-014).
    #[serde(default)]
    pub with_mounted: Vec<RecordRef>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveResult {
    pub resolved_count: usize,
    /// Conflicts the chosen action could not be applied to (a duplicate
    /// 001 FR-032 forbids, an overwrite that fails validation). They stay open
    /// in the import session, so a different action can still be chosen.
    pub unresolved: Vec<RowError>,
    /// 002 FR-009: as `ImportResult::warnings`,
    /// for rows saved by an `overwrite` or `duplicate` resolution, and the
    /// mounts those could not make (006 FR-023).
    pub warnings: Vec<RowError>,
    /// 038 FR-010: earlier warnings that a mount made again no longer gives.
    pub replaced_warnings: Vec<RowError>,
}

/// One file of an import: a CSV file or a workbook (006 FR-022).
#[derive(Debug, Clone)]
pub struct ImportFile {
    pub file_path: PathBuf,
    pub format: SpreadsheetFormat,
}

/// The row as it would be saved, for whichever table it is in.
enum PendingInput {
    Firearm(Box<FirearmInput>),
    Accessory(Box<AccessoryInput>),
    /// 016 FR-010.
    Policy(Box<InsurancePolicyInput>),
}

impl PendingInput {
    /// The row's disposition, when it marks the record disposed and has the
    /// type, recipient and date a disposed record needs. A row without them
    /// fails its own save.
    fn disposition(&self) -> Option<Disposition<'_>> {
        let (status, disposition_type, recipient, date) = match self {
            PendingInput::Firearm(input) => (
                input.status,
                input.disposition_type,
                &input.disposition_recipient,
                &input.disposition_date,
            ),
            PendingInput::Accessory(input) => (
                input.status,
                input.disposition_type,
                &input.disposition_recipient,
                &input.disposition_date,
            ),
            // A policy is never disposed of.
            PendingInput::Policy(_) => return None,
        };
        if status != FirearmStatus::Disposed {
            return None;
        }
        Some(Disposition {
            disposition_type: disposition_type?,
            recipient: recipient.as_deref()?,
            date: date.as_deref()?,
        })
    }
}

/// What a row became or matched: a firearm or accessory, or a policy
/// (016 research.md §8), which is not a `RecordRef` since it is never
/// mounted, photographed or given documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Record(RecordRef),
    Policy(i64),
}

struct PendingConflict {
    conflict_id: String,
    table: ImportTable,
    row: usize,
    existing: Target,
    /// The record identifier of `existing` when the conflict was found. An
    /// overwrite or duplicate applies only while `existing` still has it:
    /// a different record under the same row id is not what the row
    /// matched (issue #64).
    existing_uid: String,
    new_input: PendingInput,
    /// 029 FR-012: the location names the row gives, made when it overwrites
    /// or is added as a duplicate.
    locations: Vec<String>,
    /// The row's `mounted_on` cell, applied when the row overwrites or is
    /// added as a duplicate (006 research.md §18).
    mounted_on: Option<String>,
}

/// One import's unresolved state between `import_collection` and
/// `resolve_import_conflicts`.
struct ImportSession {
    pending: Vec<PendingConflict>,
    /// What a mount can name a row of this import by (006 research.md §18,
    /// 038 research.md §4).
    outcomes: Outcomes,
}

/// What the rows of one import can be named by as the host of a mount.
#[derive(Default)]
struct Outcomes {
    /// 006 research.md §18: for the rows that conflicted, each one's
    /// identifier to the existing record it matched.
    by_uid: HashMap<String, RecordRef>,
    /// 038 FR-001, FR-002: every labelled firearm and accessory row, by its
    /// label as `label_key` makes it, in the order the rows are saved.
    labels: HashMap<String, Vec<LabelRow>>,
    /// 038 FR-006: the mounts made by label, to make again if the label comes
    /// to name a duplicate.
    label_mounts: Vec<LabelMount>,
}

/// A row of an import with a `label` (038 research.md §4).
struct LabelRow {
    table: ImportTable,
    row: usize,
    /// The record the row created or matched; `None` when the row failed.
    record: Option<RecordRef>,
}

/// A mount by label as the import left it (038 research.md §4).
struct LabelMount {
    table: ImportTable,
    row: usize,
    record: RecordRef,
    uid: String,
    cell: String,
    location_cell: Option<String>,
    left_on: Option<RecordRef>,
    warning: Option<String>,
}

/// A label as rows are matched by it: surrounding spaces and A to Z letter case
/// ignored, as a policy's name is (038 research.md §3; 016 research.md §5).
fn label_key(label: &str) -> String {
    label.trim().to_ascii_lowercase()
}

/// Holds each in-progress import's matched-but-unresolved rows between the
/// initial `import_collection` call and the follow-up
/// `resolve_import_conflicts` call.
///
/// One store belongs to one open of one database
/// ([`OpenDatabase::imports`](crate::session::OpenDatabase::imports)), never
/// to the app: what it holds is that file's plaintext and record ids, and
/// applying it to another database, or to the same one after a lock, would
/// write it where it was not read from. So whatever drops the open drops
/// its imports, and a session id means nothing to any other open (issue
/// #64). It holds at most [`MAX_HELD_IMPORTS`] imports.
#[derive(Default)]
pub struct ImportSessionStore {
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    /// The number the next kept import takes: the oldest has the lowest.
    next: u64,
    sessions: HashMap<String, (u64, ImportSession)>,
}

/// The most imports a store holds. The dialog has one at a time, so an
/// import past this is one abandoned, and the oldest goes.
pub const MAX_HELD_IMPORTS: usize = 3;

impl ImportSessionStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many imports wait to be resolved.
    pub fn len(&self) -> usize {
        self.held().sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().expect("import session mutex poisoned")
    }

    /// Keeps `import` under `session_id`, newest, dropping the oldest ones
    /// past [`MAX_HELD_IMPORTS`].
    fn keep(&self, session_id: &str, import: ImportSession) {
        let mut held = self.held();
        held.next += 1;
        let number = held.next;
        held.sessions.insert(session_id.to_string(), (number, import));
        while held.sessions.len() > MAX_HELD_IMPORTS {
            let oldest = held
                .sessions
                .iter()
                .min_by_key(|(_, (number, _))| *number)
                .map(|(id, _)| id.clone())
                .expect("the store is not empty");
            held.sessions.remove(&oldest);
        }
    }

    /// Takes the import out, if this store holds it.
    fn take(&self, session_id: &str) -> Option<ImportSession> {
        self.held().sessions.remove(session_id).map(|(_, import)| import)
    }
}

/// Pure, `Connection`-based business logic — mirrors `commands::firearms::ops`
/// (constitution: no mocks, integration tests call these directly against a
/// real temporary SQLCipher database).
pub mod ops {
    use super::*;

    fn all_ids(conn: &Connection, table: &str) -> Result<Vec<i64>, CommandError> {
        let mut stmt = conn
            .prepare(&format!("SELECT id FROM {table} ORDER BY id"))
            .map_err(CommandError::from_db)?;
        let rows = stmt.query_map([], |row| row.get(0)).map_err(CommandError::from_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)
    }

    /// Every firearm id, active or disposed.
    pub fn all_firearm_ids(conn: &Connection) -> Result<Vec<i64>, CommandError> {
        all_ids(conn, "firearms")
    }

    /// The records an export writes (006 FR-020). `"all"` is a full backup:
    /// every firearm and every accessory, active or disposed, unlike
    /// `list_firearms`'s default of active only. `"filtered"` is the
    /// firearms `filter` matches on the collection page and everything
    /// mounted on them at any depth, firearms and accessories alike, from
    /// one load of the mount graph; nothing else is exported, whatever it
    /// is mounted on.
    pub fn export_records(
        conn: &Connection,
        scope: &str,
        filter: Option<&ListFirearmsInput>,
    ) -> Result<ExportRecords, CommandError> {
        if scope != "filtered" {
            return Ok(ExportRecords {
                firearm_ids: all_ids(conn, "firearms")?,
                accessory_ids: all_ids(conn, "accessories")?,
                policy_ids: all_ids(conn, "insurance_policies")?,
                storage_location_ids: all_ids(conn, "storage_locations")?,
            });
        }
        let default = ListFirearmsInput::default();
        let listing = firearm_ops::list_firearms(conn, filter.unwrap_or(&default))?;
        let matched: Vec<i64> =
            listing.groups.into_iter().flat_map(|g| g.firearms).map(|f| f.id).collect();

        let graph = MountGraph::load(conn)?;
        let mut known: HashSet<i64> = matched.iter().copied().collect();
        let mut mounted_firearms = Vec::new();
        let mut accessory_ids = Vec::new();
        let mut known_accessories = HashSet::new();
        for id in &matched {
            for (record, _, _) in graph.below(RecordRef::Firearm(*id)) {
                match record {
                    RecordRef::Firearm(id) if known.insert(id) => mounted_firearms.push(id),
                    RecordRef::Accessory(id) if known_accessories.insert(id) => {
                        accessory_ids.push(id)
                    }
                    _ => {}
                }
            }
        }
        mounted_firearms.sort_unstable();
        accessory_ids.sort_unstable();
        let mut firearm_ids = matched;
        firearm_ids.extend(mounted_firearms);
        let policy_ids = filtered_policy_ids(conn, &firearm_ids, &accessory_ids)?;
        let storage_location_ids =
            filtered_location_ids(conn, &firearm_ids, &accessory_ids, &policy_ids)?;
        Ok(ExportRecords { firearm_ids, accessory_ids, policy_ids, storage_location_ids })
    }

    /// 029 FR-012: a filtered export's locations are the ones its firearms,
    /// accessories and policies name.
    fn filtered_location_ids(
        conn: &Connection,
        firearm_ids: &[i64],
        accessory_ids: &[i64],
        policy_ids: &[i64],
    ) -> Result<Vec<i64>, CommandError> {
        let mut stmt = conn
            .prepare(
                "SELECT id FROM storage_locations
                 WHERE id IN (SELECT storage_location_id FROM firearms
                              WHERE id IN (SELECT value FROM json_each(:firearms)))
                    OR id IN (SELECT storage_location_id FROM accessories
                              WHERE id IN (SELECT value FROM json_each(:accessories)))
                    OR id IN (SELECT storage_location_id FROM insurance_policy_storage_locations
                              WHERE policy_id IN (SELECT value FROM json_each(:policies)))
                 ORDER BY id",
            )
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(
                named_params! {
                    ":firearms": json_ids(firearm_ids),
                    ":accessories": json_ids(accessory_ids),
                    ":policies": json_ids(policy_ids),
                },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)
    }

    /// 016 FR-003 (016 research.md §3): a filtered export's policies are the ones
    /// its firearms and accessories name, and every blanket policy, which
    /// covers every unscheduled item while it is in force.
    fn filtered_policy_ids(
        conn: &Connection,
        firearm_ids: &[i64],
        accessory_ids: &[i64],
    ) -> Result<Vec<i64>, CommandError> {
        let mut stmt = conn
            .prepare(
                "SELECT id FROM insurance_policies
                 WHERE blanket_coverage_limit IS NOT NULL
                    OR id IN (SELECT insurance_policy_id FROM firearms
                              WHERE id IN (SELECT value FROM json_each(:firearms)))
                    OR id IN (SELECT insurance_policy_id FROM accessories
                              WHERE id IN (SELECT value FROM json_each(:accessories)))
                 ORDER BY id",
            )
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(
                named_params! {
                    ":firearms": json_ids(firearm_ids),
                    ":accessories": json_ids(accessory_ids),
                },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)
    }

    /// What `export_collection` would write for this scope and filter, and
    /// what the export dialog must disclose about it (006 FR-020, FR-021).
    pub fn get_export_scope(
        conn: &Connection,
        scope: &str,
        filter: Option<&ListFirearmsInput>,
    ) -> Result<ExportScope, CommandError> {
        let records = export_records(conn, scope, filter)?;
        let includes_registration: bool = conn
            .query_row(
                "SELECT EXISTS (
                    SELECT 1 FROM firearms
                    WHERE registration_class_id IS NOT NULL
                      AND id IN (SELECT value FROM json_each(:ids)))",
                named_params! { ":ids": json_ids(&records.firearm_ids) },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        Ok(ExportScope {
            firearm_count: records.firearm_ids.len(),
            accessory_count: records.accessory_ids.len(),
            policy_count: records.policy_ids.len(),
            includes_registration,
            includes_accessories: !records.accessory_ids.is_empty(),
            includes_storage_locations: !records.storage_location_ids.is_empty(),
        })
    }

    fn json_ids(ids: &[i64]) -> String {
        serde_json::to_string(ids).expect("integers serialize")
    }

    /// `id` to `name` for a lookup table, read once for the whole export.
    fn names(conn: &Connection, table: &str) -> Result<HashMap<i64, String>, CommandError> {
        let mut stmt = conn
            .prepare(&format!("SELECT id, name FROM {table}"))
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<HashMap<_, _>, _>>().map_err(CommandError::from_db)
    }

    /// The identifier each of `ids` holds in `table`; an id with no record
    /// is left out.
    fn uids_by_id(
        conn: &Connection,
        table: &str,
        ids: &[i64],
    ) -> Result<HashMap<i64, String>, CommandError> {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, uid FROM {table} WHERE id IN (SELECT value FROM json_each(:ids))"
            ))
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(named_params! { ":ids": json_ids(ids) }, |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<HashMap<_, _>, _>>().map_err(CommandError::from_db)
    }

    /// The identifiers `records`' ids hold, as [`ConfirmedExport`] keeps them.
    fn listed_uids(
        conn: &Connection,
        records: &ExportRecords,
    ) -> Result<[HashMap<i64, String>; 3], CommandError> {
        Ok([
            uids_by_id(conn, "firearms", &records.firearm_ids)?,
            uids_by_id(conn, "accessories", &records.accessory_ids)?,
            uids_by_id(conn, "insurance_policies", &records.policy_ids)?,
        ])
    }

    /// The identifiers of `records`, one query per table.
    fn uids_of(
        conn: &Connection,
        records: &[RecordRef],
    ) -> Result<HashMap<RecordRef, String>, CommandError> {
        let mut found = HashMap::new();
        for firearms in [true, false] {
            let ids: Vec<i64> = records
                .iter()
                .filter(|r| matches!(r, RecordRef::Firearm(_)) == firearms)
                .map(RecordRef::id)
                .collect();
            if ids.is_empty() {
                continue;
            }
            let table = if firearms { "firearms" } else { "accessories" };
            for (id, uid) in uids_by_id(conn, table, &ids)? {
                let record =
                    if firearms { RecordRef::Firearm(id) } else { RecordRef::Accessory(id) };
                found.insert(record, uid);
            }
        }
        Ok(found)
    }

    /// The records with a photo, so only those are asked for theirs.
    fn records_with_photos(conn: &Connection) -> Result<HashSet<RecordRef>, CommandError> {
        let mut stmt = conn
            .prepare("SELECT DISTINCT firearm_id, accessory_id FROM photos")
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(match (row.get::<_, Option<i64>>(0)?, row.get::<_, Option<i64>>(1)?) {
                    (Some(id), _) => Some(RecordRef::Firearm(id)),
                    (None, Some(id)) => Some(RecordRef::Accessory(id)),
                    _ => None,
                })
            })
            .map_err(CommandError::from_db)?;
        let mut owners = HashSet::new();
        for row in rows {
            owners.extend(row.map_err(CommandError::from_db)?);
        }
        Ok(owners)
    }

    pub fn export_collection(
        conn: &Connection,
        destination_folder: &Path,
        base_name: &str,
        format: SpreadsheetFormat,
        records: &ExportRecords,
        on_progress: &mut dyn FnMut(usize, usize),
        reach: &Reach,
    ) -> Result<ExportResult, CommandError> {
        let never = || false;
        export_collection_stoppable(
            conn,
            destination_folder,
            base_name,
            format,
            records,
            on_progress,
            &never,
            reach,
        )
    }

    /// [`export_collection`], checking `is_canceled` between rows. An
    /// export that stops or fails removes what it made and nothing else; a
    /// stop fails with `OPERATION_STOPPED` (003 FR-037).
    ///
    /// Each export owns its outputs (issue #74): `base_name` is used as it
    /// stands when nothing in `destination_folder` already has that name,
    /// and `{base_name}-2`, `-3`, ... otherwise, so an earlier export's
    /// spreadsheet and photos folder are never overwritten, reused or
    /// cleared. The names actually used are in the result.
    ///
    /// Inside a Flatpak a destination folder out of reach (or read only) is
    /// refused with `LOCATION_OUT_OF_REACH` first, before any output or scratch
    /// file is made (011 FR-004, 011 SC-003).
    // One more than clippy likes: the reach joins the arguments every caller already
    // passes, and grouping them would only move them into a struct.
    #[allow(clippy::too_many_arguments)]
    pub fn export_collection_stoppable(
        conn: &Connection,
        destination_folder: &Path,
        base_name: &str,
        format: SpreadsheetFormat,
        records: &ExportRecords,
        on_progress: &mut dyn FnMut(usize, usize),
        is_canceled: &dyn Fn() -> bool,
        reach: &Reach,
    ) -> Result<ExportResult, CommandError> {
        log::debug!("exporting as {format:?} to {}", crate::logging::place(destination_folder));
        let destination_folder = reach.check(destination_folder, Need::WriteFolder)?;
        let destination_folder = destination_folder.as_path();
        let mut tables = Vec::new();
        if !records.accessory_ids.is_empty() {
            tables.push(TableKind::Accessories);
        }
        if !records.policy_ids.is_empty() {
            tables.push(TableKind::Policies);
        }
        if !records.storage_location_ids.is_empty() {
            tables.push(TableKind::StorageLocations);
        }
        let mut reserved = ExportFiles::reserve(destination_folder, base_name, format, &tables)?;
        let exported = export_rows(conn, &reserved, records, on_progress, is_canceled)
            // A disk that fills while the rows are written names the folder.
            .map_err(|e| e.located_at(destination_folder));
        match &exported {
            // A table's file was reserved for a table the export did not
            // need after all (an id with no record).
            Ok(result) => {
                if result.accessory_spreadsheet_path.is_none() {
                    reserved.discard_sibling(TableKind::Accessories);
                }
                if result.policy_spreadsheet_path.is_none() {
                    reserved.discard_sibling(TableKind::Policies);
                }
                if result.storage_location_spreadsheet_path.is_none() {
                    reserved.discard_sibling(TableKind::StorageLocations);
                }
            }
            Err(_) => reserved.discard(),
        }
        exported
    }

    /// The name a blank import spreadsheet is saved under, before `-2`, `-3`,
    /// … (015 FR-007).
    pub const TEMPLATE_BASE_NAME: &str = "hoplodex-import-template";

    /// Saves a blank import spreadsheet in `folder` (015 FR-002 to FR-007): the
    /// workbook, or the firearm, accessory and policy CSV files (016 FR-001). It reads the open
    /// database's fixed lists for the notes and no record (015 FR-004), and
    /// asks nothing before a network folder, since nothing of the collection
    /// is in it (015 FR-008). Each file is created new under the first free
    /// name; a save that fails removes what it made and nothing else.
    pub fn save_import_template(
        conn: &Connection,
        folder: &Path,
        format: SpreadsheetFormat,
        reach: &Reach,
    ) -> Result<ImportTemplateResult, CommandError> {
        log::debug!(
            "saving a blank import spreadsheet as {format:?} to {}",
            crate::logging::place(folder)
        );
        let folder = reach.check(folder, Need::WriteFolder)?;
        let lists = TemplateLists::read(conn)?;
        let files = reserve_template(&folder, format)?;
        let written = match &files[..] {
            [(workbook, _)] => import_template::write_workbook(workbook, &lists),
            [(firearms, _), (accessories, _), (policies, _), (locations, _)] => {
                import_template::write_csv(firearms, accessories, policies, locations)
            }
            _ => Err(CommandError::new("INTERNAL_ERROR", "The template's files weren't made.")),
        };
        let paths: Vec<PathBuf> = files.into_iter().map(|(_, path)| path).collect();
        if let Err(e) = written {
            for path in &paths {
                let _ = std::fs::remove_file(path);
            }
            // A disk that fills while the files are written names the folder.
            return Err(e.located_at(&folder));
        }
        Ok(ImportTemplateResult {
            spreadsheet_path: paths[0].clone(),
            accessory_spreadsheet_path: paths.get(1).cloned(),
            policy_spreadsheet_path: paths.get(2).cloned(),
            storage_location_spreadsheet_path: paths.get(3).cloned(),
        })
    }

    /// The template's files, each created new (`create_new`), under the first
    /// of `hoplodex-import-template`, `-2`, `-3`, … whose files are all free
    /// (015 research.md §3). A name only partly free has the files made for it
    /// removed before the next is tried, so nothing already there is touched.
    fn reserve_template(
        folder: &Path,
        format: SpreadsheetFormat,
    ) -> Result<Vec<(std::fs::File, PathBuf)>, CommandError> {
        let suffixes: &[&str] = match format {
            SpreadsheetFormat::Xlsx => &[".xlsx"],
            SpreadsheetFormat::Csv => {
                &[".csv", "-accessories.csv", "-policies.csv", "-storage-locations.csv"]
            }
        };
        let remove = |made: Vec<(std::fs::File, PathBuf)>| {
            for (file, path) in made {
                drop(file);
                let _ = std::fs::remove_file(path);
            }
        };
        'names: for n in 1..=10_000 {
            let base = if n == 1 {
                TEMPLATE_BASE_NAME.to_owned()
            } else {
                format!("{TEMPLATE_BASE_NAME}-{n}")
            };
            let mut made = Vec::with_capacity(suffixes.len());
            for suffix in suffixes {
                let path = folder.join(format!("{base}{suffix}"));
                match create_new(&path) {
                    Ok(file) => made.push((file, path)),
                    Err(e) => {
                        remove(made);
                        if e.kind() == std::io::ErrorKind::AlreadyExists {
                            continue 'names;
                        }
                        return Err(CommandError::from_io(&e, || {
                            CommandError::new(
                                "INTERNAL_ERROR",
                                format!("Could not create the blank spreadsheet: {e}"),
                            )
                        })
                        .located_at(&path));
                    }
                }
            }
            return Ok(made);
        }
        Err(CommandError::new(
            "INTERNAL_ERROR",
            "Could not find a free name for the blank spreadsheet in that folder.",
        ))
    }

    /// The records of `table` with these ids, by id.
    fn load_by_id<T>(
        conn: &Connection,
        table: &str,
        ids: &[i64],
        from_row: fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
        id_of: fn(&T) -> i64,
    ) -> Result<HashMap<i64, T>, CommandError> {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT * FROM {table} WHERE id IN (SELECT value FROM json_each(:ids))"
            ))
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(named_params! { ":ids": json_ids(ids) }, from_row)
            .map_err(CommandError::from_db)?;
        let mut found = HashMap::new();
        for row in rows {
            let record = row.map_err(CommandError::from_db)?;
            found.insert(id_of(&record), record);
        }
        Ok(found)
    }

    /// Opens `path` for writing, failing if anything is there, a link
    /// included (`O_EXCL`/`CREATE_NEW`): nothing existing is overwritten or
    /// followed.
    fn create_new(path: &Path) -> std::io::Result<std::fs::File> {
        std::fs::OpenOptions::new().write(true).create_new(true).open(path)
    }

    /// The most bytes a written name takes before [`numbered`] adds to it: a
    /// file name holds 255 on Linux and macOS (255 UTF-16 units, never more
    /// than the bytes, on Windows), and `-10000` must still fit.
    const MAX_WRITTEN_NAME_BYTES: usize = 240;

    /// `name` with its stem shortened until it takes no more than
    /// [`MAX_WRITTEN_NAME_BYTES`]. `safe_basename` caps characters, so a name
    /// in another script can still be too long in bytes. The extension stays.
    fn shortened(name: String) -> String {
        if name.len() <= MAX_WRITTEN_NAME_BYTES {
            return name;
        }
        let (stem, extension) = match name.rsplit_once('.') {
            Some((stem, extension)) if extension.chars().count() <= 16 => {
                (stem, format!(".{extension}"))
            }
            _ => (name.as_str(), String::new()),
        };
        let end = stem.floor_char_boundary(MAX_WRITTEN_NAME_BYTES - extension.len());
        // Windows drops a trailing dot or space.
        let stem = stem[..end].trim_end_matches(|c: char| c == '.' || c.is_whitespace());
        format!("{stem}{extension}")
    }

    /// The name a photo or document is written under: `{prefix}{id}_{name}`,
    /// where `name` is the stored name reduced to a basename, since a database
    /// made before issue #68 may hold one with a path in it, or `fallback`
    /// when nothing is left. It holds no `;`, which separates the names in a
    /// row's cell (025 FR-003), and is [`shortened`] to fit a file name. Always one normal component, so joined to the
    /// folder it stays inside it.
    fn attachment_file_name(prefix: &str, id: i64, stored: &str, fallback: &str) -> String {
        let name = shortened(format!(
            "{prefix}{id}_{}",
            safe_basename(stored, fallback).replace(';', "_")
        ));
        let mut components = Path::new(&name).components();
        match (components.next(), components.next()) {
            (Some(std::path::Component::Normal(_)), None) => name,
            _ => format!("{prefix}{id}_{fallback}"),
        }
    }

    /// `name` ending in the extension of the photo's real type, `.jpg` or
    /// `.png`, whatever it was stored with, so the exported file opens as the
    /// image it is. A name already ending in one of its type's extensions is
    /// kept; a photo of neither type, which HoploDex never adds, loses every
    /// extension.
    fn typed_photo_name(name: String, bytes: &[u8]) -> String {
        use crate::models::photo::photo_type;
        let (typed, kept): (&str, &[&str]) = match photo_type(&name, bytes) {
            Ok("image/png") => (".png", &["png"]),
            Ok(_) => (".jpg", &["jpg", "jpeg"]),
            Err(_) => return name.split('.').next().unwrap_or_default().to_owned(),
        };
        let stem = match name.rsplit_once('.') {
            Some((_, extension)) if kept.iter().any(|k| extension.eq_ignore_ascii_case(k)) => {
                return name;
            }
            Some((stem, _)) => stem,
            None => &name,
        };
        format!("{stem}{typed}")
    }

    /// `name` with `-{n}` before its extension: `1_front.png` to
    /// `1_front-2.png`.
    fn numbered(name: &str, n: usize) -> String {
        match name.rsplit_once('.') {
            Some((stem, extension)) if !stem.is_empty() => format!("{stem}-{n}.{extension}"),
            _ => format!("{name}-{n}"),
        }
    }

    /// Writes `bytes` into `folder` as a file named `name`, or `name` with a
    /// number when the folder already holds one by that name (two photos
    /// or documents of a record can share a name). Returns the name used.
    fn write_new_file(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<String> {
        use std::io::Write;
        for n in 1..=10_000 {
            let candidate = if n == 1 { name.to_owned() } else { numbered(name, n) };
            match create_new(&folder.join(&candidate)) {
                Ok(mut file) => {
                    file.write_all(bytes)?;
                    return Ok(candidate);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "too many files of one name"))
    }

    /// Rewords an `ATTACHMENT_TOO_LARGE` for the export: which file, on which
    /// record (`record`), and the most an export reads of `plural`.
    fn too_large_to_export(
        mut err: CommandError,
        filename: &str,
        record: &str,
        plural: &str,
    ) -> CommandError {
        err.message = format!(
            "{filename} on {record} is too large to export. HoploDex exports {plural} of at \
             most {}.",
            crate::models::rules::size_label(crate::db::MAX_VALUE_BYTES as u64)
        );
        err
    }

    fn could_not_write(what: &str, e: std::io::Error) -> CommandError {
        CommandError::from_io(&e, || {
            CommandError::new("INTERNAL_ERROR", format!("Could not write {what} file: {e}"))
        })
    }

    /// Writes the record's photos into the photos folder as
    /// `{prefix}{id}_{filename}` and returns the names, for the row's
    /// `photo_filenames` cell. `counted` gains one per photo.
    fn write_photos(
        conn: &Connection,
        photos_folder_path: &Path,
        owner: RecordRef,
        prefix: &str,
        counted: &mut usize,
    ) -> Result<String, CommandError> {
        use crate::commands::photos::ops::{get_photo, list_photos};
        let photos = list_photos(conn, owner)?;
        let mut names = Vec::with_capacity(photos.len());
        for listed in &photos {
            // One original in memory at a time.
            let photo = match get_photo(conn, listed.id) {
                Err(err) if err.code == "ATTACHMENT_TOO_LARGE" => {
                    let record = mounts::label(conn, owner)?
                        .map_or_else(|| owner.noun().to_owned(), |l| mounts::record_name(&l));
                    let name = &listed.original_filename;
                    return Err(too_large_to_export(err, name, &record, "photos"));
                }
                found => found?,
            };
            let dest_name = shortened(typed_photo_name(
                attachment_file_name(prefix, owner.id(), &photo.original_filename, "photo"),
                &photo.original_bytes,
            ));
            let dest_name = write_new_file(photos_folder_path, &dest_name, &photo.original_bytes)
                .map_err(|e| could_not_write("photo", e))?;
            names.push(dest_name);
            *counted += 1;
        }
        Ok(names.join(";"))
    }

    /// The name an export's messages give a document's owner.
    fn owner_name(conn: &Connection, owner: DocumentOwner) -> Result<String, CommandError> {
        let record = match owner {
            DocumentOwner::Firearm(id) => RecordRef::Firearm(id),
            DocumentOwner::Accessory(id) => RecordRef::Accessory(id),
            DocumentOwner::Policy(id) => {
                return conn
                    .query_row(
                        "SELECT name FROM insurance_policies WHERE id = :id",
                        named_params! { ":id": id },
                        |row| row.get(0),
                    )
                    .map_err(CommandError::from_db);
            }
        };
        Ok(mounts::label(conn, record)?
            .map_or_else(|| record.noun().to_owned(), |l| mounts::record_name(&l)))
    }

    /// The owners with a document, so only those are asked for theirs.
    fn owners_with_documents(conn: &Connection) -> Result<HashSet<DocumentOwner>, CommandError> {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT firearm_id, accessory_id, policy_id FROM document_attachments",
            )
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(match (row.get(0)?, row.get(1)?, row.get(2)?) {
                    (Some(id), _, _) => Some(DocumentOwner::Firearm(id)),
                    (None, Some(id), _) => Some(DocumentOwner::Accessory(id)),
                    (None, None, Some(id)) => Some(DocumentOwner::Policy(id)),
                    _ => None,
                })
            })
            .map_err(CommandError::from_db)?;
        let mut owners = HashSet::new();
        for row in rows {
            owners.extend(row.map_err(CommandError::from_db)?);
        }
        Ok(owners)
    }

    /// 025 FR-001, FR-002: writes the owner's documents into the documents
    /// folder, in the record page's order, and returns the names for the row's
    /// `document_filenames` cell. `counted` gains one per document. A record
    /// can hold a gigabyte of them, so a stop is heard before each one.
    fn write_documents(
        conn: &Connection,
        documents_folder_path: &Path,
        owner: DocumentOwner,
        counted: &mut usize,
        is_canceled: &dyn Fn() -> bool,
    ) -> Result<String, CommandError> {
        use crate::commands::documents::mark_untrusted;
        use crate::commands::documents::ops::{get_document, list_documents};
        let prefix = match owner {
            DocumentOwner::Firearm(_) => "",
            DocumentOwner::Accessory(_) => "a",
            DocumentOwner::Policy(_) => "p",
        };
        let documents = list_documents(conn, owner)?;
        let mut names = Vec::with_capacity(documents.len());
        for listed in &documents {
            if is_canceled() {
                return Err(CommandError::operation_stopped(OperationKind::Export, None, None));
            }
            // One document in memory at a time (025 FR-010).
            let document = match get_document(conn, listed.id) {
                Err(err) if err.code == "ATTACHMENT_TOO_LARGE" => {
                    let record = owner_name(conn, owner)?;
                    let name = &listed.original_filename;
                    return Err(too_large_to_export(err, name, &record, "documents"));
                }
                found => found?,
            };
            let dest_name =
                attachment_file_name(prefix, owner.id(), &document.original_filename, "document");
            let dest_name = write_new_file(documents_folder_path, &dest_name, &document.file_bytes)
                .map_err(|e| could_not_write("document", e))?;
            // 025 FR-011: marked as the copy opened in another app is. Unlike
            // that copy, a folder that can't hold the mark (a FAT drive, some
            // shares) still takes the document.
            let _ = mark_untrusted(&documents_folder_path.join(&dest_name));
            names.push(dest_name);
            *counted += 1;
        }
        Ok(names.join(";"))
    }

    /// What one export owns: the photos folder it made, the spreadsheet it
    /// created and, for a CSV export, the file of each other table it holds
    /// (accessories, policies). All are created before anything is written,
    /// each new and exclusively, under a name no earlier export in the
    /// folder has used (issue #74).
    struct ExportFiles {
        photos_folder: PathBuf,
        documents_folder: PathBuf,
        spreadsheet: std::fs::File,
        spreadsheet_path: PathBuf,
        /// A CSV export's other tables' files (006 FR-020, 016 FR-001), each
        /// beside the firearm file.
        siblings: Vec<(TableKind, std::fs::File, PathBuf)>,
        format: SpreadsheetFormat,
    }

    /// A CSV export's file for `table` beside `{base}.csv`: its suffix, and
    /// what an error creating it calls it.
    fn sibling_csv(table: TableKind) -> (&'static str, &'static str) {
        match table {
            TableKind::Accessories => ("accessories", "the accessory export file"),
            TableKind::Policies => ("policies", "the policy export file"),
            TableKind::StorageLocations => {
                ("storage-locations", "the storage locations export file")
            }
            TableKind::Firearms => unreachable!("the firearm table is the spreadsheet itself"),
        }
    }

    impl ExportFiles {
        /// Reserves `base_name`, or the first of `{base_name}-2`, `-3`, ...
        /// that is free: its photos and documents folders by `create_dir` (which
        /// fails on an existing one, empty or not) and its files by `create_new`, one
        /// for each of `tables` beside the firearm file in a CSV export. A
        /// name is free only if all of its outputs are, so nothing of
        /// another export is ever touched.
        fn reserve(
            destination_folder: &Path,
            base_name: &str,
            format: SpreadsheetFormat,
            tables: &[TableKind],
        ) -> Result<Self, CommandError> {
            let failed = |what: &str, path: &Path, e: std::io::Error| {
                CommandError::from_io(&e, || {
                    CommandError::new("INTERNAL_ERROR", format!("Could not create {what}: {e}"))
                })
                .located_at(path)
            };
            let taken = |e: &std::io::Error| e.kind() == std::io::ErrorKind::AlreadyExists;
            // The destination itself may be new; only what is inside it is
            // reserved exclusively.
            std::fs::create_dir_all(destination_folder)
                .map_err(|e| failed("the destination folder", destination_folder, e))?;
            'names: for n in 1..=10_000 {
                let base = if n == 1 { base_name.to_owned() } else { format!("{base_name}-{n}") };
                let photos_folder = destination_folder.join(format!("{base}_photos"));
                match std::fs::create_dir(&photos_folder) {
                    Ok(()) => {}
                    Err(e) if taken(&e) => continue,
                    Err(e) => return Err(failed("the photos folder", &photos_folder, e)),
                }
                let documents_folder = destination_folder.join(format!("{base}_documents"));
                if let Err(e) = std::fs::create_dir(&documents_folder) {
                    let _ = std::fs::remove_dir(&photos_folder);
                    if taken(&e) {
                        continue;
                    }
                    return Err(failed("the documents folder", &documents_folder, e));
                }
                let spreadsheet_path =
                    destination_folder.join(format!("{base}.{}", format.extension()));
                let spreadsheet = match create_new(&spreadsheet_path) {
                    Ok(file) => file,
                    Err(e) => {
                        let _ = std::fs::remove_dir(&photos_folder);
                        let _ = std::fs::remove_dir(&documents_folder);
                        if taken(&e) {
                            continue;
                        }
                        return Err(failed("the export file", &spreadsheet_path, e));
                    }
                };
                let mut reserved = Self {
                    photos_folder,
                    documents_folder,
                    spreadsheet,
                    spreadsheet_path,
                    siblings: Vec::new(),
                    format,
                };
                if format == SpreadsheetFormat::Csv {
                    for &table in tables {
                        let (suffix, what) = sibling_csv(table);
                        let path = destination_folder.join(format!("{base}-{suffix}.csv"));
                        match create_new(&path) {
                            Ok(file) => reserved.siblings.push((table, file, path)),
                            Err(e) => {
                                // What this name made goes, all of it empty.
                                reserved.unreserve();
                                if taken(&e) {
                                    continue 'names;
                                }
                                return Err(failed(what, &path, e));
                            }
                        }
                    }
                }
                return Ok(reserved);
            }
            Err(CommandError::new(
                "INTERNAL_ERROR",
                "Could not find a free name for the export in that folder.",
            ))
        }

        /// The file reserved for `table` in a CSV export.
        fn sibling(&self, table: TableKind) -> Option<(&std::fs::File, &PathBuf)> {
            self.siblings.iter().find(|(t, _, _)| *t == table).map(|(_, file, path)| (file, path))
        }

        /// Removes `table`'s file, when the export turned out to have no
        /// such table.
        fn discard_sibling(&mut self, table: TableKind) {
            if let Some(index) = self.siblings.iter().position(|(t, _, _)| *t == table) {
                let (_, file, path) = self.siblings.remove(index);
                drop(file);
                let _ = std::fs::remove_file(path);
            }
        }

        /// Removes what a reservation made before anything is written: its
        /// files, and its two folders with `remove_dir`, which leaves one if
        /// anything has appeared in it.
        fn unreserve(mut self) {
            for (_, file, path) in std::mem::take(&mut self.siblings) {
                drop(file);
                let _ = std::fs::remove_file(path);
            }
            drop(self.spreadsheet);
            let _ = std::fs::remove_file(&self.spreadsheet_path);
            let _ = std::fs::remove_dir(&self.photos_folder);
            let _ = std::fs::remove_dir(&self.documents_folder);
        }

        /// Removes everything this export made.
        fn discard(mut self) {
            for (_, file, path) in std::mem::take(&mut self.siblings) {
                drop(file);
                let _ = std::fs::remove_file(path);
            }
            drop(self.spreadsheet);
            let _ = std::fs::remove_file(&self.spreadsheet_path);
            let _ = std::fs::remove_dir_all(&self.photos_folder);
            let _ = std::fs::remove_dir_all(&self.documents_folder);
        }
    }

    /// A yes-or-no cell: `TRUE`, `FALSE`, or blank when there is no choice.
    fn choice_to_string(choice: Option<bool>) -> String {
        choice.map(|yes| if yes { "TRUE" } else { "FALSE" }.to_owned()).unwrap_or_default()
    }

    /// 026 FR-016: reads a yes-or-no cell, in any letter case; blank is no
    /// choice, which the policy's rules refuse where one is needed.
    fn parse_choice(column: &str, value: &Option<String>) -> Result<Option<bool>, String> {
        match value.as_deref().map(str::to_uppercase).as_deref() {
            None => Ok(None),
            Some("TRUE") => Ok(Some(true)),
            Some("FALSE") => Ok(Some(false)),
            Some(_) => Err(format!(
                "{column}: {:?} is neither TRUE nor FALSE",
                value.as_deref().unwrap_or_default()
            )),
        }
    }

    /// The policies with these ids, in id order, as the policy table's rows
    /// (016 FR-002): stored values, nothing worked out from them.
    fn policy_rows(
        conn: &Connection,
        ids: &[i64],
    ) -> Result<Vec<(i64, PolicyExportRow)>, CommandError> {
        let mut stmt = conn
            .prepare(
                "SELECT uid, name, policy_number, insurance_company, blanket_coverage_limit,
                        effective_start_date, effective_end_date, company_contact, agent_name,
                        agent_contact, notes, id, limit_per_record,
                        mounted_accessories_share_limit, covers_unattached_accessories,
                        covers_every_storage_location
                 FROM insurance_policies
                 WHERE id IN (SELECT value FROM json_each(:ids)) ORDER BY id",
            )
            .map_err(CommandError::from_db)?;
        let text = |row: &rusqlite::Row<'_>, i| -> rusqlite::Result<String> {
            Ok(row.get::<_, Option<String>>(i)?.unwrap_or_default())
        };
        let rows = stmt
            .query_map(named_params! { ":ids": json_ids(ids) }, |row| {
                let row_of = PolicyExportRow {
                    record_id: text(row, 0)?,
                    name: text(row, 1)?,
                    policy_number: text(row, 2)?,
                    insurance_company: text(row, 3)?,
                    blanket_coverage_limit: dollars_to_string(row.get(4)?),
                    limit_per_firearm_or_accessory: dollars_to_string(row.get(12)?),
                    mounted_accessories_share_limit: choice_to_string(row.get(13)?),
                    covers_unattached_accessories: choice_to_string(row.get(14)?),
                    covers_every_storage_location: choice_to_string(row.get(15)?),
                    // Filled from the junction table below.
                    covered_storage_locations: String::new(),
                    effective_start_date: text(row, 5)?,
                    effective_end_date: text(row, 6)?,
                    company_contact: text(row, 7)?,
                    agent_name: text(row, 8)?,
                    agent_contact: text(row, 9)?,
                    notes: text(row, 10)?,
                    // Filled once the policy's documents are written.
                    document_filenames: String::new(),
                };
                Ok((row.get(11)?, row_of))
            })
            .map_err(CommandError::from_db)?;
        let mut rows = rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)?;
        // 029 FR-012: the chosen locations' names, one per line, by name.
        let mut stmt = conn
            .prepare(
                "SELECT l.policy_id, s.name FROM insurance_policy_storage_locations l
                 JOIN storage_locations s ON s.id = l.storage_location_id
                 WHERE l.policy_id IN (SELECT value FROM json_each(:ids))
                 ORDER BY s.name COLLATE NOCASE, s.id",
            )
            .map_err(CommandError::from_db)?;
        let mut chosen: HashMap<i64, Vec<String>> = HashMap::new();
        for pair in stmt
            .query_map(named_params! { ":ids": json_ids(ids) }, |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(CommandError::from_db)?
        {
            let (policy, name) = pair.map_err(CommandError::from_db)?;
            chosen.entry(policy).or_default().push(name);
        }
        for (id, row) in &mut rows {
            row.covered_storage_locations = chosen.remove(id).unwrap_or_default().join("\n");
        }
        Ok(rows)
    }

    /// 029 FR-012: the storage locations table's rows, by name.
    fn location_rows(
        conn: &Connection,
        ids: &[i64],
    ) -> Result<Vec<StorageLocationExportRow>, CommandError> {
        let mut stmt = conn
            .prepare(
                "SELECT name, notes FROM storage_locations
                 WHERE id IN (SELECT value FROM json_each(:ids))
                 ORDER BY name COLLATE NOCASE, id",
            )
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(named_params! { ":ids": json_ids(ids) }, |row| {
                Ok(StorageLocationExportRow {
                    name: row.get(0)?,
                    notes: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                })
            })
            .map_err(CommandError::from_db)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CommandError::from_db)
    }

    fn export_rows(
        conn: &Connection,
        files: &ExportFiles,
        records: &ExportRecords,
        on_progress: &mut dyn FnMut(usize, usize),
        is_canceled: &dyn Fn() -> bool,
    ) -> Result<ExportResult, CommandError> {
        let photos_folder_path = files.photos_folder.as_path();

        // Everything the rows name, read once rather than once per row.
        let firearm_types = names(conn, "firearm_types")?;
        let action_types = names(conn, "action_types")?;
        let registration_classes = names(conn, "registration_classes")?;
        let policies = names(conn, "insurance_policies")?;
        let kinds = names(conn, "accessory_kinds")?;
        let locations = names(conn, "storage_locations")?;
        let graph = MountGraph::load(conn)?;
        let exported: Vec<RecordRef> = records
            .firearm_ids
            .iter()
            .map(|id| RecordRef::Firearm(*id))
            .chain(records.accessory_ids.iter().map(|id| RecordRef::Accessory(*id)))
            .collect();
        let hosts: Vec<RecordRef> = exported.iter().filter_map(|r| graph.host_of(*r)).collect();
        let host_uids = uids_of(conn, &hosts)?;
        let mounted_on = |record: RecordRef| {
            graph.host_of(record).and_then(|host| host_uids.get(&host)).cloned().unwrap_or_default()
        };
        let with_photos = records_with_photos(conn)?;
        let with_documents = owners_with_documents(conn)?;
        let mut exported_document_count = 0usize;
        let mut documents_of = |owner: DocumentOwner| -> Result<String, CommandError> {
            if !with_documents.contains(&owner) {
                return Ok(String::new());
            }
            write_documents(
                conn,
                &files.documents_folder,
                owner,
                &mut exported_document_count,
                is_canceled,
            )
        };
        let firearms = load_by_id(
            conn,
            "firearms",
            &records.firearm_ids,
            crate::models::firearm::Firearm::from_row,
            |f| f.id,
        )?;
        let accessories = load_by_id(
            conn,
            "accessories",
            &records.accessory_ids,
            crate::models::accessory::Accessory::from_row,
            |a| a.id,
        )?;

        let policy_rows = policy_rows(conn, &records.policy_ids)?;
        let total = exported.len() + policy_rows.len();
        let mut done = 0usize;
        let mut firearm_rows = Vec::with_capacity(records.firearm_ids.len());
        let mut accessory_rows = Vec::with_capacity(records.accessory_ids.len());
        let mut exported_photo_count = 0usize;
        let name_of = |names: &HashMap<i64, String>, id: Option<i64>| {
            id.and_then(|id| names.get(&id)).cloned().unwrap_or_default()
        };

        for id in &records.firearm_ids {
            if is_canceled() {
                return Err(CommandError::operation_stopped(OperationKind::Export, None, None));
            }
            let Some(firearm) = firearms.get(id) else {
                continue;
            };
            let owner = RecordRef::Firearm(*id);
            let photo_filenames = if with_photos.contains(&owner) {
                write_photos(conn, photos_folder_path, owner, "", &mut exported_photo_count)?
            } else {
                String::new()
            };
            let document_filenames = documents_of(DocumentOwner::Firearm(*id))?;
            firearm_rows.push(FirearmExportRow {
                record_id: firearm.uid.clone(),
                make: firearm.make.clone(),
                model: firearm.model.clone(),
                nickname: firearm.nickname.clone().unwrap_or_default(),
                serial_number: firearm.serial_number.clone().unwrap_or_default(),
                no_serial_attested: if firearm.no_serial_attested { "TRUE" } else { "FALSE" }
                    .to_string(),
                caliber: firearm.caliber.clone(),
                cartridge: firearm.cartridge.clone().unwrap_or_default(),
                action_type: name_of(&action_types, firearm.action_type_id),
                firearm_type: name_of(&firearm_types, Some(firearm.firearm_type_id)),
                notes: firearm.notes.clone().unwrap_or_default(),
                accessories: firearm.accessories.clone().unwrap_or_default(),
                status: firearm.status.as_str().to_string(),
                estimated_value: dollars_to_string(firearm.estimated_value),
                value_updated: firearm.value_updated_on.clone().unwrap_or_default(),
                acquisition_type: firearm
                    .acquisition_type
                    .map(|how| how.as_str().to_string())
                    .unwrap_or_default(),
                acquisition_source: firearm.acquisition_source.clone().unwrap_or_default(),
                acquisition_date: firearm.acquisition_date.clone().unwrap_or_default(),
                acquisition_price: dollars_to_string(firearm.acquisition_price),
                last_verified: firearm.verified_on.clone().unwrap_or_default(),
                disposition_type: firearm
                    .disposition_type
                    .map(|d| d.as_str().to_string())
                    .unwrap_or_default(),
                disposition_recipient: firearm.disposition_recipient.clone().unwrap_or_default(),
                disposition_date: firearm.disposition_date.clone().unwrap_or_default(),
                disposition_price: dollars_to_string(firearm.disposition_price),
                insurance_policy_name: name_of(&policies, firearm.insurance_policy_id),
                scheduled_coverage_amount: dollars_to_string(firearm.scheduled_coverage_amount),
                barrel_length_in: scaled_to_string(firearm.barrel_length_hundredths, 2),
                overall_length_in: scaled_to_string(firearm.overall_length_hundredths, 2),
                weight_oz: scaled_to_string(firearm.weight_tenths_oz, 1),
                capacity: scaled_to_string(firearm.capacity, 0),
                finish: firearm.finish.clone().unwrap_or_default(),
                condition: firearm.condition.map(|c| c.label().to_string()).unwrap_or_default(),
                origin: firearm.origin.map(|o| o.label().to_string()).unwrap_or_default(),
                year_of_manufacture: scaled_to_string(firearm.year_of_manufacture, 0),
                country_of_manufacture: firearm.country_of_manufacture.clone().unwrap_or_default(),
                importer_name: firearm.importer_name.clone().unwrap_or_default(),
                original_make: firearm.original_make.clone().unwrap_or_default(),
                original_model: firearm.original_model.clone().unwrap_or_default(),
                original_serial_number: firearm.original_serial_number.clone().unwrap_or_default(),
                registered_as: name_of(&registration_classes, firearm.registration_class_id),
                registration_form: firearm.registration_form.clone().unwrap_or_default(),
                registration_approved: firearm.registration_approved.clone().unwrap_or_default(),
                registered_to: firearm.registered_to.clone().unwrap_or_default(),
                mounted_on: mounted_on(owner),
                storage_location: name_of(&locations, firearm.storage_location_id),
                photo_filenames,
                document_filenames,
            });
            done += 1;
            on_progress(done, total);
        }

        for id in &records.accessory_ids {
            if is_canceled() {
                return Err(CommandError::operation_stopped(OperationKind::Export, None, None));
            }
            let Some(accessory) = accessories.get(id) else {
                continue;
            };
            let owner = RecordRef::Accessory(*id);
            // `a{id}_{filename}`, so an accessory's photo can't collide with
            // a firearm's `{id}_{filename}`.
            let photo_filenames = if with_photos.contains(&owner) {
                write_photos(conn, photos_folder_path, owner, "a", &mut exported_photo_count)?
            } else {
                String::new()
            };
            let document_filenames = documents_of(DocumentOwner::Accessory(*id))?;
            accessory_rows.push(AccessoryExportRow {
                record_id: accessory.uid.clone(),
                kind: name_of(&kinds, Some(accessory.accessory_kind_id)),
                make: accessory.make.clone(),
                model: accessory.model.clone(),
                serial_number: accessory.serial_number.clone().unwrap_or_default(),
                caliber: accessory.caliber.clone().unwrap_or_default(),
                cartridge: accessory.cartridge.clone().unwrap_or_default(),
                notes: accessory.notes.clone().unwrap_or_default(),
                status: accessory.status.as_str().to_string(),
                estimated_value: dollars_to_string(accessory.estimated_value),
                value_updated: accessory.value_updated_on.clone().unwrap_or_default(),
                acquisition_type: accessory
                    .acquisition_type
                    .map(|how| how.as_str().to_string())
                    .unwrap_or_default(),
                acquisition_source: accessory.acquisition_source.clone().unwrap_or_default(),
                acquisition_date: accessory.acquisition_date.clone().unwrap_or_default(),
                acquisition_price: dollars_to_string(accessory.acquisition_price),
                last_verified: accessory.verified_on.clone().unwrap_or_default(),
                disposition_type: accessory
                    .disposition_type
                    .map(|d| d.as_str().to_string())
                    .unwrap_or_default(),
                disposition_recipient: accessory.disposition_recipient.clone().unwrap_or_default(),
                disposition_date: accessory.disposition_date.clone().unwrap_or_default(),
                disposition_price: dollars_to_string(accessory.disposition_price),
                insurance_policy_name: name_of(&policies, accessory.insurance_policy_id),
                scheduled_coverage_amount: dollars_to_string(accessory.scheduled_coverage_amount),
                mounted_on: mounted_on(owner),
                storage_location: name_of(&locations, accessory.storage_location_id),
                photo_filenames,
                document_filenames,
            });
            done += 1;
            on_progress(done, total);
        }

        let mut exported_policies = Vec::with_capacity(policy_rows.len());
        for (id, mut row) in policy_rows {
            if is_canceled() {
                return Err(CommandError::operation_stopped(OperationKind::Export, None, None));
            }
            row.document_filenames = documents_of(DocumentOwner::Policy(id))?;
            exported_policies.push(row);
            done += 1;
            on_progress(done, total);
        }
        let policy_rows = exported_policies;
        let location_rows = location_rows(conn, &records.storage_location_ids)?;

        if is_canceled() {
            return Err(CommandError::operation_stopped(OperationKind::Export, None, None));
        }
        // The accessory and policy tables only when the export holds one
        // (006 contracts/spreadsheet-format.md "Two tables", 016 FR-001).
        let has_accessories = !accessory_rows.is_empty();
        let has_policies = !policy_rows.is_empty();
        let has_locations = !location_rows.is_empty();
        let mut accessory_spreadsheet_path = None;
        let mut policy_spreadsheet_path = None;
        let mut storage_location_spreadsheet_path = None;
        match files.format {
            SpreadsheetFormat::Csv => {
                write_firearm_csv(&files.spreadsheet, &firearm_rows)?;
                if let (true, Some((file, path))) =
                    (has_accessories, files.sibling(TableKind::Accessories))
                {
                    write_accessory_csv(file, &accessory_rows)?;
                    accessory_spreadsheet_path = Some(path.clone());
                }
                if let (true, Some((file, path))) =
                    (has_policies, files.sibling(TableKind::Policies))
                {
                    write_policy_csv(file, &policy_rows)?;
                    policy_spreadsheet_path = Some(path.clone());
                }
                if let (true, Some((file, path))) =
                    (has_locations, files.sibling(TableKind::StorageLocations))
                {
                    write_storage_location_csv(file, &location_rows)?;
                    storage_location_spreadsheet_path = Some(path.clone());
                }
            }
            SpreadsheetFormat::Xlsx => write_workbook(
                &files.spreadsheet,
                &firearm_rows,
                has_accessories.then_some(accessory_rows.as_slice()),
                has_policies.then_some(policy_rows.as_slice()),
                has_locations.then_some(location_rows.as_slice()),
            )?,
        }
        Ok(ExportResult {
            spreadsheet_path: files.spreadsheet_path.clone(),
            accessory_spreadsheet_path,
            policy_spreadsheet_path,
            storage_location_spreadsheet_path,
            photos_folder_path: files.photos_folder.clone(),
            exported_firearm_count: firearm_rows.len(),
            exported_accessory_count: accessory_rows.len(),
            exported_policy_count: policy_rows.len(),
            exported_storage_location_count: location_rows.len(),
            exported_photo_count,
            documents_folder_path: files.documents_folder.clone(),
            exported_document_count,
        })
    }

    fn parse_bool(value: &Option<String>) -> bool {
        matches!(value.as_deref().map(str::to_uppercase).as_deref(), Some("TRUE"))
    }

    /// 027 FR-016: a stored value or the shown name, in any letter case.
    fn parse_acquisition_type(value: &str) -> Result<AcquisitionType, String> {
        AcquisitionType::ALL
            .into_iter()
            .find(|how| {
                how.as_str().eq_ignore_ascii_case(value) || how.label().eq_ignore_ascii_case(value)
            })
            .ok_or_else(|| {
                format!(
                    "acquisition_type must be bought, traded, gifted, inherited, built or other, \
                     not {value:?}."
                )
            })
    }

    fn parse_disposition_type(value: &str) -> Result<DispositionType, String> {
        match value.to_lowercase().as_str() {
            "sold" => Ok(DispositionType::Sold),
            "traded" => Ok(DispositionType::Traded),
            "gifted" => Ok(DispositionType::Gifted),
            "destroyed" => Ok(DispositionType::Destroyed),
            "lost_stolen" => Ok(DispositionType::LostStolen),
            other => Err(format!("Unknown disposition type: {other}")),
        }
    }

    /// A condition cell: the display name (`Like new`) or the stored form
    /// (`like_new`), in any letter case (001 FR-039).
    fn parse_condition(value: &str) -> Result<Condition, String> {
        let wanted = value.trim().to_lowercase();
        Condition::ALL
            .into_iter()
            .find(|c| c.label().to_lowercase() == wanted || c.as_str() == wanted)
            .ok_or_else(|| format!("condition: unknown condition {value:?}"))
    }

    /// An `origin` cell: exactly `Domestic`/`Imported`/`Re-imported`, matched
    /// ignoring letter case. Unlike `condition`, no alias is accepted —
    /// `reimported`/`re_imported` are row errors — since the label and the
    /// intent are the same word here (002 contracts/spreadsheet-format.md
    /// "Origin values", 002 research.md §9, FR-014/US4-3).
    fn parse_origin(value: &str) -> Result<Origin, String> {
        match value.trim().to_lowercase().as_str() {
            "domestic" => Ok(Origin::Domestic),
            "imported" => Ok(Origin::Imported),
            "re-imported" => Ok(Origin::Reimported),
            _ => Err(format!(
                "origin: unknown origin {value:?}; must be Domestic, Imported or Re-imported"
            )),
        }
    }

    /// The spreadsheet column a validation field error is about, where the
    /// field is named differently over IPC (005 contracts/spreadsheet-format.md
    /// "Row errors"); any other field is shown as it is.
    fn sheet_column(field: &str) -> String {
        match field {
            "actionTypeId" => "action_type".to_owned(),
            "barrelLengthHundredths" => "barrel_length_in".to_owned(),
            "insurancePolicyId" => "insurance_policy_name".to_owned(),
            "accessoryKindId" => "kind".to_owned(),
            "valueUpdatedOn" => "value_updated".to_owned(),
            "verifiedOn" => "last_verified".to_owned(),
            "limitPerRecord" => "limit_per_firearm_or_accessory".to_owned(),
            // 029 FR-012: the record's choice, and the policy's list of choices.
            "storageLocationId" => "storage_location".to_owned(),
            "storageLocationIds" => "covered_storage_locations".to_owned(),
            // The column says what the app does (026 FR-019); the stored name
            // and the IPC field keep theirs.
            "blanketCoverageLimit" => "unscheduled_coverage_limit".to_owned(),
            // The IPC names are the columns' in camel case.
            other => {
                let mut column = String::with_capacity(other.len() + 2);
                for c in other.chars() {
                    if c.is_ascii_uppercase() {
                        column.push('_');
                    }
                    column.push(c.to_ascii_lowercase());
                }
                column
            }
        }
    }

    /// A row's failed lookup, in HoploDex's own words: `from_db` logs the error
    /// by kind and code and picks the text, so SQLite's never reaches the row.
    fn db_row_error(what: &str, err: rusqlite::Error) -> String {
        format!("Couldn't look up the {what}: {}", CommandError::from_db(err).message)
    }

    /// The reason shown for a failing row: every per-field message (the
    /// summary line alone says nothing about which field is wrong), in a
    /// stable order. A record disposed of with the row's names itself
    /// (`withMounted`, issue #56), so it gets no column.
    fn row_message(error: &CommandError) -> String {
        let Some(fields) = &error.field_errors else {
            return error.message.clone();
        };
        let mut messages: Vec<_> = fields.iter().collect();
        messages.sort();
        messages
            .iter()
            .map(|(field, message)| match field.as_str() {
                "withMounted" => message.to_string(),
                _ => format!("{}: {message}", sheet_column(field)),
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The entry cells of a raw row, for either table: the fields a row
    /// is settled on (004 FR-015, FR-025, FR-026). The registration fields are
    /// the firearm table's alone.
    trait EntryCells {
        fn cell(&self, field: EntryField) -> Option<&str>;
        fn set_cell(&mut self, field: EntryField, value: String);
    }

    impl EntryCells for RawImportRow {
        fn cell(&self, field: EntryField) -> Option<&str> {
            match field {
                EntryField::Make => self.make.as_deref(),
                EntryField::Model => self.model.as_deref(),
                EntryField::Cartridge => self.cartridge.as_deref(),
                EntryField::Caliber => self.caliber.as_deref(),
                EntryField::RegistrationForm => self.registration_form.as_deref(),
                EntryField::RegisteredTo => self.registered_to.as_deref(),
                EntryField::AcquisitionSource => self.acquisition_source.as_deref(),
            }
        }

        fn set_cell(&mut self, field: EntryField, value: String) {
            let slot = match field {
                EntryField::Make => &mut self.make,
                EntryField::Model => &mut self.model,
                EntryField::Cartridge => &mut self.cartridge,
                EntryField::Caliber => &mut self.caliber,
                EntryField::RegistrationForm => &mut self.registration_form,
                EntryField::RegisteredTo => &mut self.registered_to,
                EntryField::AcquisitionSource => &mut self.acquisition_source,
            };
            *slot = Some(value);
        }
    }

    impl EntryCells for RawAccessoryRow {
        fn cell(&self, field: EntryField) -> Option<&str> {
            match field {
                EntryField::Make => self.make.as_deref(),
                EntryField::Model => self.model.as_deref(),
                EntryField::Cartridge => self.cartridge.as_deref(),
                EntryField::Caliber => self.caliber.as_deref(),
                EntryField::AcquisitionSource => self.acquisition_source.as_deref(),
                EntryField::RegistrationForm | EntryField::RegisteredTo => None,
            }
        }

        fn set_cell(&mut self, field: EntryField, value: String) {
            let slot = match field {
                EntryField::Make => &mut self.make,
                EntryField::Model => &mut self.model,
                EntryField::Cartridge => &mut self.cartridge,
                EntryField::Caliber => &mut self.caliber,
                EntryField::AcquisitionSource => &mut self.acquisition_source,
                EntryField::RegistrationForm | EntryField::RegisteredTo => return,
            };
            *slot = Some(value);
        }
    }

    /// The snapping context of one import (004 research.md §12): the entry fields'
    /// vocabularies as they were on record when the import started, in
    /// firearms and accessories together, and the sheets' own majority
    /// spellings across both tables. Rows added by the import never enter
    /// the vocabularies. Beside them, the names of the types whose caliber
    /// is never worked out from the cartridge (005 FR-022, research.md §15),
    /// since `settle_row` runs before `parse_row` and has no connection.
    struct Snapping {
        vocabularies: HashMap<EntryField, FieldVocabulary>,
        sheet: HashMap<EntryField, SheetSpellings>,
        underived_types: Vec<String>,
    }

    impl Snapping {
        fn new(
            conn: &Connection,
            firearms: &[RawImportRow],
            accessories: &[RawAccessoryRow],
        ) -> Result<Self, CommandError> {
            let mut vocabularies = HashMap::new();
            let mut sheet = HashMap::new();
            for field in EntryField::ALL {
                vocabularies.insert(
                    field,
                    FieldVocabulary::load(conn, field).map_err(CommandError::from_db)?,
                );
                sheet.insert(
                    field,
                    SheetSpellings::from_cells(
                        field,
                        firearms.iter().map(|raw| raw.cell(field).unwrap_or_default()).chain(
                            accessories.iter().map(|raw| raw.cell(field).unwrap_or_default()),
                        ),
                    ),
                );
            }
            let underived_types = conn
                .prepare("SELECT name FROM firearm_types WHERE caliber_from_cartridge = 0")
                .and_then(|mut stmt| {
                    stmt.query_map([], |row| row.get(0))?.collect::<Result<Vec<String>, _>>()
                })
                .map_err(CommandError::from_db)?;
            Ok(Self { vocabularies, sheet, underived_types })
        }

        /// The recorded name of the row's type when that type never derives
        /// its caliber, matched as `parse_row` matches it (`COLLATE NOCASE`).
        /// An unknown type derives as before, and `parse_row` refuses it.
        fn underived_type(&self, raw: &RawImportRow) -> Option<&str> {
            let name = raw.firearm_type.as_deref()?;
            self.underived_types.iter().find(|t| t.eq_ignore_ascii_case(name)).map(String::as_str)
        }

        fn snap(&self, field: EntryField, text: &str) -> String {
            snap_for_import(&self.vocabularies[&field], &self.sheet[&field], text)
        }
    }

    /// What settling a row changed, reported only if the row is imported or
    /// becomes a conflict.
    #[derive(Default)]
    struct Settled {
        snapped: Vec<(EntryField, String, String)>,
        derived: Option<(String, String, CaliberSource)>,
    }

    /// Checks and snaps the cells of `fields` that the row has.
    fn settle_entries<R: EntryCells>(
        snapping: &Snapping,
        raw: &R,
        row: &mut R,
        settled: &mut Settled,
        fields: &[EntryField],
    ) -> Result<(), String> {
        for field in fields {
            let Some(text) = raw.cell(*field) else {
                continue;
            };
            check_entry_text(*field, text).map_err(|m| format!("{}: {m}", field.column()))?;
            let snapped = snapping.snap(*field, text);
            if snapped != text {
                settled.snapped.push((*field, text.to_owned(), snapped.clone()));
            }
            row.set_cell(*field, snapped);
        }
        Ok(())
    }

    /// 004 FR-015, FR-025, FR-026 and 005 FR-021 for one row: checks the entry cells,
    /// snaps them, and fills a blank caliber in from the cartridge, unless the
    /// row's type never derives one (005 FR-022). Returns the row to parse;
    /// the error is a row error's message.
    fn settle_row(
        snapping: &Snapping,
        raw: &RawImportRow,
    ) -> Result<(RawImportRow, Settled), String> {
        let mut row = raw.clone();
        let mut settled = Settled::default();
        settle_entries(
            snapping,
            raw,
            &mut row,
            &mut settled,
            &[
                EntryField::Make,
                EntryField::Model,
                EntryField::Cartridge,
                EntryField::RegistrationForm,
                EntryField::RegisteredTo,
                EntryField::AcquisitionSource,
            ],
        )?;

        match raw.cell(EntryField::Caliber) {
            Some(_) => {
                settle_entries(snapping, raw, &mut row, &mut settled, &[EntryField::Caliber])?
            }
            None if let Some(type_name) = snapping.underived_type(raw) => {
                // A Suppressor's caliber is its bore, never its rated
                // cartridge's (005 research.md §15).
                return Err(match &row.cartridge {
                    Some(_) => format!(
                        "caliber: Caliber is required; a {type_name}'s isn't worked out from its cartridge."
                    ),
                    None => "caliber: Caliber is required.".to_owned(),
                });
            }
            None => {
                let cartridge = row.cartridge.clone();
                let derived = cartridge.as_deref().and_then(derive_caliber);
                let (Some(cartridge), Some(derived)) = (cartridge, derived) else {
                    let reason = match &row.cartridge {
                        Some(cartridge) => format!(
                            "; it couldn't be worked out from the cartridge \"{cartridge}\""
                        ),
                        None => String::new(),
                    };
                    return Err(format!("caliber: Caliber is required{reason}."));
                };
                let caliber = snapping.snap(EntryField::Caliber, &derived.caliber);
                row.set_cell(EntryField::Caliber, caliber.clone());
                settled.derived = Some((cartridge, caliber, derived.source));
            }
        }
        Ok((row, settled))
    }

    /// [`settle_row`] for an accessory row (006 FR-024): make, model, caliber and
    /// cartridge are all optional, so a blank caliber is derived from the
    /// cartridge when it can be, and otherwise stays blank (006 research.md §16).
    fn settle_accessory_row(
        snapping: &Snapping,
        raw: &RawAccessoryRow,
    ) -> Result<(RawAccessoryRow, Settled), String> {
        let mut row = raw.clone();
        let mut settled = Settled::default();
        settle_entries(
            snapping,
            raw,
            &mut row,
            &mut settled,
            &[
                EntryField::Make,
                EntryField::Model,
                EntryField::Cartridge,
                EntryField::Caliber,
                EntryField::AcquisitionSource,
            ],
        )?;
        if raw.caliber.is_none()
            && let Some(cartridge) = row.cartridge.clone()
            && let Some(derived) = derive_caliber(&cartridge)
        {
            let caliber = snapping.snap(EntryField::Caliber, &derived.caliber);
            row.set_cell(EntryField::Caliber, caliber.clone());
            settled.derived = Some((cartridge, caliber, derived.source));
        }
        Ok((row, settled))
    }

    /// Adds `settled` to the report; called for imported and conflict rows
    /// only.
    fn report(
        settled: Settled,
        table: ImportTable,
        row: usize,
        snapped_values: &mut Vec<SnappedValue>,
        derived_calibers: &mut Vec<DerivedCaliberReport>,
    ) {
        for (field, sheet_value, recorded_value) in settled.snapped {
            snapped_values.push(SnappedValue { table, row, field, sheet_value, recorded_value });
        }
        if let Some((cartridge, caliber, source)) = settled.derived {
            derived_calibers.push(DerivedCaliberReport { table, row, cartridge, caliber, source });
        }
    }

    /// 009 FR-006 (009 research.md §2): a firearm or accessory row's
    /// `insurance_policy_name` finds its policy ignoring A-Z letter case and
    /// surrounding spaces, as the policy form's name check does; names are
    /// unique under that comparison, so there is never more than one match.
    /// It matches `idx_insurance_policies_name`'s expression, so it uses that
    /// index (`query_plan_test`).
    pub const POLICY_LOOKUP_SQL: &str =
        "SELECT id FROM insurance_policies WHERE trim(name) = trim(:name) COLLATE NOCASE";

    /// What became of the policy rows of this import with one name
    /// (016 research.md §5).
    #[derive(Debug, Clone, Copy)]
    enum PolicyOutcome {
        /// The policy a row created or matched.
        Policy(i64),
        /// The row number of a policy row that failed, while no row with the
        /// name has landed.
        Failed(usize),
    }

    /// This import's policy rows by name, compared as `POLICY_LOOKUP_SQL`
    /// compares them (surrounding spaces and A-Z letter case ignored).
    type PolicyNames = HashMap<String, PolicyOutcome>;

    fn policy_key(name: &str) -> String {
        name.trim().to_ascii_lowercase()
    }

    /// Records what the policy row named `name` became. The first row with
    /// the name that lands decides it; a failed row's number stays only while
    /// none has (016 research.md §5).
    fn note_policy(names: &mut PolicyNames, name: Option<&str>, outcome: PolicyOutcome) {
        let Some(name) = name.filter(|name| !name.trim().is_empty()) else {
            return;
        };
        match names.entry(policy_key(name)) {
            Entry::Vacant(entry) => {
                entry.insert(outcome);
            }
            Entry::Occupied(mut entry) => {
                if matches!(entry.get(), PolicyOutcome::Failed(_))
                    && matches!(outcome, PolicyOutcome::Policy(_))
                {
                    entry.insert(outcome);
                }
            }
        }
    }

    /// 016 FR-011, FR-012: the policy a firearm or accessory row names, among
    /// this import's policy rows first and then the database's policies. A
    /// name whose policy row failed is a row error, never a guess at another
    /// policy of that name (009 FR-006). `noun` is "firearm" or "accessory".
    fn policy_for_row(
        conn: &Connection,
        names: &PolicyNames,
        name: Option<&str>,
        noun: &str,
    ) -> Result<Option<i64>, String> {
        let Some(name) = name else {
            return Ok(None);
        };
        match names.get(&policy_key(name)) {
            Some(PolicyOutcome::Policy(id)) => return Ok(Some(*id)),
            Some(PolicyOutcome::Failed(row)) => {
                return Err(format!(
                    "insurance_policy_name: {name} wasn't imported (Policies, row {row}), so \
                     this {noun} wasn't either."
                ));
            }
            None => {}
        }
        conn.query_row(POLICY_LOOKUP_SQL, named_params! { ":name": name }, |row| row.get(0))
            .optional()
            .map_err(|e| db_row_error("insurance policy", e))?
            .ok_or_else(|| format!("Unknown insurance policy: {name}"))
            .map(Some)
    }

    /// Parses and validates one raw policy row by the policy form's rules
    /// (016 FR-008): the rules that need the rest of the collection (a name
    /// no other policy has, one blanket policy in force a day) are applied
    /// when it is saved.
    fn parse_policy_row(
        raw: &RawPolicyRow,
        storage_location_ids: Vec<i64>,
    ) -> Result<InsurancePolicyInput, String> {
        let text = |cell: &Option<String>| cell.clone().unwrap_or_default();
        let input = InsurancePolicyInput {
            name: text(&raw.name),
            policy_number: text(&raw.policy_number),
            insurance_company: text(&raw.insurance_company),
            company_contact: raw.company_contact.clone(),
            agent_name: raw.agent_name.clone(),
            agent_contact: raw.agent_contact.clone(),
            notes: raw.notes.clone(),
            blanket_coverage_limit: parse_whole_dollars(
                "unscheduled_coverage_limit",
                &raw.blanket_coverage_limit,
            )?,
            limit_per_record: parse_whole_dollars(
                "limit_per_firearm_or_accessory",
                &raw.limit_per_firearm_or_accessory,
            )?,
            mounted_accessories_share_limit: parse_choice(
                "mounted_accessories_share_limit",
                &raw.mounted_accessories_share_limit,
            )?,
            covers_unattached_accessories: parse_choice(
                "covers_unattached_accessories",
                &raw.covers_unattached_accessories,
            )?,
            // 029 FR-012: `storage_location_ids` only counts the names here; `import_policy_row`
            // and the conflict's resolution make the ids when the row is saved.
            covers_every_storage_location: parse_choice(
                "covers_every_storage_location",
                &raw.covers_every_storage_location,
            )?,
            storage_location_ids,
            effective_start_date: parse_import_date(
                "effective_start_date",
                &raw.effective_start_date,
            )?
            .unwrap_or_default(),
            effective_end_date: parse_import_date("effective_end_date", &raw.effective_end_date)?
                .unwrap_or_default(),
        };
        validate_insurance_policy_input(&input).map_err(|mut e| {
            // 026 US3-2: a cell can't be "chosen", so say what to type in it.
            if input.blanket_coverage_limit.is_some()
                && let Some(fields) = &mut e.field_errors
            {
                for (field, given) in [
                    ("mountedAccessoriesShareLimit", input.mounted_accessories_share_limit),
                    ("coversUnattachedAccessories", input.covers_unattached_accessories),
                ] {
                    if given.is_none()
                        && let Some(message) = fields.get_mut(field)
                    {
                        *message = "Enter TRUE or FALSE.".to_owned();
                    }
                }
            }
            row_message(&e)
        })?;
        Ok(input)
    }

    /// Parses and validates one raw spreadsheet row into a `FirearmInput`,
    /// resolving `firearm_type`/`insurance_policy_name` by lookup — a
    /// human-readable `Err` message per 001 FR-020, never a panic/abort of the
    /// whole import.
    fn parse_row(
        conn: &Connection,
        policies: &PolicyNames,
        raw: &RawImportRow,
    ) -> Result<FirearmInput, String> {
        let make = raw.make.clone().ok_or("Missing required field: make")?;
        let model = raw.model.clone().ok_or("Missing required field: model")?;
        // `settle_row` has already filled a blank caliber in or failed the row.
        let caliber = raw.caliber.clone().ok_or("Missing required field: caliber")?;
        let type_name = raw.firearm_type.clone().ok_or("Missing required field: firearm_type")?;

        let firearm_type_id: i64 = conn
            .query_row(
                "SELECT id FROM firearm_types WHERE name = :name COLLATE NOCASE",
                named_params! { ":name": type_name },
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| db_row_error("firearm type", e))?
            .ok_or_else(|| format!("Unknown firearm type: {type_name}"))?;

        // 004 FR-024: by name, ignoring letter case and surrounding whitespace;
        // blank = none.
        let action_type_id = match &raw.action_type {
            None => None,
            Some(name) => {
                let id: i64 = conn
                    .query_row(
                        "SELECT id FROM action_types WHERE name = :name COLLATE NOCASE",
                        named_params! { ":name": name.trim() },
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|e| db_row_error("action type", e))?
                    .ok_or_else(|| format!("action_type: unknown action type {name:?}"))?;
                Some(id)
            }
        };

        // 005 FR-021: by name among every
        // classification, offered or not, ignoring letter case and
        // surrounding whitespace; blank = none.
        let registration_class_id = match &raw.registered_as {
            None => {
                if raw.registration_form.is_some()
                    || raw.registration_approved.is_some()
                    || raw.registered_to.is_some()
                {
                    return Err(
                        "registered_as: Registration details need a classification.".to_string()
                    );
                }
                None
            }
            Some(name) => Some(
                conn.query_row(
                    "SELECT id FROM registration_classes WHERE name = :name COLLATE NOCASE",
                    named_params! { ":name": name.trim() },
                    |row| row.get::<_, i64>(0),
                )
                .optional()
                .map_err(|e| db_row_error("classification", e))?
                .ok_or_else(|| format!("registered_as: unknown classification {name:?}"))?,
            ),
        };

        let status = match raw.status.as_deref().map(str::to_lowercase).as_deref() {
            None | Some("") | Some("active") => FirearmStatus::Active,
            Some("disposed") => FirearmStatus::Disposed,
            Some(other) => return Err(format!("Unknown status: {other}")),
        };

        let disposition_type =
            raw.disposition_type.as_deref().map(parse_disposition_type).transpose()?;
        let acquisition_type =
            raw.acquisition_type.as_deref().map(parse_acquisition_type).transpose()?;

        let insurance_policy_id =
            policy_for_row(conn, policies, raw.insurance_policy_name.as_deref(), "firearm")?;

        let input = FirearmInput {
            make,
            model,
            serial_number: raw.serial_number.clone(),
            no_serial_attested: parse_bool(&raw.no_serial_attested),
            caliber,
            firearm_type_id,
            nickname: raw.nickname.clone(),
            notes: raw.notes.clone(),
            accessories: raw.accessories.clone(),
            barrel_length_hundredths: parse_scaled_decimal(
                "barrel_length_in",
                &raw.barrel_length_in,
                2,
            )?,
            overall_length_hundredths: parse_scaled_decimal(
                "overall_length_in",
                &raw.overall_length_in,
                2,
            )?,
            weight_tenths_oz: parse_scaled_decimal("weight_oz", &raw.weight_oz, 1)?,
            capacity: parse_scaled_decimal("capacity", &raw.capacity, 0)?,
            finish: raw.finish.clone(),
            condition: raw.condition.as_deref().map(parse_condition).transpose()?,
            status,
            estimated_value: parse_whole_dollars("estimated_value", &raw.estimated_value)?,
            // 023 FR-021: a blank value date follows 023 FR-002 in the save.
            value_updated_on: parse_import_date("value_updated", &raw.value_updated)?,
            verified_on: parse_import_date("last_verified", &raw.last_verified)?,
            acquisition_type,
            acquisition_source: raw.acquisition_source.clone(),
            // 029 FR-012: made when the row is saved (`location_id`), never while it is parsed.
            storage_location_id: None,
            acquisition_date: parse_import_date("acquisition_date", &raw.acquisition_date)?,
            acquisition_price: parse_whole_dollars("acquisition_price", &raw.acquisition_price)?,
            disposition_type,
            disposition_recipient: raw.disposition_recipient.clone(),
            disposition_date: parse_import_date("disposition_date", &raw.disposition_date)?,
            disposition_price: parse_whole_dollars("disposition_price", &raw.disposition_price)?,
            insurance_policy_id,
            scheduled_coverage_amount: parse_whole_dollars(
                "scheduled_coverage_amount",
                &raw.scheduled_coverage_amount,
            )?,
            // specs/002-firearm-identification: origin gating (importer,
            // country, original marks disallowed by the row's origin) is
            // enforced below by the same `validate_firearm_input` call
            // `condition`/`status` already go through, so no separate check
            // is needed here (002 FR-014).
            origin: raw.origin.as_deref().map(parse_origin).transpose()?,
            year_of_manufacture: parse_scaled_decimal(
                "year_of_manufacture",
                &raw.year_of_manufacture,
                0,
            )?,
            country_of_manufacture: raw.country_of_manufacture.clone(),
            importer_name: raw.importer_name.clone(),
            original_make: raw.original_make.clone(),
            original_model: raw.original_model.clone(),
            original_serial_number: raw.original_serial_number.clone(),
            cartridge: raw.cartridge.clone(),
            action_type_id,
            registration_class_id,
            registration_form: raw.registration_form.clone(),
            // Read as `acquisition_date` is (018 FR-001), then checked by
            // `validate_firearm_input`'s `checked_date`.
            registration_approved: parse_import_date(
                "registration_approved",
                &raw.registration_approved,
            )?,
            registered_to: raw.registered_to.clone(),
            // The row's mounted_on is resolved once every row is settled
            // (006 research.md §18), never while it is parsed.
            mounted_on: None,
        };

        // 005 FR-022: fields the type doesn't have come first, so a Suppressor
        // row with an action is never reported as "allowed".
        firearm_ops::check_fields_apply(conn, &input).map_err(|e| row_message(&e))?;
        firearm_ops::check_action_allowed(conn, firearm_type_id, action_type_id)
            .map_err(|e| format!("action_type: {}", e.message))?;
        validate_firearm_input(&input, None).map_err(|e| row_message(&e))?;
        Ok(input)
    }

    /// Parses and validates one raw accessory row into an `AccessoryInput`
    /// and its kind's name, resolving `kind` and `insurance_policy_name` by
    /// lookup (006 FR-024). A human-readable `Err` message, as `parse_row`.
    fn parse_accessory_row(
        conn: &Connection,
        policies: &PolicyNames,
        raw: &RawAccessoryRow,
    ) -> Result<(AccessoryInput, String), String> {
        let wanted = raw.kind.clone().ok_or("kind: Choose a kind.")?;
        let make = raw.make.clone().ok_or("Missing required field: make")?;
        let model = raw.model.clone().ok_or("Missing required field: model")?;
        // By name among every kind, offered or not, ignoring letter case and
        // surrounding whitespace.
        let (accessory_kind_id, kind_name): (i64, String) = conn
            .query_row(
                "SELECT id, name FROM accessory_kinds WHERE name = :name COLLATE NOCASE",
                named_params! { ":name": wanted.trim() },
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|e| db_row_error("kind", e))?
            .ok_or_else(|| format!("kind: unknown kind {wanted:?}"))?;

        let status = match raw.status.as_deref().map(str::to_lowercase).as_deref() {
            None | Some("") | Some("active") => FirearmStatus::Active,
            Some("disposed") => FirearmStatus::Disposed,
            Some(other) => return Err(format!("Unknown status: {other}")),
        };
        let disposition_type =
            raw.disposition_type.as_deref().map(parse_disposition_type).transpose()?;
        let acquisition_type =
            raw.acquisition_type.as_deref().map(parse_acquisition_type).transpose()?;
        let insurance_policy_id =
            policy_for_row(conn, policies, raw.insurance_policy_name.as_deref(), "accessory")?;

        let input = AccessoryInput {
            accessory_kind_id,
            make,
            model,
            serial_number: raw.serial_number.clone(),
            caliber: raw.caliber.clone(),
            cartridge: raw.cartridge.clone(),
            notes: raw.notes.clone(),
            status,
            estimated_value: parse_whole_dollars("estimated_value", &raw.estimated_value)?,
            // 023 FR-021: a blank value date follows 023 FR-002 in the save.
            value_updated_on: parse_import_date("value_updated", &raw.value_updated)?,
            verified_on: parse_import_date("last_verified", &raw.last_verified)?,
            acquisition_type,
            acquisition_source: raw.acquisition_source.clone(),
            // 029 FR-012: made when the row is saved (`location_id`), never while it is parsed.
            storage_location_id: None,
            acquisition_date: parse_import_date("acquisition_date", &raw.acquisition_date)?,
            acquisition_price: parse_whole_dollars("acquisition_price", &raw.acquisition_price)?,
            disposition_type,
            disposition_recipient: raw.disposition_recipient.clone(),
            disposition_date: parse_import_date("disposition_date", &raw.disposition_date)?,
            disposition_price: parse_whole_dollars("disposition_price", &raw.disposition_price)?,
            insurance_policy_id,
            scheduled_coverage_amount: parse_whole_dollars(
                "scheduled_coverage_amount",
                &raw.scheduled_coverage_amount,
            )?,
            mounted_on: None,
        };
        validate_accessory_input(&input, None).map_err(|e| row_message(&e))?;
        Ok((input, kind_name))
    }

    /// Why a row did not land: a message for the report, or an error that
    /// stops the whole import.
    enum Fail {
        Row(String),
        Fatal(CommandError),
    }

    impl From<String> for Fail {
        fn from(message: String) -> Self {
            Self::Row(message)
        }
    }

    impl From<&str> for Fail {
        fn from(message: &str) -> Self {
            Self::Row(message.to_owned())
        }
    }

    impl From<CommandError> for Fail {
        fn from(error: CommandError) -> Self {
            Self::Fatal(error)
        }
    }

    /// Where a row ended up.
    enum Landed {
        Created {
            record: Target,
            /// The original-marks warning of a firearm (002 FR-009).
            warning: Option<String>,
        },
        Conflict {
            existing: Target,
            input: PendingInput,
            duplicate_allowed: bool,
            make: String,
            model: String,
            serial_number: Option<String>,
            kind_name: Option<String>,
            policy: Option<PolicyConflictLabel>,
            /// 029 FR-012: the location names the row gives, made when it
            /// overwrites or is added.
            locations: Vec<String>,
        },
    }

    impl Landed {
        /// The record or policy the row became or matched.
        fn target(&self) -> Target {
            match self {
                Landed::Created { record, .. } => *record,
                Landed::Conflict { existing, .. } => *existing,
            }
        }
    }

    /// A row that was created or matched, with what the report needs of it.
    struct Imported {
        uid: Option<String>,
        settled: Settled,
        mounted_on: Option<String>,
        /// 029 FR-012: the row's `storage_location` cell, which a mounted row
        /// is told doesn't apply when it differs from its host's.
        location_cell: Option<String>,
        landed: Landed,
    }

    /// 006 FR-022: the row's identifier, trimmed and lowercased, or the row
    /// error it earns: malformed, or used by an earlier row of either table.
    fn row_record_id(
        cell: Option<&str>,
        seen: &HashMap<String, (ImportTable, usize)>,
    ) -> Result<Option<String>, String> {
        let Some(cell) = cell else {
            return Ok(None);
        };
        let uid = record_id::parse(cell)
            .ok_or_else(|| format!("record_id: \"{cell}\" is not a record ID"))?;
        match seen.get(&uid) {
            Some((table, row)) => {
                Err(format!("record_id: {uid} is also used by {}, row {row}", table.heading()))
            }
            None => Ok(Some(uid)),
        }
    }

    /// The record of `table`'s kind that holds `uid`, if any; one of another
    /// kind is a row error (006 contracts/spreadsheet-format.md "Record ID",
    /// 016 contracts/spreadsheet-format.md "Record ID").
    fn matched_by_record_id(
        conn: &Connection,
        table: ImportTable,
        uid: Option<&str>,
    ) -> Result<Option<i64>, Fail> {
        let Some(uid) = uid else {
            return Ok(None);
        };
        let owner = crate::services::import_matching::find_by_record_id(conn, uid)?;
        match (table, owner) {
            (_, None) => Ok(None),
            (ImportTable::Firearms, Some(RecordIdOwner::Record(RecordRef::Firearm(id))))
            | (ImportTable::Accessories, Some(RecordIdOwner::Record(RecordRef::Accessory(id))))
            | (ImportTable::Policies, Some(RecordIdOwner::Policy(id))) => Ok(Some(id)),
            (_, Some(RecordIdOwner::Record(RecordRef::Firearm(_)))) => {
                Err(format!("record_id: {uid} belongs to a firearm").into())
            }
            (_, Some(RecordIdOwner::Record(RecordRef::Accessory(_)))) => {
                Err(format!("record_id: {uid} belongs to an accessory").into())
            }
            (_, Some(RecordIdOwner::Policy(_))) => {
                Err(format!("record_id: {uid} belongs to an insurance policy").into())
            }
        }
    }

    fn import_firearm_row(
        conn: &Connection,
        snapping: &Snapping,
        policies: &PolicyNames,
        raw: &RawImportRow,
        seen: &HashMap<String, (ImportTable, usize)>,
    ) -> Result<Imported, Fail> {
        let uid = row_record_id(raw.record_id.as_deref(), seen)?;
        let by_id = matched_by_record_id(conn, ImportTable::Firearms, uid.as_deref())?;
        let (row, settled) = settle_row(snapping, raw)?;
        let mut input = parse_row(conn, policies, &row)?;
        let locations = location_cell("storage_location", row.storage_location.as_deref())?
            .into_iter()
            .collect::<Vec<_>>();
        // The identifier first, then 001's make, model and serial number.
        let existing = match by_id {
            Some(id) => Some(id),
            None => crate::services::import_matching::find_match(
                conn,
                &input.make,
                &input.model,
                input.serial_number.as_deref(),
                input.no_serial_attested,
                input.year_of_manufacture,
            )?,
        };
        let mounted_on = raw.mounted_on.clone();
        let location_cell = raw.storage_location.clone();
        if let Some(id) = existing {
            return Ok(Imported {
                uid,
                settled,
                mounted_on,
                location_cell,
                landed: Landed::Conflict {
                    existing: Target::Record(RecordRef::Firearm(id)),
                    duplicate_allowed: firearm_ops::check_uniqueness(conn, None, &input).is_ok(),
                    make: input.make.clone(),
                    model: input.model.clone(),
                    serial_number: input.serial_number.clone(),
                    kind_name: None,
                    policy: None,
                    locations,
                    input: PendingInput::Firearm(Box::new(input)),
                },
            });
        }
        input.storage_location_id = own_location(conn, mounted_on.as_deref(), &locations)?;
        match firearm_ops::create_firearm(conn, &input, true, uid.as_deref()) {
            Ok(created) => {
                let warning = original_marks_warning(conn, &created)?;
                Ok(Imported {
                    uid,
                    settled,
                    mounted_on,
                    location_cell,
                    landed: Landed::Created {
                        record: Target::Record(RecordRef::Firearm(created.id)),
                        warning,
                    },
                })
            }
            // Rules that need the rest of the collection to judge
            // (nickname/identity uniqueness) fail one row, not the whole
            // import (001 FR-020).
            Err(e) if e.code == "VALIDATION_ERROR" => Err(Fail::Row(row_message(&e))),
            Err(e) => Err(Fail::Fatal(e)),
        }
    }

    fn import_accessory_row(
        conn: &Connection,
        snapping: &Snapping,
        policies: &PolicyNames,
        raw: &RawAccessoryRow,
        seen: &HashMap<String, (ImportTable, usize)>,
    ) -> Result<Imported, Fail> {
        let uid = row_record_id(raw.record_id.as_deref(), seen)?;
        let by_id = matched_by_record_id(conn, ImportTable::Accessories, uid.as_deref())?;
        let (row, settled) = settle_accessory_row(snapping, raw)?;
        let (mut input, kind_name) = parse_accessory_row(conn, policies, &row)?;
        let locations = location_cell("storage_location", row.storage_location.as_deref())?
            .into_iter()
            .collect::<Vec<_>>();
        let mounted_on = raw.mounted_on.clone();
        let location_cell = raw.storage_location.clone();
        // An accessory has no key but its identifier: no match means new.
        if let Some(id) = by_id {
            return Ok(Imported {
                uid,
                settled,
                mounted_on,
                location_cell,
                landed: Landed::Conflict {
                    existing: Target::Record(RecordRef::Accessory(id)),
                    duplicate_allowed: true,
                    make: input.make.clone(),
                    model: input.model.clone(),
                    serial_number: input.serial_number.clone(),
                    kind_name: Some(kind_name),
                    policy: None,
                    locations,
                    input: PendingInput::Accessory(Box::new(input)),
                },
            });
        }
        input.storage_location_id = own_location(conn, mounted_on.as_deref(), &locations)?;
        match accessory_ops::create_accessory(conn, &input, uid.as_deref()) {
            Ok(created) => Ok(Imported {
                uid,
                settled,
                mounted_on,
                location_cell,
                landed: Landed::Created {
                    record: Target::Record(RecordRef::Accessory(created.id)),
                    warning: None,
                },
            }),
            Err(e) if e.code == "VALIDATION_ERROR" => Err(Fail::Row(row_message(&e))),
            Err(e) => Err(Fail::Fatal(e)),
        }
    }

    fn location_name(conn: &Connection, id: i64) -> rusqlite::Result<String> {
        conn.query_row(
            "SELECT name FROM storage_locations WHERE id = :id",
            named_params! { ":id": id },
            |row| row.get(0),
        )
    }

    /// 029 FR-012: the name a cell gives a location, trimmed; blank is none. It
    /// follows the form's rules, or the row fails. The location itself is made
    /// by `location_id` when the row is saved, so a row that is kept, skipped
    /// or failed leaves none behind.
    fn location_cell(column: &str, cell: Option<&str>) -> Result<Option<String>, String> {
        let Some(name) = cell.map(str::trim).filter(|name| !name.is_empty()) else {
            return Ok(None);
        };
        check_location_name(name).map_err(|message| format!("{column}: {message}"))?;
        Ok(Some(name.to_owned()))
    }

    /// 029 FR-012: the location a name gives, ignoring A to Z case, or one made
    /// for it with no notes when none has the name.
    fn location_id(conn: &Connection, name: &str) -> Result<i64, CommandError> {
        let found: Option<i64> = conn
            .query_row(
                "SELECT id FROM storage_locations WHERE trim(name) = :name COLLATE NOCASE",
                named_params! { ":name": name },
                |row| row.get(0),
            )
            .optional()
            .map_err(CommandError::from_db)?;
        if let Some(id) = found {
            return Ok(id);
        }
        conn.execute(
            "INSERT INTO storage_locations (uid, name, notes, created_at, updated_at)
             VALUES (:uid, :name, NULL, datetime('now'), datetime('now'))",
            named_params! { ":uid": crate::services::record_id::generate(), ":name": name },
        )
        .map_err(CommandError::from_db)?;
        Ok(conn.last_insert_rowid())
    }

    /// 029 FR-012: the names a policy row's cell gives, one to a line; blank
    /// lines and repeats are ignored.
    fn policy_locations(cell: &Option<String>) -> Result<Vec<String>, String> {
        let mut names: Vec<String> = Vec::new();
        for line in cell.as_deref().unwrap_or_default().lines() {
            if let Some(name) = location_cell("covered_storage_locations", Some(line))?
                && !names.iter().any(|seen| seen.eq_ignore_ascii_case(&name))
            {
                names.push(name);
            }
        }
        Ok(names)
    }

    /// 029 FR-012: the location a record row's own cell gives. A row that
    /// names a host (`mounted_on`) makes none yet: `resolve_mounts` does when
    /// the mount fails, since a mounted record is where its host is.
    fn own_location(
        conn: &Connection,
        mounted_on: Option<&str>,
        locations: &[String],
    ) -> Result<Option<i64>, CommandError> {
        match (mounted_on, locations.first()) {
            (None, Some(name)) => location_id(conn, name).map(Some),
            _ => Ok(None),
        }
    }

    /// 029 FR-012: the locations the names give, made when they are new.
    fn location_ids(conn: &Connection, names: &[String]) -> Result<Vec<i64>, CommandError> {
        names.iter().map(|name| location_id(conn, name)).collect()
    }

    /// 029 FR-012: one row of the Storage locations table. A name no location
    /// has makes one, with the row's notes; one a location has changes
    /// nothing, and says so when the notes differ. `names` holds the earlier
    /// rows' names, since a second row for one name is an error.
    fn import_location_row(
        conn: &Connection,
        raw: &RawStorageLocationRow,
        names: &mut HashSet<String>,
    ) -> Result<(bool, Option<String>), Fail> {
        let name = raw.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
        let name = name.ok_or("storage_location_name: Name is required.")?;
        check_location_name(name).map_err(|m| format!("storage_location_name: {m}"))?;
        if !names.insert(name.to_lowercase()) {
            return Err(Fail::Row(format!(
                "storage_location_name: {name} is also named by an earlier row."
            )));
        }
        let notes = raw.notes.as_deref().map(str::trim).filter(|notes| !notes.is_empty());
        let input = StorageLocationInput { name: name.to_owned(), notes: notes.map(str::to_owned) };
        validate_storage_location_input(&input).map_err(|e| Fail::Row(row_message(&e)))?;
        let existing: Option<(i64, Option<String>)> = conn
            .query_row(
                "SELECT id, notes FROM storage_locations WHERE trim(name) = :name COLLATE NOCASE",
                named_params! { ":name": name },
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(CommandError::from_db)?;
        if let Some((_, stored)) = existing {
            let differs = notes.is_some() && notes != stored.as_deref().map(str::trim);
            return Ok((
                false,
                differs.then(|| format!("{name} already exists, so its notes weren't changed.")),
            ));
        }
        conn.execute(
            "INSERT INTO storage_locations (uid, name, notes, created_at, updated_at)
             VALUES (:uid, :name, :notes, datetime('now'), datetime('now'))",
            named_params! {
                ":uid": crate::services::record_id::generate(),
                ":name": input.name,
                ":notes": input.notes,
            },
        )
        .map_err(CommandError::from_db)?;
        Ok((true, None))
    }

    /// 016 FR-008 to FR-010: one policy row. It matches an existing policy by
    /// its record identifier, else by its name, and a match is a conflict
    /// that can be kept or replaced, never duplicated. Otherwise it is saved
    /// through the policy form's own checks, keeping the row's identifier.
    fn import_policy_row(
        conn: &Connection,
        raw: &RawPolicyRow,
        seen: &HashMap<String, (ImportTable, usize)>,
    ) -> Result<Imported, Fail> {
        let uid = row_record_id(raw.record_id.as_deref(), seen)?;
        let by_id = matched_by_record_id(conn, ImportTable::Policies, uid.as_deref())?;
        let locations = policy_locations(&raw.covered_storage_locations)?;
        let mut input = parse_policy_row(raw, vec![0; locations.len()])?;
        let existing = match by_id {
            Some(id) => Some(id),
            None => conn
                .query_row(POLICY_LOOKUP_SQL, named_params! { ":name": input.name }, |row| {
                    row.get(0)
                })
                .optional()
                .map_err(CommandError::from_db)?,
        };
        if let Some(id) = existing {
            return Ok(Imported {
                uid,
                settled: Settled::default(),
                mounted_on: None,
                location_cell: None,
                landed: Landed::Conflict {
                    existing: Target::Policy(id),
                    duplicate_allowed: false,
                    make: String::new(),
                    model: String::new(),
                    serial_number: None,
                    kind_name: None,
                    policy: Some(PolicyConflictLabel {
                        name: input.name.clone(),
                        insurance_company: input.insurance_company.clone(),
                        policy_number: input.policy_number.clone(),
                    }),
                    locations,
                    input: PendingInput::Policy(Box::new(input)),
                },
            });
        }
        input.storage_location_ids = location_ids(conn, &locations)?;
        match insurance_ops::create_policy_with_uid(conn, &input, uid.as_deref()) {
            Ok(created) => Ok(Imported {
                uid,
                settled: Settled::default(),
                mounted_on: None,
                location_cell: None,
                landed: Landed::Created { record: Target::Policy(created.id), warning: None },
            }),
            // The name another policy has, or a blanket overlap: one row
            // fails, not the import (001 FR-020).
            Err(e) if e.code == "VALIDATION_ERROR" => Err(Fail::Row(row_message(&e))),
            Err(e) => Err(Fail::Fatal(e)),
        }
    }

    /// A mount to make once every row is settled (006 research.md §18).
    struct MountRequest {
        table: ImportTable,
        row: usize,
        /// The record the row became (or, for a conflict, the one it
        /// changed).
        record: RecordRef,
        cell: String,
        /// 029 FR-012: the row's `storage_location` cell.
        location_cell: Option<String>,
        /// How many records the run had saved with this row's: the mount is
        /// for a row that stayed saved only when this many are committed.
        saved_at: u64,
        remount: Option<Remount>,
    }

    /// 038 FR-006: a mount by label made again, now the label names a
    /// duplicate.
    struct Remount {
        uid: String,
        left_on: Option<RecordRef>,
        was_named: RecordRef,
        /// The warning the mount already gave.
        warning: Option<String>,
    }

    /// 038 FR-006: a label whose one row was added as a duplicate names the new
    /// record. Returns the mounts already made by those labels, to make again.
    /// `duplicated` holds each such row's new record and its `saved_at`.
    fn rename_labels(
        outcomes: &mut Outcomes,
        duplicated: &HashMap<(ImportTable, usize), (RecordRef, u64)>,
    ) -> Vec<MountRequest> {
        let mut renamed = HashMap::new();
        for (label, rows) in &mut outcomes.labels {
            // A label two rows share names neither.
            if let [row] = rows.as_mut_slice()
                && let Some(&(new, saved_at)) = duplicated.get(&(row.table, row.row))
                && let Some(was_named) = row.record.replace(new)
            {
                renamed.insert(label.as_str(), (was_named, saved_at));
            }
        }
        outcomes
            .label_mounts
            .iter()
            .filter_map(|mount| {
                let &(was_named, saved_at) = renamed.get(label_key(&mount.cell).as_str())?;
                Some(MountRequest {
                    table: mount.table,
                    row: mount.row,
                    record: mount.record,
                    cell: mount.cell.clone(),
                    location_cell: mount.location_cell.clone(),
                    saved_at,
                    remount: Some(Remount {
                        uid: mount.uid.clone(),
                        left_on: mount.left_on,
                        was_named,
                        warning: mount.warning.clone(),
                    }),
                })
            })
            .collect()
    }

    /// The name a warning gives a record: its make and model.
    fn record_name(label: &RecordLabel) -> String {
        format!("{} {}", label.make, label.model)
    }

    /// Every record's identifier, and which records are active, from two
    /// scans, so resolving a sheet's mounts asks nothing per row.
    fn record_index(
        conn: &Connection,
    ) -> Result<(HashMap<String, RecordRef>, HashSet<RecordRef>), CommandError> {
        let mut by_uid = HashMap::new();
        let mut active = HashSet::new();
        for firearms in [true, false] {
            let table = if firearms { "firearms" } else { "accessories" };
            let mut stmt = conn
                .prepare(&format!("SELECT uid, id, status = 'active' FROM {table}"))
                .map_err(CommandError::from_db)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, bool>(2)?))
                })
                .map_err(CommandError::from_db)?;
            for row in rows {
                let (uid, id, is_active) = row.map_err(CommandError::from_db)?;
                let record =
                    if firearms { RecordRef::Firearm(id) } else { RecordRef::Accessory(id) };
                by_uid.insert(uid, record);
                if is_active {
                    active.insert(record);
                }
            }
        }
        Ok((by_uid, active))
    }

    /// 038 FR-005 to FR-007: the record the one row labelled `cell` is, or why
    /// there isn't one.
    fn label_host(outcomes: &Outcomes, cell: &str) -> Result<RecordRef, String> {
        let rows = outcomes.labels.get(&label_key(cell)).map_or(&[][..], Vec::as_slice);
        match rows {
            [] => Err("it isn't a record ID, and no row of this import has this label.".to_owned()),
            [LabelRow { record: Some(record), .. }] => Ok(*record),
            [LabelRow { table, row, .. }] => Err(format!(
                "the row with this label wasn't imported ({}, row {row}).",
                table.heading()
            )),
            [first, second, rest @ ..] => Err(format!(
                "more than one row has this label ({}, row {}, {}, row {}{}).",
                first.table.heading(),
                first.row,
                second.table.heading(),
                second.row,
                if rest.is_empty() { String::new() } else { format!(" and {} more", rest.len()) },
            )),
        }
    }

    /// 006 research.md §18: makes each request's mount, in the order given. A
    /// mount that can't be made never fails the row: the record stays
    /// unmounted and a warning names the row and the reason. The graph is
    /// loaded once and kept current, so each mount is checked against the
    /// ones before it. `before_each` is called before each mount, and its
    /// error (a stop) ends the mounting. Returns how many of the warnings
    /// left a record unmounted.
    fn resolve_mounts(
        conn: &Connection,
        requests: &[MountRequest],
        outcomes: &mut Outcomes,
        warnings: &mut Vec<RowError>,
        replaced: &mut Vec<RowError>,
        before_each: &mut dyn FnMut() -> Result<(), CommandError>,
    ) -> Result<usize, CommandError> {
        if requests.is_empty() {
            return Ok(0);
        }
        let mut graph = MountGraph::load(conn)?;
        let (by_uid, active) = record_index(conn)?;
        let uid_of: HashMap<RecordRef, &String> =
            by_uid.iter().map(|(uid, record)| (*record, uid)).collect();
        let mut unmounted = 0;
        for request in requests {
            before_each()?;
            if let Some(remount) = &request.remount {
                // Only a record still where the import left it moves.
                if uid_of.get(&request.record) != Some(&&remount.uid)
                    || graph.host_of(request.record) != remount.left_on
                {
                    continue;
                }
                if remount.left_on == Some(remount.was_named) {
                    mounts::set_mount(conn, &graph, request.record, None, "mountedOn")?;
                    graph.place(request.record, None);
                }
            }
            let host_cell = &request.cell;
            let mut location_note = None;
            let failure: Option<String> = 'attempt: {
                // An ID first, as before (038 FR-005); any other text is a label.
                let host_name;
                let host = if let Some(host_id) = record_id::parse(host_cell) {
                    host_name = host_id.clone();
                    // The rows of this import first: a host row that matched an
                    // existing record counts as that record. Then the database.
                    let found = outcomes.by_uid.get(&host_id).or_else(|| by_uid.get(&host_id));
                    let Some(host) = found.copied() else {
                        break 'attempt Some(format!(
                            "Mounted on {host_id}: no firearm or accessory has this record ID."
                        ));
                    };
                    host
                } else {
                    host_name = host_cell.clone();
                    match label_host(outcomes, host_cell) {
                        Ok(host) => host,
                        Err(why) => break 'attempt Some(format!("Mounted on {host_cell}: {why}")),
                    }
                };
                if !active.contains(&host) {
                    break 'attempt Some(format!(
                        "Mounted on {host_name}: that {} is disposed.",
                        host.noun()
                    ));
                }
                if !active.contains(&request.record) {
                    break 'attempt Some(format!(
                        "Mounted on {host_name}: a disposed {} is never mounted.",
                        request.record.noun()
                    ));
                }
                if graph.would_loop(request.record, host) {
                    let name = mounts::label(conn, host)?
                        .map_or_else(|| host_name.clone(), |label| record_name(&label));
                    break 'attempt Some(format!(
                        "Mounted on {host_name}: it would be mounted on itself through {name}."
                    ));
                }
                match mounts::set_mount(conn, &graph, request.record, Some(host), "mountedOn") {
                    Ok(()) => {
                        graph.place(request.record, Some(host));
                        // 029 FR-012: it is where its host is, whatever its own cell says.
                        if let Some(cell) = request.location_cell.as_deref() {
                            let place = storage_locations::location_of(conn, request.record)?;
                            let host_place = match place {
                                Some(id) => {
                                    location_name(conn, id).map_err(CommandError::from_db)?
                                }
                                None => String::new(),
                            };
                            if !cell.trim().eq_ignore_ascii_case(host_place.trim()) {
                                location_note = Some(
                                    "storage_location: this record is mounted, so it is where \
                                     its host is."
                                        .to_owned(),
                                );
                            }
                        }
                        None
                    }
                    Err(e) if e.code == "VALIDATION_ERROR" => {
                        Some(format!("Mounted on {host_name}: {}", e.message))
                    }
                    Err(e) => return Err(e),
                }
            };
            let warning = failure
                .as_ref()
                .map(|message| format!("{message} Imported unmounted."))
                .or(location_note);
            if record_id::parse(host_cell).is_none()
                && let Some(uid) = uid_of.get(&request.record)
            {
                outcomes.label_mounts.push(LabelMount {
                    table: request.table,
                    row: request.row,
                    record: request.record,
                    uid: (*uid).clone(),
                    cell: host_cell.clone(),
                    location_cell: request.location_cell.clone(),
                    left_on: graph.host_of(request.record),
                    warning: warning.clone(),
                });
            }
            let given = request.remount.as_ref().and_then(|remount| remount.warning.as_ref());
            if warning.as_ref() != given {
                let entry = |message| RowError { table: request.table, row: request.row, message };
                replaced.extend(given.cloned().map(entry));
                if let Some(message) = warning {
                    unmounted += usize::from(failure.is_some());
                    warnings.push(entry(message));
                }
            }
            if failure.is_none() {
                continue;
            }
            // 029 FR-012: left unmounted, the record is where its own cell says
            // (unless it is still mounted on a host it had), so the location is made now.
            if let Some(name) = request.location_cell.as_deref().map(str::trim)
                && !name.is_empty()
                && mounts::host_of_record(conn, request.record)?.is_none()
            {
                let id = location_id(conn, name)?;
                storage_locations::set_location(conn, request.record, Some(id))?;
                storage_locations::spread(conn, request.record)?;
            }
        }
        Ok(unmounted)
    }

    /// Issue #56: fills in `mounted` for each conflict whose row would
    /// dispose of the record, once this import's own mounts are made, so
    /// the list is what replacing it would find. Each record's list is made
    /// once, however many rows match it, and the lists together stay within
    /// `MAX_MOUNTED_ENTRIES`, past which the import fails naming the file
    /// and sheet `source` gives (code scanning alert 81). `stop` is asked
    /// before each conflict.
    fn list_mounted(
        conn: &Connection,
        conflicts: &mut [ImportConflict],
        pending: &[PendingConflict],
        source: &dyn Fn(ImportTable) -> Place,
        stop: &dyn Fn() -> Result<(), CommandError>,
    ) -> Result<(), CommandError> {
        if !pending.iter().any(|p| p.new_input.disposition().is_some()) {
            return Ok(());
        }
        let graph = MountGraph::load(conn)?;
        let mut lists: HashMap<RecordRef, Vec<MountedEntry>> = HashMap::new();
        let mut listed = 0;
        for (conflict, pending) in conflicts.iter_mut().zip(pending) {
            debug_assert_eq!(conflict.conflict_id, pending.conflict_id);
            stop()?;
            // A policy row never disposes of anything.
            let (Some(_), Target::Record(existing)) =
                (pending.new_input.disposition(), pending.existing)
            else {
                continue;
            };
            let mounted = match lists.entry(existing) {
                Entry::Occupied(list) => list.into_mut(),
                Entry::Vacant(list) => {
                    list.insert(mounts::mounted_entries(conn, &graph, existing)?)
                }
            };
            listed += mounted.len();
            if listed > MAX_MOUNTED_ENTRIES {
                let (file, sheet) = source(conflict.table);
                return Err(CommandError::import_limit_exceeded(
                    &file,
                    sheet.as_deref(),
                    ImportLimit::MountedEntries,
                ));
            }
            conflict.mounted = mounted.clone();
        }
        Ok(())
    }

    /// An `overwrite`: a row that disposes of the record takes the dispose
    /// dialog's steps, unmounting it and everything on it and disposing of
    /// the records chosen with it (006 FR-014, issue #56). `save` saves the
    /// row.
    fn replace<T>(
        conn: &Connection,
        existing: RecordRef,
        new_input: &PendingInput,
        with_mounted: &[RecordRef],
        save: impl FnOnce() -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let Some(disposition) = new_input.disposition() else {
            return save();
        };
        let with: Vec<DisposeWith> =
            with_mounted.iter().map(|&record| DisposeWith { record, price: None }).collect();
        mount_ops::dispose_chain(conn, existing, disposition, &with, save)
    }

    /// How many rows an import, or a resolution of its conflicts, saves in
    /// one transaction (issue #96). A commit is a large part of what saving a
    /// row costs; what isn't committed yet is what a crash or a full disk
    /// loses. A stop, and so a sleep, waits for no more rows: it commits. The
    /// mounts made after the rows are committed as many at a time.
    pub const IMPORT_BATCH_ROWS: usize = 100;

    /// The transaction an import's rows are saved in. Each row stands or
    /// falls on its own inside it, and a stop or a failure commits the rows
    /// before it, so what is saved is whole rows (003 FR-037). Dropped open,
    /// it rolls back.
    struct Batch<'a> {
        conn: &'a Connection,
        open: Option<Transaction<'a>>,
        rows: usize,
        /// Records saved by the rows so far, committed or not.
        saved: u64,
        /// Those of them committed: what an error reports as saved.
        committed: u64,
        /// Told `committed` when a commit raises it.
        on_commit: &'a dyn Fn(u64),
    }

    impl<'a> Batch<'a> {
        fn new(conn: &'a Connection, on_commit: &'a dyn Fn(u64)) -> Self {
            Self { conn, open: None, rows: 0, saved: 0, committed: 0, on_commit }
        }

        /// SQLite rolls the whole transaction back after some errors (a full
        /// disk, an I/O error): the batch is then lost, and nothing more may
        /// be saved outside it.
        fn check_open(&self) -> Result<(), CommandError> {
            if self.open.is_some() && self.conn.is_autocommit() {
                log::error!("import: the database rolled back the rows not yet committed");
                return Err(CommandError::new("INTERNAL_ERROR", "An unexpected error occurred."));
            }
            Ok(())
        }

        fn begin(&mut self) -> Result<(), CommandError> {
            self.check_open()?;
            if self.open.is_none() {
                self.open = Some(self.conn.unchecked_transaction().map_err(CommandError::from_db)?);
            }
            Ok(())
        }

        /// Runs one row's saves in the batch, all of them or none.
        fn row<T>(
            &mut self,
            body: impl FnOnce() -> Result<T, CommandError>,
        ) -> Result<T, CommandError> {
            self.begin()?;
            mounts::atomically(self.conn, body)
        }

        /// [`row`](Self::row) for a row of the file: only a failure of the
        /// whole run is an error to roll back.
        fn import_row(
            &mut self,
            body: impl FnOnce() -> Result<Imported, Fail>,
        ) -> Result<Imported, Fail> {
            // A row that fails leaves nothing behind it, a storage location
            // only it named included (029 FR-012).
            const ROW_FAILED: &str = "IMPORT_ROW_FAILED";
            match self.row(|| match body() {
                Ok(imported) => Ok(imported),
                Err(Fail::Row(message)) => Err(CommandError::new(ROW_FAILED, message)),
                Err(Fail::Fatal(e)) => Err(e),
            }) {
                Ok(imported) => Ok(imported),
                Err(e) if e.code == ROW_FAILED => Err(Fail::Row(e.message)),
                Err(e) => Err(Fail::Fatal(e)),
            }
        }

        /// Ends a row, `saved` records now saved in all, and commits a full
        /// batch.
        fn end_row(&mut self, saved: u64) -> Result<(), CommandError> {
            self.saved = saved;
            self.rows += 1;
            if self.rows < IMPORT_BATCH_ROWS {
                return Ok(());
            }
            self.commit().map_err(|e| e.with_imported_count(self.committed))
        }

        fn commit(&mut self) -> Result<(), CommandError> {
            self.check_open()?;
            let Some(transaction) = self.open.take() else { return Ok(()) };
            self.rows = 0;
            transaction.commit().map_err(CommandError::from_db)?;
            if self.saved > self.committed {
                self.committed = self.saved;
                (self.on_commit)(self.committed);
            }
            Ok(())
        }

        /// Called before each mount: commits a full batch, and sees that one
        /// is open for the mount.
        fn next_mount(&mut self) -> Result<(), CommandError> {
            self.end_row(self.saved)?;
            self.begin()
        }

        /// The run ends on `error`: the rows before it are committed, if the
        /// database still can, and the error says how many are saved.
        fn end_on(&mut self, error: CommandError) -> CommandError {
            // The first error is the one to report.
            if let Err(e) = self.commit() {
                log::error!("import: could not commit the rows before the failure: {}", e.code);
            }
            error.with_imported_count(self.committed)
        }

        /// Issue #303: the run ended on `error` (not a stop) after
        /// [`end_on`](Self::end_on) committed what it could. A row saved
        /// without its mount is left unmounted, and an overwritten record
        /// has lost the one it had, so the mounts of the rows that stayed
        /// saved are made all the same, as far as the database still lets
        /// them. The first error is the one to report, and a lost drive is
        /// left alone.
        fn mount_saved_rows(
            &mut self,
            requests: &mut Vec<MountRequest>,
            outcomes: &mut Outcomes,
            error: CommandError,
        ) -> CommandError {
            if error.code == CommandError::DATABASE_UNAVAILABLE {
                return error;
            }
            // A transaction SQLite rolled back is gone: this starts afresh.
            if self.conn.is_autocommit() {
                self.open = None;
                self.rows = 0;
                self.saved = self.committed;
            }
            // A row rolled back with its batch has no record to mount.
            requests.retain(|request| request.saved_at <= self.committed);
            let mut unmounted = Vec::new();
            let conn = self.conn;
            let made = resolve_mounts(
                conn,
                requests,
                outcomes,
                &mut unmounted,
                &mut Vec::new(),
                &mut || self.next_mount(),
            );
            let committed = self.commit();
            if let Err(e) = made.and(committed) {
                log::error!(
                    "import: could not mount the rows saved before the failure: {}",
                    e.code
                );
            }
            error
        }

        /// The rows' saving is stopped: the rows done are committed, and the
        /// stop says how many are saved. A commit that fails is the error.
        fn stop(&mut self) -> CommandError {
            match self.commit() {
                Ok(()) => CommandError::operation_stopped(
                    OperationKind::Import,
                    Some(self.committed),
                    None,
                ),
                Err(e) => e.with_imported_count(self.committed),
            }
        }
    }

    /// The report being built, and what a landed row adds to it.
    struct Run {
        session_id: String,
        imported_count: usize,
        imported_accessory_count: usize,
        imported_policy_count: usize,
        imported_storage_location_count: usize,
        row_errors: Vec<RowError>,
        conflicts: Vec<ImportConflict>,
        pending: Vec<PendingConflict>,
        warnings: Vec<RowError>,
        derived_calibers: Vec<DerivedCaliberReport>,
        snapped_values: Vec<SnappedValue>,
        /// Identifier to the table and row that settled with it.
        seen: HashMap<String, (ImportTable, usize)>,
        mount_requests: Vec<MountRequest>,
        outcomes: Outcomes,
    }

    impl Run {
        fn table_label(table: ImportTable) -> &'static str {
            match table {
                ImportTable::Firearms => "firearms",
                ImportTable::Accessories => "accessories",
                ImportTable::Policies => "policies",
                ImportTable::StorageLocations => "storage-locations",
            }
        }

        /// What one row of the Storage locations table adds to the report
        /// (029 FR-012): the location it made, and a note that one it names
        /// already exists with other notes.
        fn land_location(
            &mut self,
            row: usize,
            result: Result<(bool, Option<String>), Fail>,
        ) -> Result<(), CommandError> {
            let table = ImportTable::StorageLocations;
            match result {
                Err(Fail::Fatal(e)) => return Err(e),
                Err(Fail::Row(message)) => self.row_errors.push(RowError { table, row, message }),
                Ok((created, note)) => {
                    if created {
                        self.imported_storage_location_count += 1;
                    }
                    if let Some(message) = note {
                        self.warnings.push(RowError { table, row, message });
                    }
                }
            }
            Ok(())
        }

        /// 038 FR-002: counts a row's label before any row is saved, so one that
        /// two rows share is never taken for one row's, however far the import
        /// gets.
        fn add_label(&mut self, table: ImportTable, row: usize, label: Option<&str>) {
            if let Some(label) = label.map(label_key).filter(|label| !label.is_empty()) {
                let rows = self.outcomes.labels.entry(label).or_default();
                rows.push(LabelRow { table, row, record: None });
            }
        }

        /// 038 FR-006: the record a labelled row became or matched. A failed
        /// row keeps none, and a label two rows share names neither.
        fn note_label(&mut self, label: Option<&str>, result: &Result<Imported, Fail>) {
            if let Ok(imported) = result
                && let Target::Record(record) = imported.landed.target()
                && let Some(label) = label
                && let Some(rows) = self.outcomes.labels.get_mut(&label_key(label))
                && let [row] = rows.as_mut_slice()
            {
                row.record = Some(record);
            }
        }

        fn land(
            &mut self,
            table: ImportTable,
            row: usize,
            result: Result<Imported, Fail>,
        ) -> Result<(), CommandError> {
            let imported = match result {
                Err(Fail::Fatal(e)) => return Err(e),
                Err(Fail::Row(message)) => {
                    self.row_errors.push(RowError { table, row, message });
                    return Ok(());
                }
                Ok(imported) => imported,
            };
            if let Some(uid) = &imported.uid {
                self.seen.insert(uid.clone(), (table, row));
            }
            report(
                imported.settled,
                table,
                row,
                &mut self.snapped_values,
                &mut self.derived_calibers,
            );
            let mounted_on = imported.mounted_on;
            let location_cell = imported.location_cell;
            match imported.landed {
                Landed::Created { record, warning } => {
                    self.imported_count += 1;
                    match table {
                        ImportTable::Accessories => self.imported_accessory_count += 1,
                        ImportTable::Policies => self.imported_policy_count += 1,
                        ImportTable::Firearms | ImportTable::StorageLocations => {}
                    }
                    if let Some(message) = warning {
                        self.warnings.push(RowError { table, row, message });
                    }
                    if let (Some(cell), Target::Record(record)) = (mounted_on, record) {
                        self.mount_requests.push(MountRequest {
                            table,
                            row,
                            record,
                            cell,
                            location_cell,
                            saved_at: self.imported_count as u64,
                            remount: None,
                        });
                    }
                }
                Landed::Conflict {
                    existing,
                    input,
                    duplicate_allowed,
                    make,
                    model,
                    serial_number,
                    kind_name,
                    policy,
                    locations,
                } => {
                    let conflict_id =
                        format!("{}-{}-row-{row}", self.session_id, Self::table_label(table));
                    let existing_record = match existing {
                        Target::Record(record) => Some(record),
                        Target::Policy(_) => None,
                    };
                    // Only a firearm or accessory can be a mount's host.
                    if let (Some(uid), Some(record)) = (imported.uid, existing_record) {
                        self.outcomes.by_uid.insert(uid, record);
                    }
                    self.conflicts.push(ImportConflict {
                        conflict_id: conflict_id.clone(),
                        table,
                        row,
                        existing_record,
                        duplicate_allowed,
                        policy,
                        make,
                        model,
                        serial_number,
                        kind_name,
                        mounted: Vec::new(),
                    });
                    self.pending.push(PendingConflict {
                        conflict_id,
                        table,
                        row,
                        existing,
                        // Read once the run ends, where there is a connection.
                        existing_uid: String::new(),
                        new_input: input,
                        locations,
                        mounted_on,
                    });
                }
            }
            Ok(())
        }
    }

    /// Runs `import` on the files the user picked for it: the answers to
    /// `choose_import_files` held under `tokens` for session `id` (code
    /// scanning alert `paths/cwe-73` on `add_document_from_path`). A token
    /// that isn't one is refused with a fixed `VALIDATION_ERROR` before any
    /// file is looked at. A file's format is its extension's, as the chooser
    /// offered them.
    ///
    /// A pick is used up by an import that finishes. One that fails before
    /// saving a row puts the picks back, so the dialog's files can be imported
    /// again (008 contracts/ui.md §2); one that fails or is stopped after
    /// saving some (`details.importedCount`) uses them up as well, since
    /// importing them again would add those rows twice.
    pub fn import_chosen_files<T>(
        session: &Session,
        id: SessionId,
        tokens: &[String],
        import: impl FnOnce(Vec<ImportFile>) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut taken = Vec::new();
        let result = tokens
            .iter()
            .map(|token| {
                let file_path = session.take_pick(id, PickKind::ImportFile, token)?;
                taken.push((token.clone(), file_path.clone()));
                let xlsx = file_path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("xlsx"));
                let format = if xlsx { SpreadsheetFormat::Xlsx } else { SpreadsheetFormat::Csv };
                Ok(ImportFile { file_path, format })
            })
            .collect::<Result<Vec<_>, CommandError>>()
            .and_then(|files| {
                check_files(&files)?;
                import(files)
            });
        if result.as_ref().is_err_and(|e| e.imported_count().unwrap_or(0) == 0) {
            for (token, path) in taken {
                session.put_back_pick(id, PickKind::ImportFile, token, path);
            }
        }
        result
    }

    /// Runs `export` on the folder the user picked for it: the answer to
    /// `choose_export_folder` held under `token` for session `id` (code
    /// scanning alert `paths/cwe-73` on `export_collection_stoppable`). A
    /// token that isn't one is refused with a fixed `VALIDATION_ERROR`. The
    /// folder must be absolute and exist, as `backups::check_chosen_folder`
    /// asks of the upgrade's: an export never makes it. Inside a Flatpak one
    /// out of reach is `LOCATION_OUT_OF_REACH` first (011 FR-004).
    ///
    /// A pick is used up by an export that finishes. One that fails or is
    /// stopped leaves nothing behind (`export_collection_stoppable`) and puts
    /// the pick back, so the dialog's folder can be tried again.
    pub fn export_to_chosen_folder<T>(
        session: &Session,
        id: SessionId,
        token: &str,
        reach: &Reach,
        export: impl FnOnce(&Path) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let folder = session.take_pick(id, PickKind::ExportFolder, token)?;
        let result = (|| {
            if !folder.is_absolute() {
                return Err(no_such_folder());
            }
            let reached = reach.check(&folder, Need::WriteFolder)?;
            if !reached.is_dir() {
                return Err(no_such_folder());
            }
            export(&reached)
        })();
        if result.is_err() {
            session.put_back_pick(id, PickKind::ExportFolder, token.to_owned(), folder);
        }
        result
    }

    /// Asks in the native confirmation before an export goes to a folder on a
    /// network share (`on_network`), naming the folder and how many records
    /// the export holds; a Cancel exports nothing (`OPERATION_STOPPED`).
    /// Returns what it counted, for the export to write
    /// ([`records_to_write`]). An export to this computer's own drives asks
    /// nothing and returns `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn confirm_export_folder(
        session: &Session,
        id: SessionId,
        consent: &dyn Consent,
        folder: &Path,
        on_network: bool,
        scope: &str,
        filter: Option<&ListFirearmsInput>,
    ) -> Result<Option<ConfirmedExport>, CommandError> {
        if !on_network {
            return Ok(None);
        }
        let counted = session.read(id, |conn| {
            let records = export_records(conn, scope, filter)?;
            let uids = listed_uids(conn, &records)?;
            Ok(ConfirmedExport { records, uids })
        })?;
        let records = &counted.records;
        let request = ConsentRequest::NetworkExport {
            folder: folder.to_string_lossy().into_owned(),
            records: records.firearm_ids.len()
                + records.accessory_ids.len()
                + records.policy_ids.len(),
        };
        let answer = {
            let _paused = IdlePause::new(session);
            consent.ask(request)
        };
        if answer == ConsentAnswer::Cancel {
            let mut stopped = CommandError::operation_stopped(OperationKind::Export, None, None);
            stopped.message = "Nothing was exported.".to_owned();
            return Err(stopped);
        }
        Ok(Some(counted))
    }

    /// The records the export writes: those its confirmation counted whose
    /// ids still hold the same identifier, or, where nothing was asked, a
    /// listing made now. Call it in the read that writes the export.
    pub fn records_to_write(
        conn: &Connection,
        confirmed: Option<ConfirmedExport>,
        scope: &str,
        filter: Option<&ListFirearmsInput>,
    ) -> Result<ExportRecords, CommandError> {
        let Some(ConfirmedExport { mut records, uids }) = confirmed else {
            return export_records(conn, scope, filter);
        };
        let held = listed_uids(conn, &records)?;
        let lists = [&mut records.firearm_ids, &mut records.accessory_ids, &mut records.policy_ids];
        for ((ids, counted), held) in lists.into_iter().zip(&uids).zip(&held) {
            ids.retain(|id| held.get(id).is_some_and(|uid| counted.get(id) == Some(uid)));
        }
        Ok(records)
    }

    fn no_such_folder() -> CommandError {
        CommandError::new(
            "VALIDATION_ERROR",
            "That folder isn't there any more. Choose the folder to export to again.",
        )
    }

    /// 006 FR-022, 016 FR-007, 029 FR-012: the files of an import, checked
    /// before any is read: at least one, and at most four (a firearm, an
    /// accessory, a policy and a storage locations table).
    pub fn check_files(files: &[ImportFile]) -> Result<(), CommandError> {
        if files.is_empty() {
            return Err(CommandError::new("VALIDATION_ERROR", "Choose a file to import."));
        }
        if files.len() > 4 {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "Pick at most one firearm table, one accessory table, one policy table and one \
                 storage locations table: at most four files.",
            ));
        }
        Ok(())
    }

    /// The file a table was read from, and its sheet if it is named.
    type Place = (String, Option<String>);

    /// A table's rows and where they were read from.
    type Named<T> = Option<(Place, Vec<T>)>;

    /// The tables of one import, each with where it was read from, and the
    /// sheets it skipped.
    #[derive(Default)]
    struct Tables {
        firearms: Named<RawImportRow>,
        accessories: Named<RawAccessoryRow>,
        policies: Named<RawPolicyRow>,
        locations: Named<RawStorageLocationRow>,
        skipped: Vec<SkippedSheet>,
    }

    /// 006 FR-022, 016 FR-007: the tables read from the files
    /// (`import_reader::read_files`), as the firearm, accessory and policy
    /// tables, each with its source's name, and the workbook sheets that were
    /// no table (018 FR-011); stops with `VALIDATION_ERROR` naming the file
    /// (and the sheet) when two sheets hold the same table.
    fn collect_tables(tables: Vec<ReadTable>) -> Result<Tables, CommandError> {
        let mut collected = Tables::default();
        let same_table = |(file, sheet): &Place, second: &ReadTable, noun: &str| {
            CommandError::new(
                "VALIDATION_ERROR",
                format!(
                    "{} and {} both hold {noun}. Pick at most one firearm table, one accessory \
                     table, one policy table and one storage locations table.",
                    spreadsheet::source(file, sheet.as_deref()),
                    second.source(),
                ),
            )
        };
        for table in tables {
            let first = match &table.rows {
                TableRows::Firearms(_) => collected.firearms.as_ref().map(|(p, _)| (p, "firearms")),
                TableRows::Accessories(_) => {
                    collected.accessories.as_ref().map(|(p, _)| (p, "accessories"))
                }
                TableRows::Policies(_) => {
                    collected.policies.as_ref().map(|(p, _)| (p, "insurance policies"))
                }
                TableRows::StorageLocations(_) => {
                    collected.locations.as_ref().map(|(p, _)| (p, "storage locations"))
                }
                TableRows::Skipped(_) => None,
            };
            if let Some((first, noun)) = first {
                return Err(same_table(first, &table, noun));
            }
            let place = (table.file, table.sheet);
            match table.rows {
                TableRows::Firearms(rows) => collected.firearms = Some((place, rows)),
                TableRows::Accessories(rows) => collected.accessories = Some((place, rows)),
                TableRows::Policies(rows) => collected.policies = Some((place, rows)),
                TableRows::StorageLocations(rows) => collected.locations = Some((place, rows)),
                TableRows::Skipped(reason) => collected.skipped.push(SkippedSheet {
                    file: place.0,
                    sheet: place.1.unwrap_or_default(),
                    message: reason.notice(),
                }),
            }
        }
        Ok(collected)
    }

    /// The record identifier `record` has now (`NOT_FOUND` when it is gone).
    fn record_uid(conn: &Connection, record: Target) -> Result<String, CommandError> {
        let (table, id) = match record {
            Target::Record(RecordRef::Firearm(id)) => ("firearms", id),
            Target::Record(RecordRef::Accessory(id)) => ("accessories", id),
            Target::Policy(id) => ("insurance_policies", id),
        };
        conn.query_row(&format!("SELECT uid FROM {table} WHERE id = ?1"), [id], |row| row.get(0))
            .optional()
            .map_err(CommandError::from_db)?
            .ok_or_else(|| CommandError::not_found("That record no longer exists."))
    }

    /// [`import_collection_stoppable`] into the session's open database,
    /// holding its conflicts with that open and no other (issue #64).
    pub fn import_in_session(
        session: &Session,
        id: SessionId,
        tables: Vec<ReadTable>,
        on_progress: &mut dyn FnMut(usize, usize),
        is_canceled: &dyn Fn() -> bool,
        record_imported: &dyn Fn(u64),
    ) -> Result<ImportResult, CommandError> {
        session.write_open(id, |open| {
            import_collection_stoppable(
                &open.conn,
                tables,
                &open.imports,
                on_progress,
                is_canceled,
                record_imported,
            )
        })
    }

    /// Phase one of `import_collection`: reads the files without the
    /// session's lock (`import_reader::read_files`). The user's stop
    /// (`cancel_import`) is `OPERATION_STOPPED`; the session ending, or a
    /// sleep or quit beginning its close, is `DATABASE_CLOSED` (008 research.md
    /// §11).
    ///
    /// Inside a Flatpak each file is checked first (`Need::ReadFile`): one that
    /// can't be seen and lies outside reach refuses the whole import with
    /// `LOCATION_OUT_OF_REACH`, before the import helper starts (011 FR-004).
    /// `import_collection` takes the tables this reads, not paths.
    pub fn read_import_files(
        helper_exe: &Path,
        files: &[ImportFile],
        operation: &OperationGuard<'_>,
        session_is_current: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(&str, u64, u64),
        reach: &Reach,
    ) -> Result<Vec<ReadTable>, CommandError> {
        log::debug!("import: reading the files in the helper");
        let files = files
            .iter()
            .map(|file| {
                Ok(ImportFile {
                    file_path: reach.check(&file.file_path, Need::ReadFile)?,
                    format: file.format,
                })
            })
            .collect::<Result<Vec<_>, CommandError>>()?;
        read_files(
            helper_exe,
            &files,
            &|| operation.is_stopped_by_user(),
            // A stop that isn't the user's has begun a close, whose session
            // is not yet gone.
            &|| {
                session_is_current() && (!operation.is_canceled() || operation.is_stopped_by_user())
            },
            progress,
        )
    }

    /// `cancel_import`: the running import stops if it is still reading.
    pub fn cancel_import(operations: &Operations) {
        log::debug!("import: cancel asked for");
        operations.stop_by_user(OperationKind::Import);
    }

    /// [`resolve_import_conflicts`] against the session's open database, which
    /// finds only the imports made in this open: `NOT_FOUND` for one made in
    /// another database, or before this one was last opened or unlocked.
    ///
    /// Registered as the session's `Import` operation, so a lock, sleep or
    /// quit stops it between rows as it stops an import's saving, and the
    /// idle clock pauses meanwhile.
    pub fn resolve_in_session(
        session: &Session,
        id: SessionId,
        session_id: &str,
        resolutions: &[ConflictResolution],
        apply_to_remaining: Option<&str>,
    ) -> Result<ResolveResult, CommandError> {
        let operation = session.operations().begin(OperationKind::Import, None)?;
        session
            .write_open(id, |open| {
                resolve_import_conflicts_stoppable(
                    &open.conn,
                    &open.imports,
                    session_id,
                    resolutions,
                    apply_to_remaining,
                    &|| operation.is_canceled(),
                    &|saved| operation.record_done(saved),
                )
            })
            .inspect_err(|e| {
                if let Some(n) = e.details.as_ref().and_then(|d| d["undecidedCount"].as_u64()) {
                    operation.record_undecided(n);
                }
                if let Some(n) = e.details.as_ref().and_then(|d| d["unmountedCount"].as_u64()) {
                    operation.record_unmounted(n);
                }
            })
    }

    /// Each row is validated independently; a failing row is reported in
    /// `rowErrors` and does not block other rows (001 FR-020). A row matching
    /// an existing record, by identifier or, for a firearm, by `(make,
    /// model, serial_number)`, becomes a pending conflict (stored in
    /// `store`) rather than being silently applied.
    pub fn import_collection(
        conn: &Connection,
        tables: Vec<ReadTable>,
        store: &ImportSessionStore,
        on_progress: &mut dyn FnMut(usize, usize),
    ) -> Result<ImportResult, CommandError> {
        let never = || false;
        import_collection_stoppable(conn, tables, store, on_progress, &never, &|_| {})
    }

    /// [`import_collection`] on the tables the files hold, already read
    /// (`import_reader::read_files`, outside the session's lock), checking
    /// `is_canceled` between rows and
    /// reporting to `record_imported` how many rows are saved, after each
    /// commit. Rows are committed [`IMPORT_BATCH_ROWS`] at a time, and each
    /// is saved whole or not at all; a stop commits the rows before it, so it
    /// keeps every row imported before it, and fails
    /// with `OPERATION_STOPPED` and their number (003 FR-037); any other
    /// error after a row is saved carries the number committed
    /// (`details.importedCount`). The firearm
    /// table's rows come first, then the accessory table's, then the mounts
    /// (006 research.md §17, §18).
    pub fn import_collection_stoppable(
        conn: &Connection,
        tables: Vec<ReadTable>,
        store: &ImportSessionStore,
        on_progress: &mut dyn FnMut(usize, usize),
        is_canceled: &dyn Fn() -> bool,
        record_imported: &dyn Fn(u64),
    ) -> Result<ImportResult, CommandError> {
        log::debug!("import: matching and saving what was read");
        let tables = collect_tables(tables)?;
        let (firearm_place, firearm_rows) = tables.firearms.unwrap_or_default();
        let (accessory_place, accessory_rows) = tables.accessories.unwrap_or_default();
        let (policy_place, policy_rows) = tables.policies.unwrap_or_default();
        let (_, location_rows) = tables.locations.unwrap_or_default();
        let snapping = Snapping::new(conn, &firearm_rows, &accessory_rows)?;
        let total =
            location_rows.len() + policy_rows.len() + firearm_rows.len() + accessory_rows.len();
        let session_id = format!("import-{}", jiff::Timestamp::now().as_microsecond());

        let mut run = Run {
            session_id: session_id.clone(),
            imported_count: 0,
            imported_accessory_count: 0,
            imported_policy_count: 0,
            imported_storage_location_count: 0,
            row_errors: Vec::new(),
            conflicts: Vec::new(),
            pending: Vec::new(),
            warnings: Vec::new(),
            derived_calibers: Vec::new(),
            snapped_values: Vec::new(),
            seen: HashMap::new(),
            mount_requests: Vec::new(),
            outcomes: Outcomes::default(),
        };
        for raw in &firearm_rows {
            run.add_label(ImportTable::Firearms, raw.row, raw.label.as_deref());
        }
        for raw in &accessory_rows {
            run.add_label(ImportTable::Accessories, raw.row, raw.label.as_deref());
        }
        let mut done = 0;
        let mut batch = Batch::new(conn, record_imported);

        let saved_rows = (|| -> Result<(), CommandError> {
            // 029 FR-012: the storage locations first, so the other tables' rows
            // find the locations this import made, and notes come with a name only
            // here.
            let mut location_names = HashSet::new();
            for raw in &location_rows {
                if is_canceled() {
                    return Err(batch.stop());
                }
                let result =
                    batch.row(|| match import_location_row(conn, raw, &mut location_names) {
                        Err(Fail::Fatal(e)) => Err(e),
                        other => Ok(other),
                    });
                let result = result.map_err(|e| batch.end_on(e))?;
                run.land_location(raw.row, result).map_err(|e| batch.end_on(e))?;
                batch.end_row(run.imported_count as u64)?;
                done += 1;
                on_progress(done, total);
            }

            // 016 FR-011: the policies first, so the other tables' rows find the
            // policies this import created or matched.
            let mut policies = PolicyNames::new();
            for raw in &policy_rows {
                if is_canceled() {
                    return Err(batch.stop());
                }
                let result = batch.import_row(|| import_policy_row(conn, raw, &run.seen));
                let outcome = match &result {
                    Ok(imported) => match imported.landed.target() {
                        Target::Policy(id) => Some(PolicyOutcome::Policy(id)),
                        Target::Record(_) => None,
                    },
                    Err(Fail::Row(_)) => Some(PolicyOutcome::Failed(raw.row)),
                    Err(Fail::Fatal(_)) => None,
                };
                if let Some(outcome) = outcome {
                    note_policy(&mut policies, raw.name.as_deref(), outcome);
                }
                run.land(ImportTable::Policies, raw.row, result).map_err(|e| batch.end_on(e))?;
                batch.end_row(run.imported_count as u64)?;
                done += 1;
                on_progress(done, total);
            }
            for raw in &firearm_rows {
                if is_canceled() {
                    return Err(batch.stop());
                }
                let result = batch
                    .import_row(|| import_firearm_row(conn, &snapping, &policies, raw, &run.seen));
                run.note_label(raw.label.as_deref(), &result);
                run.land(ImportTable::Firearms, raw.row, result).map_err(|e| batch.end_on(e))?;
                batch.end_row(run.imported_count as u64)?;
                done += 1;
                on_progress(done, total);
            }
            for raw in &accessory_rows {
                if is_canceled() {
                    return Err(batch.stop());
                }
                let result = batch.import_row(|| {
                    import_accessory_row(conn, &snapping, &policies, raw, &run.seen)
                });
                run.note_label(raw.label.as_deref(), &result);
                run.land(ImportTable::Accessories, raw.row, result).map_err(|e| batch.end_on(e))?;
                batch.end_row(run.imported_count as u64)?;
                done += 1;
                on_progress(done, total);
            }

            // A stop from here keeps every row, and reports them all.
            batch.commit().map_err(|e| e.with_imported_count(batch.committed))?;
            Ok(())
        })();
        if let Err(error) = saved_rows {
            // A stop leaves the rows unmounted, as the mounts' own stop does.
            return Err(if error.code == "OPERATION_STOPPED" {
                error
            } else {
                batch.mount_saved_rows(&mut run.mount_requests, &mut run.outcomes, error)
            });
        }
        let imported = run.imported_count as u64;
        let stop = || {
            if is_canceled() {
                Err(CommandError::operation_stopped(OperationKind::Import, Some(imported), None))
            } else {
                Ok(())
            }
        };
        let saved = |e: CommandError| e.with_imported_count(imported);
        // Batched as the rows are. A mount is a single statement's change, so
        // it needs no savepoint of its own to stand or fall whole.
        let mut before_mount = || {
            stop()?;
            batch.next_mount()
        };
        resolve_mounts(
            conn,
            &run.mount_requests,
            &mut run.outcomes,
            &mut run.warnings,
            &mut Vec::new(),
            &mut before_mount,
        )
        .map_err(|e| batch.end_on(e))?;
        batch.commit().map_err(saved)?;
        let source = |table| match table {
            ImportTable::Firearms => firearm_place.clone(),
            ImportTable::Accessories => accessory_place.clone(),
            ImportTable::Policies => policy_place.clone(),
            ImportTable::StorageLocations => Place::default(),
        };
        list_mounted(conn, &mut run.conflicts, &run.pending, &source, &stop).map_err(saved)?;

        if !run.pending.is_empty() {
            for conflict in &mut run.pending {
                conflict.existing_uid = record_uid(conn, conflict.existing).map_err(saved)?;
            }
            store.keep(
                &session_id,
                ImportSession {
                    pending: std::mem::take(&mut run.pending),
                    outcomes: std::mem::take(&mut run.outcomes),
                },
            );
        }

        Ok(ImportResult {
            session_id,
            imported_count: run.imported_count,
            imported_accessory_count: run.imported_accessory_count,
            imported_policy_count: run.imported_policy_count,
            imported_storage_location_count: run.imported_storage_location_count,
            updated_count: 0,
            skipped_count: 0,
            row_errors: run.row_errors,
            conflicts: run.conflicts,
            warnings: run.warnings,
            derived_calibers: run.derived_calibers,
            snapped_values: run.snapped_values,
            skipped_sheets: tables.skipped,
        })
    }

    /// 002 FR-009/T048: `saved`'s original
    /// marks against the firearms active now, excluding itself. Import and
    /// conflict resolution always save with `confirmed_warnings: true`
    /// (never prompting), so this is how a match is still surfaced — as a
    /// warning, never failing the row (002 US4-6).
    fn original_marks_warning(
        conn: &Connection,
        saved: &crate::models::firearm::Firearm,
    ) -> Result<Option<String>, CommandError> {
        let Some(other_id) = firearm_ops::original_marks_clash(
            conn,
            Some(saved.id),
            saved.original_make.as_deref(),
            saved.original_model.as_deref(),
            saved.original_serial_number.as_deref(),
        )?
        else {
            return Ok(None);
        };
        Ok(Some(firearm_ops::original_marks_warning_message(conn, other_id)?))
    }

    /// Applies each conflict's resolution: `overwrite` updates the existing
    /// record (keeping its identifier), `duplicate` inserts the imported row
    /// as a new record with a new identifier alongside it (only where
    /// 001 FR-032 allows), `skip` (the default, including any conflict not
    /// covered by `resolutions` or `apply_to_remaining`) leaves the existing
    /// record and its mount untouched. A conflict the action can't be
    /// applied to is reported in `unresolved` and stays open in the session.
    /// A saved row's `mounted_on` is applied by the rules of 006 research.md §18,
    /// after all are saved: a blank cell leaves an overwritten record
    /// unmounted.
    pub fn resolve_import_conflicts(
        conn: &Connection,
        store: &ImportSessionStore,
        session_id: &str,
        resolutions: &[ConflictResolution],
        apply_to_remaining: Option<&str>,
    ) -> Result<ResolveResult, CommandError> {
        let never = || false;
        resolve_import_conflicts_stoppable(
            conn,
            store,
            session_id,
            resolutions,
            apply_to_remaining,
            &never,
            &|_| {},
        )
    }

    /// [`resolve_import_conflicts`], checking `is_canceled` before each
    /// conflict, and reporting to `record_saved` the number of records saved
    /// so far (each overwrite and duplicate), after each commit. They are
    /// committed [`IMPORT_BATCH_ROWS`] at a time, and each is saved whole or
    /// not at all; a stop commits those before it, so it keeps every one saved
    /// before it, makes their mounts, and fails with `OPERATION_STOPPED`, their number in
    /// `importedCount` and the number of matching rows left undecided in
    /// `undecidedCount`, and the number of saved rows whose "Mounted on"
    /// cell couldn't be applied in `unmountedCount` (issue #249); any other
    /// error after one is saved carries their number too. The import is
    /// closed either way: its files are imported again to decide the rest.
    pub fn resolve_import_conflicts_stoppable(
        conn: &Connection,
        store: &ImportSessionStore,
        session_id: &str,
        resolutions: &[ConflictResolution],
        apply_to_remaining: Option<&str>,
        is_canceled: &dyn Fn() -> bool,
        record_saved: &dyn Fn(u64),
    ) -> Result<ResolveResult, CommandError> {
        log::debug!("import: resolving conflicts");
        // An import this store doesn't hold is gone, whatever the reason: it
        // was resolved, dropped for a newer one, or belongs to an open that
        // has closed (issue #64).
        let Some(ImportSession { pending, mut outcomes }) = store.take(session_id) else {
            return Err(CommandError::not_found("That import is no longer open."));
        };

        let explicit: HashMap<&str, &ConflictResolution> =
            resolutions.iter().map(|r| (r.conflict_id.as_str(), r)).collect();

        let mut resolved_count = 0;
        let mut unresolved = Vec::new();
        let mut still_open = Vec::new();
        let mut warnings = Vec::new();
        let mut mount_requests = Vec::new();
        let mut duplicated = HashMap::new();
        let mut overwritten = HashMap::new();
        let mut saved_count = 0;
        let mut batch = Batch::new(conn, record_saved);
        // The matching rows a stop leaves undecided (issue #249).
        let mut unreached = None;
        let mut pending = pending.into_iter();
        let saved = (|| -> Result<(), CommandError> {
            while let Some(conflict) = pending.next() {
                if is_canceled() {
                    unreached = Some(pending.len() + 1);
                    break;
                }
                let chosen = explicit.get(conflict.conflict_id.as_str());
                let action =
                    chosen.map(|r| r.action.as_str()).or(apply_to_remaining).unwrap_or("skip");
                let with_mounted = chosen.map_or(&[][..], |r| &r.with_mounted[..]);
                // "skip", or an unrecognized action, leaves the existing record
                // untouched — never saved, so it never carries a warning.
                if action != "overwrite" && action != "duplicate" {
                    resolved_count += 1;
                    continue;
                }
                // 016 FR-010: a policy is kept or replaced, never added as new.
                if action == "duplicate" && matches!(conflict.existing, Target::Policy(_)) {
                    unresolved.push(RowError {
                        table: conflict.table,
                        row: conflict.row,
                        message: "A policy is kept or replaced, never added as new.".to_string(),
                    });
                    still_open.push(conflict);
                    continue;
                }
                // The row matched a record; it applies only to that record.
                if record_uid(conn, conflict.existing).ok().as_deref()
                    != Some(&conflict.existing_uid)
                {
                    unresolved.push(RowError {
                        table: conflict.table,
                        row: conflict.row,
                        message: "The record this row matched has changed since the file was \
                                  read. Import the file again."
                            .to_string(),
                    });
                    continue;
                }
                let overwrite = action == "overwrite";
                // The record saved (a policy is none: it is never mounted), and
                // its warning.
                let outcome: Result<(Option<RecordRef>, Option<String>), CommandError> =
                    batch.row(|| match (&conflict.new_input, conflict.existing) {
                        (PendingInput::Firearm(input), Target::Record(RecordRef::Firearm(id))) => {
                            let mut input = (**input).clone();
                            input.storage_location_id = own_location(
                                conn,
                                conflict.mounted_on.as_deref(),
                                &conflict.locations,
                            )?;
                            let input = &input;
                            let saved = if overwrite {
                                replace(
                                    conn,
                                    RecordRef::Firearm(id),
                                    &conflict.new_input,
                                    with_mounted,
                                    || firearm_ops::update_firearm(conn, id, input, true),
                                )
                            } else {
                                firearm_ops::create_firearm(conn, input, true, None)
                            };
                            saved.and_then(|saved| {
                                let message = original_marks_warning(conn, &saved)?;
                                Ok((Some(RecordRef::Firearm(saved.id)), message))
                            })
                        }
                        (
                            PendingInput::Accessory(input),
                            Target::Record(RecordRef::Accessory(id)),
                        ) => {
                            let mut input = (**input).clone();
                            input.storage_location_id = own_location(
                                conn,
                                conflict.mounted_on.as_deref(),
                                &conflict.locations,
                            )?;
                            let input = &input;
                            let saved = if overwrite {
                                replace(
                                    conn,
                                    RecordRef::Accessory(id),
                                    &conflict.new_input,
                                    with_mounted,
                                    || accessory_ops::update_accessory(conn, id, input),
                                )
                            } else {
                                accessory_ops::create_accessory(conn, input, None)
                            };
                            saved.map(|saved| (Some(RecordRef::Accessory(saved.id)), None))
                        }
                        // Only `overwrite` reaches here: `duplicate` was refused above.
                        (PendingInput::Policy(input), Target::Policy(id)) => {
                            let mut input = (**input).clone();
                            input.storage_location_ids = location_ids(conn, &conflict.locations)?;
                            insurance_ops::update_policy(conn, id, &input).map(|_| (None, None))
                        }
                        // A conflict's input and its record are of one kind.
                        _ => Err(CommandError::new(
                            "INTERNAL_ERROR",
                            "An unexpected error occurred.",
                        )),
                    });
                match outcome {
                    Ok((saved, message)) => {
                        resolved_count += 1;
                        saved_count += 1;
                        if let Some(message) = message {
                            warnings.push(RowError {
                                table: conflict.table,
                                row: conflict.row,
                                message,
                            });
                        }
                        if let Some(record) = saved {
                            if overwrite {
                                overwritten.entry(record).or_insert(saved_count);
                            } else {
                                duplicated
                                    .insert((conflict.table, conflict.row), (record, saved_count));
                            }
                        }
                        if let (Some(cell), Some(record)) = (&conflict.mounted_on, saved) {
                            mount_requests.push(MountRequest {
                                table: conflict.table,
                                row: conflict.row,
                                record,
                                cell: cell.clone(),
                                location_cell: conflict.locations.first().cloned(),
                                saved_at: saved_count,
                                remount: None,
                            });
                        }
                        batch.end_row(saved_count)?;
                    }
                    Err(e) if e.code == "VALIDATION_ERROR" => {
                        unresolved.push(RowError {
                            table: conflict.table,
                            row: conflict.row,
                            message: row_message(&e),
                        });
                        still_open.push(conflict);
                    }
                    Err(e) => return Err(batch.end_on(e)),
                }
            }
            batch.commit().map_err(|e| e.with_imported_count(batch.committed))?;
            Ok(())
        })();
        // An overwritten record's mount is now its conflict row's.
        overwritten.retain(|_, saved_at| *saved_at <= batch.committed);
        outcomes.label_mounts.retain(|mount| !overwritten.contains_key(&mount.record));
        duplicated.retain(|_, (_, saved_at)| *saved_at <= batch.committed);
        mount_requests.extend(rename_labels(&mut outcomes, &duplicated));
        if let Err(error) = saved {
            return Err(batch.mount_saved_rows(&mut mount_requests, &mut outcomes, error));
        }

        // Never stopped: a record saved without its row's mount would keep the
        // one it had before (issue #249).
        let mut replaced_warnings = Vec::new();
        let unmounted = resolve_mounts(
            conn,
            &mount_requests,
            &mut outcomes,
            &mut warnings,
            &mut replaced_warnings,
            &mut || batch.next_mount(),
        )
        .map_err(|e| batch.end_on(e))?;
        batch.commit().map_err(|e| e.with_imported_count(saved_count))?;
        if let Some(unreached) = unreached {
            // The import is closed: its files are imported again to decide them.
            let mut err = batch.stop();
            if let Some(details) = err.details.as_mut() {
                details["undecidedCount"] = (unreached + unresolved.len()).into();
                details["unmountedCount"] = unmounted.into();
            }
            return Err(err);
        }

        if !still_open.is_empty() {
            store.keep(session_id, ImportSession { pending: still_open, outcomes });
        }

        Ok(ResolveResult { resolved_count, unresolved, warnings, replaced_warnings })
    }

    #[cfg(test)]
    mod tests {
        use super::typed_photo_name;

        #[test]
        fn a_jpeg_takes_jpg_unless_its_name_already_says_jpeg() {
            let jpeg = b"\xFF\xD8\xFF\xE0";
            for (stored, exported) in [
                ("1_front.jpg.hta", "1_front.jpg.jpg"),
                ("1_front.png", "1_front.jpg"),
                ("1_front", "1_front.jpg"),
                ("1_front.jpeg", "1_front.jpeg"),
                ("1_front.JPG", "1_front.JPG"),
            ] {
                assert_eq!(typed_photo_name(stored.into(), jpeg), exported);
            }
            assert_eq!(typed_photo_name("1_front.hta".into(), b"GIF89a"), "1_front");
            assert_eq!(typed_photo_name("1_x.exe.gif".into(), b"GIF89a"), "1_x");
            assert_eq!(typed_photo_name("a2_a.hta.dat".into(), b"GIF89a"), "a2_a");
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCollectionInput {
    pub format: String,
    /// What `choose_export_folder` returned: the folder itself stays in Rust.
    pub folder_token: String,
    #[serde(default = "default_scope")]
    pub scope: String,
    pub filter: Option<ListFirearmsInput>,
}

fn default_scope() -> String {
    "all".to_string()
}

fn parse_format(format: &str) -> Result<SpreadsheetFormat, CommandError> {
    match format {
        "csv" => Ok(SpreadsheetFormat::Csv),
        "xlsx" => Ok(SpreadsheetFormat::Xlsx),
        other => Err(CommandError::new("VALIDATION_ERROR", format!("Unsupported format: {other}"))),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
struct ProgressPayload {
    processed: usize,
    total: usize,
}

/// Input for `get_export_scope` (006 contracts/tauri-commands.md).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetExportScopeInput {
    #[serde(default = "default_scope")]
    pub scope: String,
    pub filter: Option<ListFirearmsInput>,
}

/// Asks the user for the spreadsheets to import, in the OS's chooser, and
/// holds them for `import_collection` (code scanning alert `paths/cwe-73` on
/// `add_document_from_path`). Empty when the user cancels.
#[tauri::command]
pub async fn choose_import_files(
    session: ScopedSession,
    chooser: tauri::State<'_, Arc<dyn Chooser>>,
) -> Result<Vec<ChosenPath>, CommandError> {
    choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::ImportFiles,
        PickKind::ImportFile,
    )
    .await
}

/// Asks the user for the folder to export to, in the OS's chooser, and holds
/// it for `export_collection` (code scanning alert `paths/cwe-73` on
/// `export_collection_stoppable`). `None` when the user cancels.
#[tauri::command]
pub async fn choose_export_folder(
    session: ScopedSession,
    chooser: tauri::State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let chosen = choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::ExportFolder,
        PickKind::ExportFolder,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

#[tauri::command]
pub async fn get_export_scope(
    input: GetExportScopeInput,
    session: ScopedSession,
) -> Result<ExportScope, CommandError> {
    session.read(|conn| ops::get_export_scope(conn, &input.scope, input.filter.as_ref()))
}

#[tauri::command]
pub async fn export_collection(
    input: ExportCollectionInput,
    app: tauri::AppHandle,
    session: ScopedSession,
) -> Result<ExportResult, CommandError> {
    if !session.is_current() {
        return Err(CommandError::database_closed());
    }
    let format = parse_format(&input.format)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reach = app.state::<Arc<Reach>>();
        let consent = app.state::<Arc<dyn Consent>>();
        ops::export_to_chosen_folder(
            &session.session,
            session.id,
            &input.folder_token,
            &reach,
            |folder| {
                let confirmed = ops::confirm_export_folder(
                    &session.session,
                    session.id,
                    &**consent,
                    folder,
                    disk_space::is_on_network(folder),
                    &input.scope,
                    input.filter.as_ref(),
                )?;
                // Registered, so a sleep stops it and the idle clock pauses meanwhile.
                let operation = session.session.operations().begin(OperationKind::Export, None)?;
                session.read(|conn| {
                    let records = ops::records_to_write(
                        conn,
                        confirmed,
                        &input.scope,
                        input.filter.as_ref(),
                    )?;

                    let base_name = format!(
                        "hoplodex-export-{}",
                        jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S")
                    );
                    ops::export_collection_stoppable(
                        conn,
                        folder,
                        &base_name,
                        format,
                        &records,
                        &mut |processed, total| {
                            let _ = app.emit(
                                "export_collection:progress",
                                ProgressPayload { processed, total },
                            );
                        },
                        &|| operation.is_canceled(),
                        &reach,
                    )
                })
            },
        )
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not export: {e}")))?
}

/// Input for `save_import_template` (015 contracts/tauri-commands.md).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveImportTemplateInput {
    pub format: String,
    /// The folder `choose_export_folder` holds the answer to.
    pub folder_token: String,
}

/// Saves a blank import spreadsheet in the folder picked with
/// `choose_export_folder` (015 FR-001, FR-007), taken by its token as
/// `export_collection` takes it: used up when the save succeeds, put back
/// when it fails (015 FR-009).
#[tauri::command]
pub async fn save_import_template(
    input: SaveImportTemplateInput,
    app: tauri::AppHandle,
    session: ScopedSession,
) -> Result<ImportTemplateResult, CommandError> {
    if !session.is_current() {
        return Err(CommandError::database_closed());
    }
    let format = parse_format(&input.format)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reach = app.state::<Arc<Reach>>();
        ops::export_to_chosen_folder(
            &session.session,
            session.id,
            &input.folder_token,
            &reach,
            |folder| session.read(|conn| ops::save_import_template(conn, folder, format, &reach)),
        )
    })
    .await
    .map_err(|e| {
        CommandError::new("INTERNAL_ERROR", format!("Could not save the blank spreadsheet: {e}"))
    })?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCollectionInput {
    /// One file to three: the firearm, accessory and policy tables (006 FR-022,
    /// 016 FR-007), as the tokens `choose_import_files` returned for them.
    pub file_tokens: Vec<String>,
}

/// What `import_collection:progress` reports (008 contracts/tauri-commands.md):
/// the bytes of the files read, then the rows saved.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum ImportPhase {
    Reading,
    Importing,
}

#[derive(Debug, Clone, serde::Serialize)]
struct ImportProgressPayload {
    phase: ImportPhase,
    /// The base name of the file being read (`"reading"`); empty while rows
    /// are saved.
    file: String,
    processed: u64,
    total: u64,
}

#[tauri::command]
pub async fn import_collection(
    input: ImportCollectionInput,
    app: tauri::AppHandle,
    session: ScopedSession,
    reach: tauri::State<'_, Arc<Reach>>,
) -> Result<ImportResult, CommandError> {
    if !session.is_current() {
        return Err(CommandError::database_closed());
    }
    ops::import_chosen_files(&session.session, session.id, &input.file_tokens, |files| {
        // Registered, so a sleep stops it and the idle clock pauses meanwhile.
        let operation = session.session.operations().begin(OperationKind::Import, None)?;
        // The reading is the phase `cancel_import` may stop.
        operation.set_user_stoppable(true);
        let helper_exe = std::env::current_exe().map_err(|err| {
            log::error!("could not find the import reader's program: {err}");
            CommandError::new("INTERNAL_ERROR", "The import reader could not be started.")
        })?;
        // Phase one: the files are read in the import helper without the
        // session's lock, so a lock goes ahead at once and ends the reading
        // (008 research.md §11). Only the user's stop is `OPERATION_STOPPED`; a
        // sleep's or the session's ending is `DATABASE_CLOSED`.
        let mut last_percent = None;
        let mut last_file = String::new();
        let tables = ops::read_import_files(
            &helper_exe,
            &files,
            &operation,
            &|| session.is_current(),
            &mut |file, processed, total| {
                // At most once per percent: a big file reports far oftener. The
                // first report of each file always goes, so the dialog names it.
                let percent = (processed * 100).checked_div(total);
                if processed < total && percent == last_percent && file == last_file {
                    return;
                }
                last_percent = percent;
                if file != last_file {
                    last_file = file.to_owned();
                }
                let _ = app.emit(
                    "import_collection:progress",
                    ImportProgressPayload {
                        phase: ImportPhase::Reading,
                        file: file.to_owned(),
                        processed,
                        total,
                    },
                );
            },
            &reach,
        )?;
        operation.set_user_stoppable(false);
        // Phase two: the rows are saved under the session's lock, as before.
        ops::import_in_session(
            &session.session,
            session.id,
            tables,
            &mut |processed, total| {
                let _ = app.emit(
                    "import_collection:progress",
                    ImportProgressPayload {
                        phase: ImportPhase::Importing,
                        file: String::new(),
                        processed: processed as u64,
                        total: total as u64,
                    },
                );
            },
            &|| operation.is_canceled(),
            &|imported| operation.record_done(imported),
        )
    })
}

/// Stops the running import if it is still reading its files (008 research.md
/// §11); does nothing otherwise.
#[tauri::command]
pub async fn cancel_import(session: tauri::State<'_, Session>) -> Result<(), CommandError> {
    ops::cancel_import(session.operations());
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveImportConflictsInput {
    pub import_session_id: String,
    pub resolutions: Vec<ConflictResolution>,
    pub apply_to_remaining: Option<String>,
}

#[tauri::command]
pub async fn resolve_import_conflicts(
    input: ResolveImportConflictsInput,
    session: ScopedSession,
) -> Result<ResolveResult, CommandError> {
    ops::resolve_in_session(
        &session.session,
        session.id,
        &input.import_session_id,
        &input.resolutions,
        input.apply_to_remaining.as_deref(),
    )
}
