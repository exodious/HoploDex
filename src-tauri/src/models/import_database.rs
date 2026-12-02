//! What the import-from-another-database commands send to the page and take
//! from it (032 data-model.md, contracts/tauri-commands.md). No record's hidden
//! identifier is here: a `backup_id` is a row number valid only for its source.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::restore::Kind;

/// Whether a record of the other database is already here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RowStatus {
    New,
    Here,
    /// Can't be imported at all (its identifier is held by another kind of record here).
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchedBy {
    Identifier,
    Serial,
    Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    Allowed,
    Forbidden,
}

/// One record of the other database (032 data-model.md "ImportRow").
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRow {
    pub backup_id: i64,
    pub kind: Kind,
    pub label: String,
    pub serial_number: Option<String>,
    pub photo_count: u64,
    pub document_count: u64,
    pub status: RowStatus,
    pub blocked_reason: Option<String>,
    pub matched_label: Option<String>,
    pub matched_by: Option<MatchedBy>,
    pub add_as_new: Availability,
    pub add_as_new_reason: Option<String>,
    pub policy_label: Option<String>,
    pub items: Vec<ImportRow>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCounts {
    pub firearms: u64,
    pub accessories: u64,
    pub policies: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportList {
    /// Per kind, ignoring the query.
    pub counts: ImportCounts,
    /// The rows the query and `hide_here` matched.
    pub total: u64,
    /// The first `limit`, by label.
    pub rows: Vec<ImportRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    New,
    Replace,
    AddAsNew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportChoice {
    pub kind: Kind,
    pub backup_id: i64,
    pub how: How,
}

/// The page's answer to one policy question (032 contracts/tauri-commands.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportPolicyAnswer {
    WithoutPolicy,
    AlsoCopyPolicy,
}

/// What the page answered to the policy questions, by the policy's row in the source.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportAnswers {
    pub insurance: BTreeMap<i64, ImportPolicyAnswer>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPolicyQuestion {
    pub policy_backup_id: i64,
    pub policy_name: String,
    pub start_date: String,
    pub end_date: String,
    /// The chosen records it would cover.
    pub records: Vec<String>,
    pub can_copy_policy: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRefusal {
    pub record: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCheck {
    pub policy_questions: Vec<ImportPolicyQuestion>,
    pub replaces: Vec<String>,
    pub unmounted: Vec<String>,
    pub refusals: Vec<ImportRefusal>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tally {
    pub firearms: u64,
    pub accessories: u64,
    pub policies: u64,
}

/// What `apply_import` saved, for the page's toast.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub created: Tally,
    pub replaced: Tally,
    pub photos: u64,
    pub documents: u64,
    pub mounts: u64,
    pub notes: Vec<String>,
}
