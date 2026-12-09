//! What the restore commands send to the page (031 contracts/tauri-commands.md,
//! data-model.md). Nothing here carries a record's hidden identifier.

use serde::Serialize;

/// What a source is: a backup of the open database (031) or any other HoploDex
/// database (032 FR-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    Backup,
    Other,
}

/// A backup, or another database, opened as a restore source.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSourceInfo {
    pub source_id: u64,
    pub origin: Origin,
    /// The file name without its extension, for the page to show; never logged.
    pub name: String,
    /// When it was made, `YYYY-MM-DDTHH:MM:SS`, if known.
    pub made_at: Option<String>,
    pub size_bytes: u64,
    /// It was read through a temporary upgraded copy.
    pub upgraded: bool,
    /// The backup opened least recently, closed to make room for this one
    /// (at most five are open): its source id means nothing from now on.
    pub closed_source_ids: Vec<u64>,
}

/// What a restore is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Firearm,
    Accessory,
    Policy,
}

/// Whether the record exists now (`Changed`) or only in the backup (`Deleted`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Changed,
    Deleted,
}

/// A record or policy a restore is for: by its id now, or, for one that is
/// only in the backup, by its id in that backup. Exactly one is given.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreTarget {
    pub kind: Kind,
    pub record_id: Option<i64>,
    pub backup_id: Option<i64>,
}

/// One choice in a comparison (031 data-model.md "Difference").
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    /// What the page sends back to choose it.
    pub key: String,
    /// `field`, `photo`, `document`, `mainPhoto`, `mount`, `coverage`,
    /// `mountedItem` or `policyRecord`.
    pub section: &'static str,
    pub label: String,
    pub now: String,
    pub backup: String,
    pub chosen_at_first: bool,
    /// A photo's or document's row in the backup, to fetch its thumbnail.
    pub backup_id: Option<i64>,
    pub size_bytes: Option<u64>,
}

/// A label and a value, for what stays and for a deleted record's fields.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub label: String,
    pub value: String,
}

/// A policy that is gone and has not ended (031 FR-021).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InsuranceQuestion {
    pub policy_name: String,
    pub can_restore_policy: bool,
    pub reason: Option<String>,
}

/// The comparison of one record or policy with its backup.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreComparison {
    pub kind: Kind,
    pub mode: Mode,
    pub held_in_backup: bool,
    pub label: String,
    pub differences: Vec<Difference>,
    pub staying: Vec<Line>,
    pub insurance_question: Option<InsuranceQuestion>,
    pub notes: Vec<String>,
    /// A deleted record's fields, as it comes back.
    pub fields: Vec<Line>,
    pub nickname_taken: bool,
    /// Why the restore is refused, naming the record in the way, if it is.
    pub refusal: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InsuranceAnswer {
    WithoutPolicy,
    AlsoRestorePolicy,
}

/// What the user answered besides the choices.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Answers {
    pub insurance: Option<InsuranceAnswer>,
    /// A deleted firearm's nickname, when the old one is taken: a new one, or
    /// empty for none.
    pub nickname: Option<String>,
}

/// What a restore did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub record_id: i64,
    pub kind: Kind,
    pub restored: std::collections::BTreeMap<String, u64>,
}

/// A record the backup holds that the database no longer does.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedItem {
    /// Its row in the backup, to compare and restore it by.
    pub backup_id: i64,
    pub label: String,
    pub photo_count: u64,
    pub document_count: u64,
}

/// A policy the backup holds that the database no longer does.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedPolicy {
    pub backup_id: i64,
    pub label: String,
    pub start_date: String,
    pub end_date: String,
}

/// What a backup holds that the database lacks (031 FR-009).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedList {
    pub firearms: Vec<DeletedItem>,
    pub accessories: Vec<DeletedItem>,
    pub policies: Vec<DeletedPolicy>,
}
