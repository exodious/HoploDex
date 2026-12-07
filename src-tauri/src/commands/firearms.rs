use rusqlite::{Connection, OptionalExtension, named_params};
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::commands::list_sort::{ListSort, SortValue};
use crate::commands::search_terms::SearchTerms;
use crate::models::disposition_history::DispositionHistoryEntry;
use crate::models::firearm::{
    AcquisitionType, DispositionType, Firearm, FirearmInput, FirearmStatus, Origin,
    validate_firearm_input,
};
use crate::models::record::{MountDetail, RecordCounts, RecordLabel, RecordRef};
use crate::models::rules::{MAX_SHORT_TEXT_CHARS, check_text_length};
use crate::models::storage_location::NO_LOCATION;
use crate::services::mounts::{self, MountGraph};
use crate::services::review_dates::{self, ReviewFilter, ReviewPeriods};
use crate::services::storage_locations::{self, LocationFilter};
use crate::session::scoped::ScopedSession;

/// Input for the `dispose_firearm` and `dispose_accessory` commands, per
/// 006 contracts/tauri-commands.md. Without `with_mounted`, equivalent to
/// calling `update_firearm` with `status: "disposed"` and these four fields
/// set.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisposeInput {
    pub disposition_type: DispositionType,
    pub recipient: String,
    pub date: String,
    /// The record's own price, required (006 research.md §9).
    pub price: i64,
    /// The records below it to dispose of with it (006 FR-014); everything else
    /// below it is kept.
    #[serde(default)]
    pub with_mounted: Vec<DisposeWith>,
}

impl DisposeInput {
    /// The recipient's maximum (008 research.md §10),
    /// checked before anything is changed. The message is the error's own,
    /// because the dialog shows a command's message when it has no field to
    /// put it on; it is also on `recipient`, the dispose input's own name for
    /// the field (008 contracts/tauri-commands.md; saving the record names it
    /// `dispositionRecipient`).
    pub fn check_recipient(&self) -> Result<(), CommandError> {
        check_text_length("Transferred to", &self.recipient, MAX_SHORT_TEXT_CHARS).map_err(
            |message| {
                CommandError::validation(message.clone(), Default::default())
                    .on_field("recipient", message)
            },
        )
    }

    pub fn disposition(&self) -> Disposition<'_> {
        Disposition {
            disposition_type: self.disposition_type,
            recipient: &self.recipient,
            date: &self.date,
        }
    }
}

/// What every record disposed of in one step shares (006 FR-014): the type,
/// recipient and date. Each has its own price.
#[derive(Debug, Clone, Copy)]
pub struct Disposition<'a> {
    pub disposition_type: DispositionType,
    pub recipient: &'a str,
    pub date: &'a str,
}

/// One record disposed of along with the one being disposed (006 FR-014): it
/// takes the host's type, recipient and date, and its own price, which may
/// be absent.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct DisposeWith {
    pub record: RecordRef,
    pub price: Option<i64>,
}

/// What the user chose to do with the disposition being reversed (001 FR-033).
/// Required: the frontend asks and the backend never picks for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryChoice {
    Keep,
    Discard,
}

/// Input for `reverse_disposition`. `nickname` renames the firearm in the
/// same step, to resolve a 001 FR-031 clash; blank or absent keeps it.
/// `confirmed_warnings` resends after an `ORIGINAL_MARKS_MATCH` (002 FR-009,
/// research.md §5).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReverseDispositionInput {
    pub history: HistoryChoice,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub confirmed_warnings: bool,
}

/// `get_firearm`'s output: the record plus its retained dispositions,
/// newest first (001 FR-033).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirearmDetail {
    #[serde(flatten)]
    pub firearm: Firearm,
    pub disposition_history: Vec<DispositionHistoryEntry>,
    /// 006 FR-013: what the firearm is mounted on and
    /// what is mounted on it.
    pub mount: MountDetail,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeleteResult {
    pub deleted: bool,
}

/// Grouping key for `list_firearms`, per 001 contracts/tauri-commands.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    Type,
    Caliber,
    Make,
    /// 002 US4-1: groups are returned in the
    /// fixed order Domestic, Imported, Re-imported, Unspecified, not sorted
    /// alphabetically like the other keys (002 research.md §10; the empty group
    /// renamed by 004 research.md §11).
    Origin,
    /// 004 FR-008: keyed by the stored
    /// cartridge text, so spellings already on record stay apart;
    /// alphabetical, with the firearms that have none last.
    Cartridge,
    /// 004 FR-020: keyed by the action's name,
    /// in the action list's order, with the firearms that have none last.
    ActionType,
    /// 005 FR-016: keyed by the classification's
    /// name, in the list's order, with the firearms that have none last.
    RegisteredAs,
    /// 027 FR-013: keyed by the choice's label, in the list's order, with
    /// the firearms that have none last.
    AcquisitionType,
    /// 027 FR-013: keyed by the stored Acquired from text; alphabetical,
    /// with the firearms that have none last.
    AcquisitionSource,
    /// 005 FR-016: keyed by the stored "Registered
    /// to" text, alphabetical; every firearm with none, classified or not,
    /// is "Unspecified" and last.
    RegisteredTo,
    /// 029 FR-006: keyed by the location's name, alphabetical, with the
    /// firearms that have none last as "No storage location".
    StorageLocation,
}

/// The group of firearms with no value for the grouping field, always last
/// (004 research.md §11: one term throughout).
pub const UNSPECIFIED: &str = "Unspecified";

/// Which records a list keeps by their own photos (021 FR-001, FR-002,
/// FR-013): photos of a record mounted on them never count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PhotoFilter {
    #[default]
    Any,
    With,
    Without,
}

impl PhotoFilter {
    /// The value the list statements bind as `:photos`.
    pub fn as_sql(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::With => "with",
            Self::Without => "without",
        }
    }
}

/// Which records a list keeps by whether a document is attached to their own
/// record (034 FR-002): the same three choices as the photo filter, so it is
/// that type under another name (034 research.md §2).
pub type DocumentFilter = PhotoFilter;

/// Input for the `list_firearms` command (001 US2), per
/// 001 contracts/tauri-commands.md.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListFirearmsInput {
    pub query: Option<String>,
    pub group_by: Option<GroupBy>,
    #[serde(default)]
    pub include_disposed: bool,
    /// 021 FR-001: by the firearm's own photos; `Any` when left out.
    #[serde(default)]
    pub photos: PhotoFilter,
    /// 034 FR-001: by the firearm's own documents; `Any` when left out.
    #[serde(default)]
    pub documents: DocumentFilter,
    /// 023 FR-014: values not updated within the value period; `Any` when left out.
    #[serde(default)]
    pub value_updated: ReviewFilter,
    /// 023 FR-014: items not verified within the verification period.
    #[serde(default)]
    pub last_verified: ReviewFilter,
    /// 029 FR-006: by where the firearm is kept; `Any` when left out.
    #[serde(default)]
    pub storage_location: LocationFilter,
    /// Informational only — list/tile views return the same data shape.
    pub view: Option<String>,
    /// 022 FR-001: the order within each group; make and model, A to Z,
    /// when absent.
    #[serde(default)]
    pub sort: ListSort,
}

/// Per-firearm insurance-warning flag surfaced in browse views, so
/// uninsured/under-insured firearms are always visibly flagged (001 SC-004).
/// The actual uninsured/under-insured/blanket-exceeded/expired-override
/// decision lives in `services::insurance_status` (shared with
/// `get_value_summary` so the browse view and value summary never
/// disagree).
pub use crate::services::insurance_status::InsuranceWarning;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FirearmSummary {
    pub id: i64,
    pub make: String,
    pub model: String,
    /// Shown alongside make and model wherever the firearm is named (001 FR-031).
    pub nickname: Option<String>,
    /// Tells apart firearms sharing a make and model in browse views.
    pub serial_number: Option<String>,
    pub caliber: String,
    /// 004 FR-027: shown with the caliber as
    /// "cartridge (caliber)".
    pub cartridge: Option<String>,
    pub firearm_type_name: String,
    /// 004 FR-020: the action's name, `None`
    /// when not recorded.
    pub action_type_name: Option<String>,
    /// 005 FR-016: the classification's name,
    /// `None` when there is none.
    pub registered_as: Option<String>,
    pub status: FirearmStatus,
    pub thumbnail_photo_id: Option<i64>,
    pub generic_thumbnail_key: String,
    pub estimated_value: Option<i64>,
    pub insurance_warning: InsuranceWarning,
    /// Scheduled coverage (both null when unscheduled, i.e. covered by the
    /// blanket policy in force), so the insurance view can list each
    /// policy's firearms without fetching every full record.
    pub insurance_policy_id: Option<i64>,
    pub scheduled_coverage_amount: Option<i64>,
    /// 006 FR-013: what it is mounted on directly.
    pub mounted_on: Option<RecordLabel>,
    /// 006 FR-016a: everything below it, at any depth, by kind (issue #56).
    pub mounted_counts: RecordCounts,
    /// 022 FR-011: the value the list is sorted by, when the list doesn't
    /// show it and the firearm has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_value: Option<SortValue>,
    /// 023 FR-001, FR-005: `YYYY-MM-DD`, or `None` (not recorded, never verified).
    pub value_updated_on: Option<String>,
    pub verified_on: Option<String>,
    /// 023 FR-014, FR-017 (023 research.md §5): out of date by the database's periods.
    pub value_overdue: bool,
    pub verification_due: bool,
    /// 029 FR-004: where it is kept; `None` = no location.
    pub storage_location_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FirearmGroup {
    pub key: String,
    pub firearms: Vec<FirearmSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListFirearmsOutput {
    pub groups: Vec<FirearmGroup>,
    /// 021 FR-010: the value of the active firearms listed and of the active
    /// records mounted on them, each counted once, in whole dollars.
    pub shown_value: i64,
    /// 023 FR-013: the periods the summaries' flags use, for the page's words.
    pub review_periods: ReviewPeriods,
}

/// Pure, `Connection`-based business logic — no `tauri::State`/`AppHandle`
/// involved, so integration tests can call these directly against a real
/// temporary SQLCipher database (constitution: no mocks) without needing to
/// mock Tauri's IPC layer. The `#[tauri::command]` functions below are thin
/// wrappers that just acquire the connection lock and delegate here.
pub mod ops {
    /// A short search's test of a firearm's own documents' names. It reads
    /// only `idx_document_attachments_firearm` (`query_plan_test`): a row's
    /// name is stored after its file, so reading the row would read the whole
    /// file first.
    pub const OWN_DOCUMENT_NAME_LIKE_SQL: &str = "EXISTS (SELECT 1 FROM document_attachments d WHERE d.firearm_id = f.id AND d.original_filename LIKE :like ESCAPE '\\')";

    /// 034 research.md §1: whether a firearm has documents of its own. One
    /// probe of `idx_document_attachments_firearm` (`query_plan_test`).
    pub const HAS_DOCUMENTS_SQL: &str =
        "EXISTS (SELECT 1 FROM document_attachments d WHERE d.firearm_id = f.id)";

    use super::*;

    /// `query_row` with the statement kept, for the checks a bulk edit (035)
    /// runs once per record.
    trait CachedRow {
        fn cached_row<T, P: rusqlite::Params>(
            &self,
            sql: &str,
            params: P,
            map: impl FnOnce(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
        ) -> rusqlite::Result<T>;
    }

    impl CachedRow for Connection {
        fn cached_row<T, P: rusqlite::Params>(
            &self,
            sql: &str,
            params: P,
            map: impl FnOnce(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
        ) -> rusqlite::Result<T> {
            self.prepare_cached(sql)?.query_row(params, map)
        }
    }

    pub fn get_firearm(conn: &Connection, id: i64) -> Result<Firearm, CommandError> {
        let mut firearm = conn
            .query_row(
                "SELECT * FROM firearms WHERE id = :id",
                named_params! { ":id": id },
                Firearm::from_row,
            )
            .optional()
            .map_err(CommandError::from_db)?
            .ok_or_else(|| CommandError::not_found("No firearm was found with that id."))?;
        firearm.mounted_on = mounts::host_of_record(conn, RecordRef::Firearm(id))?;
        Ok(firearm)
    }

    /// A record already in the collection that a new or edited firearm
    /// clashes with, described for the message naming it.
    struct Clash {
        make: String,
        model: String,
        nickname: Option<String>,
        serial_number: Option<String>,
    }

    impl Clash {
        fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
            Ok(Self {
                make: row.get(0)?,
                model: row.get(1)?,
                nickname: row.get(2)?,
                serial_number: row.get(3)?,
            })
        }
    }

    impl std::fmt::Display for Clash {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{} {}", self.make, self.model)?;
            if let Some(nickname) = &self.nickname {
                write!(f, " \"{nickname}\"")?;
            }
            if let Some(serial) = &self.serial_number {
                write!(f, " (serial {serial})")?;
            }
            Ok(())
        }
    }

    /// The nickname clash query: the active firearm (other than the record
    /// being edited) whose nickname equals `:nickname` trimmed, ignoring
    /// case. It compares the column under `COLLATE NOCASE`, as
    /// `idx_firearms_active_nickname` is built, so that index serves it
    /// (008 research.md §19). A stored nickname is already trimmed (`trimmed()`
    /// on every save and import), so only the argument needs trimming.
    pub const NICKNAME_CLASH_SQL: &str = "SELECT make, model, nickname, serial_number FROM firearms
         WHERE status = 'active' AND id IS NOT :exclude
           AND nickname = trim(:nickname) COLLATE NOCASE";

    /// The active firearm (other than `exclude_id`, the record being edited,
    /// which never clashes with itself) whose nickname matches, ignoring case
    /// and surrounding whitespace.
    fn find_nickname_clash(
        conn: &Connection,
        exclude_id: Option<i64>,
        nickname: &str,
    ) -> Result<Option<Clash>, CommandError> {
        conn.cached_row(
            NICKNAME_CLASH_SQL,
            named_params! { ":exclude": exclude_id, ":nickname": nickname },
            Clash::from_row,
        )
        .optional()
        .map_err(CommandError::from_db)
    }

    /// The identity clash query. Its three `lower(trim(...))` terms are
    /// those of `idx_firearms_identity_key` (008 research.md §19).
    pub const IDENTITY_CLASH_SQL: &str = "SELECT id FROM firearms
         WHERE status = 'active' AND id IS NOT :exclude
           AND lower(trim(make)) = lower(trim(:make))
           AND lower(trim(model)) = lower(trim(:model))
           AND lower(trim(serial_number)) = lower(trim(:serial))
           AND NOT (
               :year IS NOT NULL AND year_of_manufacture IS NOT NULL
               AND year_of_manufacture <> :year
           )";

    /// The active firearm (other than `exclude_id`) with the same make,
    /// model and serial number, ignoring case and surrounding whitespace —
    /// unless both records carry a year of manufacture and the years differ
    /// (002 FR-007/FR-008, data-model.md's
    /// "Identity uniqueness"; amends 001 FR-032).
    pub(crate) fn find_identity_clash(
        conn: &Connection,
        exclude_id: Option<i64>,
        make: &str,
        model: &str,
        serial_number: &str,
        year_of_manufacture: Option<i64>,
    ) -> Result<Option<i64>, CommandError> {
        conn.cached_row(
            IDENTITY_CLASH_SQL,
            named_params! {
                ":exclude": exclude_id,
                ":make": make,
                ":model": model,
                ":serial": serial_number,
                ":year": year_of_manufacture,
            },
            |row| row.get(0),
        )
        .optional()
        .map_err(CommandError::from_db)
    }

    /// The other active firearm (other than `exclude_id`) whose original
    /// maker, model and serial number all match this record's, ignoring
    /// case and surrounding whitespace. `None` when any of the three is
    /// absent here (a partial set never warns) or there is no match
    /// (002 FR-009, data-model.md's
    /// "Original-marks warning"). Served by `idx_firearms_original_serial`
    /// (002 research.md §5) so it stays cheap at 10,000 records.
    pub(crate) fn original_marks_clash(
        conn: &Connection,
        exclude_id: Option<i64>,
        original_make: Option<&str>,
        original_model: Option<&str>,
        original_serial_number: Option<&str>,
    ) -> Result<Option<i64>, CommandError> {
        let (Some(make), Some(model), Some(serial)) =
            (original_make, original_model, original_serial_number)
        else {
            return Ok(None);
        };
        conn.query_row(
            "SELECT id FROM firearms
             WHERE status = 'active' AND id IS NOT :exclude
               AND original_serial_number = :serial COLLATE NOCASE
               AND lower(trim(original_make)) = lower(trim(:make))
               AND lower(trim(original_model)) = lower(trim(:model))",
            named_params! {
                ":exclude": exclude_id,
                ":make": make,
                ":model": model,
                ":serial": serial,
            },
            |row| row.get(0),
        )
        .optional()
        .map_err(CommandError::from_db)
    }

    /// 002 FR-009's non-blocking warning: stopped with `ORIGINAL_MARKS_MATCH`
    /// until the caller resends with `confirmed_warnings: true`. Never
    /// checked for a record that isn't active (a disposed save never
    /// matters here) or once confirmed. `dispose_firearm` and
    /// `assign_firearm_coverage` pass `confirmed_warnings: true` from their
    /// internal saves, since neither changes anything identifying
    /// (002 research.md §5).
    fn check_original_marks_warning(
        conn: &Connection,
        exclude_id: Option<i64>,
        input: &FirearmInput,
        confirmed_warnings: bool,
    ) -> Result<(), CommandError> {
        if confirmed_warnings || input.status != FirearmStatus::Active {
            return Ok(());
        }
        if let Some(other_id) = original_marks_clash(
            conn,
            exclude_id,
            input.original_make.as_deref(),
            input.original_model.as_deref(),
            input.original_serial_number.as_deref(),
        )? {
            return Err(CommandError::new(
                "ORIGINAL_MARKS_MATCH",
                original_marks_warning_message(conn, other_id)?,
            ));
        }
        Ok(())
    }

    /// The 002 FR-009 warning's message, naming the other firearm — shared by
    /// `check_original_marks_warning` (create/update/restore) and import's
    /// `warnings` report (002 T048), which never blocks the row.
    pub(crate) fn original_marks_warning_message(
        conn: &Connection,
        other_id: i64,
    ) -> Result<String, CommandError> {
        let other = describe_firearm(conn, other_id)?;
        Ok(format!("{other} already has these original maker's marks."))
    }

    /// 001 FR-031 and FR-032, against the other active firearms. A disposed
    /// record has released its nickname and never competes for an identity,
    /// so neither it nor a record with no serial number is compared. Every
    /// clash is reported at once, each on its own field.
    pub fn check_uniqueness(
        conn: &Connection,
        exclude_id: Option<i64>,
        input: &FirearmInput,
    ) -> Result<(), CommandError> {
        if input.status != FirearmStatus::Active {
            return Ok(());
        }
        let mut errors = std::collections::HashMap::new();

        if let Some(nickname) = &input.nickname
            && let Some(other) = find_nickname_clash(conn, exclude_id, nickname)?
        {
            errors.insert(
                "nickname".to_string(),
                format!("That nickname is already used by {other}."),
            );
        }

        if let Some(serial) = input.serial_number.as_deref().filter(|s| !s.trim().is_empty())
            && let Some(other_id) = find_identity_clash(
                conn,
                exclude_id,
                &input.make,
                &input.model,
                serial,
                input.year_of_manufacture,
            )?
        {
            let other = describe_firearm(conn, other_id)?;
            errors.insert(
                "serialNumber".to_string(),
                format!(
                    "{other} already has this make, model and serial number. \
                         Change one of them, or dispose of or delete the other record. \
                         Or record a year of manufacture on each firearm: two firearms with the \
                         same marks are accepted when both have a year and the years differ."
                ),
            );
        }

        if errors.is_empty() {
            return Ok(());
        }
        let mut messages: Vec<_> = errors.values().cloned().collect();
        messages.sort();
        Err(CommandError::validation(messages.join(" "), errors))
    }

    /// 005 FR-003, FR-004, FR-022: an action, a
    /// barrel length or a capacity may be set only when the firearm's type
    /// says the field applies. One field error per offending field, "<Field>
    /// doesn't apply to a <type>." The backend never clears a value itself.
    /// Runs before `check_action_allowed`, because a type with no mapped
    /// actions allows every action there. The `firearms_fields_apply_*`
    /// triggers enforce the same rule, which only a bug would reach. Import
    /// calls this for every row.
    pub fn check_fields_apply(conn: &Connection, input: &FirearmInput) -> Result<(), CommandError> {
        if input.action_type_id.is_none()
            && input.barrel_length_hundredths.is_none()
            && input.capacity.is_none()
        {
            return Ok(());
        }
        // An unknown type id is left to the foreign key, as before.
        let Some((type_name, action, barrel, capacity)) = conn
            .cached_row(
                "SELECT name, action_type_applies, barrel_length_applies, capacity_applies
                 FROM firearm_types WHERE id = :id",
                named_params! { ":id": input.firearm_type_id },
                |row| Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(CommandError::from_db)?
        else {
            return Ok(());
        };
        let mut errors = std::collections::HashMap::new();
        let mut check = |is_set: bool, applies: bool, field: &str, label: &str| {
            if is_set && !applies {
                errors
                    .insert(field.to_string(), format!("{label} doesn't apply to a {type_name}."));
            }
        };
        check(input.action_type_id.is_some(), action, "actionTypeId", "Action");
        check(
            input.barrel_length_hundredths.is_some(),
            barrel,
            "barrelLengthHundredths",
            "Barrel length",
        );
        check(input.capacity.is_some(), capacity, "capacity", "Capacity");
        if errors.is_empty() {
            return Ok(());
        }
        let mut messages: Vec<_> = errors.values().cloned().collect();
        messages.sort();
        Err(CommandError::validation(messages.join(" "), errors))
    }

    /// 005 FR-007: a classification must name one
    /// on the list. A row that is no longer offered is still accepted, so a
    /// record that holds it can be edited and a new one may still use it
    /// (005 research.md §5). Import calls this for every row.
    pub fn check_registration_class(
        conn: &Connection,
        input: &FirearmInput,
    ) -> Result<(), CommandError> {
        let Some(class_id) = input.registration_class_id else {
            return Ok(());
        };
        let known: bool = conn
            .cached_row(
                "SELECT EXISTS (SELECT 1 FROM registration_classes WHERE id = :id)",
                named_params! { ":id": class_id },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        if known {
            return Ok(());
        }
        let message = "Choose a classification from the list.".to_string();
        let errors =
            std::collections::HashMap::from([("registrationClassId".to_string(), message.clone())]);
        Err(CommandError::validation(message, errors))
    }

    /// 004 FR-017, FR-019, SC-008: the action
    /// must name an action on the list and be allowed for the firearm's type.
    /// A type with no mapped actions (Other, or one added later) allows all
    /// of them, and no action is always allowed. The same rule is enforced by
    /// the `firearms_action_allowed_*` triggers, which only a bug would
    /// reach. Import calls this for every row.
    pub fn check_action_allowed(
        conn: &Connection,
        firearm_type_id: i64,
        action_type_id: Option<i64>,
    ) -> Result<(), CommandError> {
        let Some(action_id) = action_type_id else {
            return Ok(());
        };
        let refuse = |message: String| {
            let errors =
                std::collections::HashMap::from([("actionTypeId".to_string(), message.clone())]);
            Err(CommandError::validation(message, errors))
        };
        let action_name: Option<String> = conn
            .cached_row(
                "SELECT name FROM action_types WHERE id = :id",
                named_params! { ":id": action_id },
                |row| row.get(0),
            )
            .optional()
            .map_err(CommandError::from_db)?;
        let Some(action_name) = action_name else {
            return refuse("Choose an action from the list.".to_string());
        };
        let (mapped, allowed): (bool, bool) = conn
            .cached_row(
                "SELECT COUNT(*) > 0, COALESCE(SUM(action_type_id = :action), 0) > 0
                 FROM firearm_type_actions WHERE firearm_type_id = :type",
                named_params! { ":action": action_id, ":type": firearm_type_id },
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(CommandError::from_db)?;
        if !mapped || allowed {
            return Ok(());
        }
        let type_name: String = conn
            .cached_row(
                "SELECT name FROM firearm_types WHERE id = :id",
                named_params! { ":id": firearm_type_id },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        refuse(format!("{action_name} doesn't apply to a {type_name}."))
    }

    fn describe_firearm(conn: &Connection, id: i64) -> Result<Clash, CommandError> {
        conn.query_row(
            "SELECT make, model, nickname, serial_number FROM firearms WHERE id = :id",
            named_params! { ":id": id },
            Clash::from_row,
        )
        .map_err(CommandError::from_db)
    }

    /// `uid` is the record's identifier, generated when `None` (006 FR-019).
    /// Import passes the row's `record_id`, already parsed and checked unused
    /// (006 research.md §17).
    pub fn create_firearm(
        conn: &Connection,
        input: &FirearmInput,
        confirmed_warnings: bool,
        uid: Option<&str>,
    ) -> Result<Firearm, CommandError> {
        create_firearm_excusing(conn, input, confirmed_warnings, uid, None)
    }

    /// [`create_firearm`] where `excuse`, when given, is a record whose
    /// entry-text values the save is excused from the entry rules for: an
    /// import brings a record from another database whole, and a value that
    /// database accepted and the rules since refused is not for the user to fix
    /// here (032 FR-013; as 031 research.md §6 does for an edit).
    pub fn create_firearm_excusing(
        conn: &Connection,
        input: &FirearmInput,
        confirmed_warnings: bool,
        uid: Option<&str>,
        excuse: Option<&Firearm>,
    ) -> Result<Firearm, CommandError> {
        let input = &input.normalized();
        validate_firearm_input(input, excuse)?;
        check_fields_apply(conn, input)?;
        check_registration_class(conn, input)?;
        check_action_allowed(conn, input.firearm_type_id, input.action_type_id)?;
        check_uniqueness(conn, None, input)?;
        check_original_marks_warning(conn, None, input, confirmed_warnings)?;
        storage_locations::check_input(conn, input.storage_location_id)?;
        // The row and its mount stand or fall together (006 research.md §8).
        let id = mounts::atomically(conn, || {
            conn.execute(
                "INSERT INTO firearms (
                    uid, make, model, serial_number, no_serial_attested, caliber, cartridge, firearm_type_id,
                    action_type_id, nickname, notes, accessories,
                    barrel_length_hundredths, overall_length_hundredths, weight_tenths_oz,
                    capacity, finish, condition, status, estimated_value,
                    value_updated_on, verified_on,
                    acquisition_type, acquisition_source, acquisition_date, acquisition_price,
                    storage_location_id,
                    disposition_type, disposition_recipient, disposition_date, disposition_price,
                    insurance_policy_id, scheduled_coverage_amount,
                    origin, year_of_manufacture, country_of_manufacture, importer_name,
                    original_make, original_model, original_serial_number,
                    registration_class_id, registration_form, registration_approved, registered_to,
                    created_at, updated_at
                ) VALUES (
                    :uid, :make, :model, :serial_number, :no_serial_attested, :caliber, :cartridge, :firearm_type_id,
                    :action_type_id, :nickname, :notes, :accessories,
                    :barrel_length_hundredths, :overall_length_hundredths, :weight_tenths_oz,
                    :capacity, :finish, :condition, :status, :estimated_value,
                    :value_updated_on, :verified_on,
                    :acquisition_type, :acquisition_source, :acquisition_date, :acquisition_price,
                    :storage_location_id,
                    :disposition_type, :disposition_recipient, :disposition_date, :disposition_price,
                    :insurance_policy_id, :scheduled_coverage_amount,
                    :origin, :year_of_manufacture, :country_of_manufacture, :importer_name,
                    :original_make, :original_model, :original_serial_number,
                    :registration_class_id, :registration_form, :registration_approved, :registered_to,
                    datetime('now'), datetime('now')
                )",
                named_params! {
                    // 006 FR-019: set here and never in an UPDATE.
                    ":uid": uid.map_or_else(crate::services::record_id::generate, str::to_owned),
                    ":make": input.make,
                    ":model": input.model,
                    ":serial_number": input.serial_number,
                    ":no_serial_attested": input.no_serial_attested,
                    ":caliber": input.caliber,
                    ":cartridge": input.cartridge,
                    ":firearm_type_id": input.firearm_type_id,
                    ":action_type_id": input.action_type_id,
                    ":nickname": input.nickname,
                    ":notes": input.notes,
                    ":accessories": input.accessories,
                    ":barrel_length_hundredths": input.barrel_length_hundredths,
                    ":overall_length_hundredths": input.overall_length_hundredths,
                    ":weight_tenths_oz": input.weight_tenths_oz,
                    ":capacity": input.capacity,
                    ":finish": input.finish,
                    ":condition": input.condition,
                    ":status": input.status,
                    ":estimated_value": input.estimated_value,
                    // 023 FR-002: the day sent, or today.
                    ":value_updated_on": review_dates::value_date_to_store(
                        None,
                        input.estimated_value,
                        input.value_updated_on.as_deref(),
                        review_dates::today(),
                    ),
                    ":verified_on": input.verified_on,
                    ":acquisition_type": input.acquisition_type,
                    ":acquisition_source": input.acquisition_source,
                    ":acquisition_date": input.acquisition_date,
                    ":acquisition_price": input.acquisition_price,
                    ":storage_location_id": input.storage_location_id,
                    ":disposition_type": input.disposition_type,
                    ":disposition_recipient": input.disposition_recipient,
                    ":disposition_date": input.disposition_date,
                    ":disposition_price": input.disposition_price,
                    ":insurance_policy_id": input.insurance_policy_id,
                    ":scheduled_coverage_amount": input.scheduled_coverage_amount,
                    ":origin": input.origin,
                    ":year_of_manufacture": input.year_of_manufacture,
                    ":country_of_manufacture": input.country_of_manufacture,
                    ":importer_name": input.importer_name,
                    ":original_make": input.original_make,
                    ":original_model": input.original_model,
                    ":original_serial_number": input.original_serial_number,
                    ":registration_class_id": input.registration_class_id,
                    ":registration_form": input.registration_form,
                    ":registration_approved": input.registration_approved,
                    ":registered_to": input.registered_to,
                },
            )
            .map_err(CommandError::from_db)?;
            let id = conn.last_insert_rowid();
            mounts::save_form_mount(conn, RecordRef::Firearm(id), input.status, input.mounted_on)?;
            storage_locations::settle(conn, RecordRef::Firearm(id))?;
            Ok(id)
        })?;

        get_firearm(conn, id)
    }

    pub fn update_firearm(
        conn: &Connection,
        id: i64,
        input: &FirearmInput,
        confirmed_warnings: bool,
    ) -> Result<Firearm, CommandError> {
        update_firearm_excusing(conn, id, input, confirmed_warnings, None)
    }

    /// Every check a save of firearm `id` as `input` (already normalized) goes
    /// through before it writes, against `stored` (the stored record, or the
    /// one a restore excuses). The edit form's update and 035's bulk edit both
    /// run it, so a bulk edit can't accept what the form refuses (035 research.md §1).
    pub fn check_firearm_save(
        conn: &Connection,
        id: i64,
        input: &FirearmInput,
        stored: Option<&Firearm>,
        confirmed_warnings: bool,
    ) -> Result<(), CommandError> {
        validate_firearm_input(input, stored)?;
        check_fields_apply(conn, input)?;
        check_registration_class(conn, input)?;
        check_action_allowed(conn, input.firearm_type_id, input.action_type_id)?;
        check_uniqueness(conn, Some(id), input)?;
        check_original_marks_warning(conn, Some(id), input, confirmed_warnings)?;
        storage_locations::check_input(conn, input.storage_location_id)
    }

    /// [`update_firearm`] where `excuse`, when given, is the record whose
    /// entry-text values the save is excused from the entry rules for, as the
    /// stored record's are: a restore passes the stored record with the
    /// backup's values it brings back, which an unchanged older value is
    /// excused as an edit that leaves it alone (031 research.md §6).
    pub fn update_firearm_excusing(
        conn: &Connection,
        id: i64,
        input: &FirearmInput,
        confirmed_warnings: bool,
        excuse: Option<&Firearm>,
    ) -> Result<Firearm, CommandError> {
        let input = &input.normalized();
        // A missing record is reported by the update below, after the
        // checks, as before.
        let stored = conn
            .query_row(
                "SELECT * FROM firearms WHERE id = :id",
                named_params! { ":id": id },
                Firearm::from_row,
            )
            .optional()
            .map_err(CommandError::from_db)?;
        check_firearm_save(conn, id, input, excuse.or(stored.as_ref()), confirmed_warnings)?;
        // The row and its mount stand or fall together (006 research.md §8).
        mounts::atomically(conn, || {
            // A disposed record is in no mount (006 FR-014), and the status
            // triggers refuse the save while it is.
            if input.status == FirearmStatus::Disposed {
                mounts::clear_mounts(conn, RecordRef::Firearm(id))?;
            }
            let updated = conn
                .execute(
                    "UPDATE firearms SET
                        make = :make,
                        model = :model,
                        serial_number = :serial_number,
                        no_serial_attested = :no_serial_attested,
                        caliber = :caliber,
                        cartridge = :cartridge,
                        firearm_type_id = :firearm_type_id,
                        action_type_id = :action_type_id,
                        nickname = :nickname,
                        notes = :notes,
                        accessories = :accessories,
                        barrel_length_hundredths = :barrel_length_hundredths,
                        overall_length_hundredths = :overall_length_hundredths,
                        weight_tenths_oz = :weight_tenths_oz,
                        capacity = :capacity,
                        finish = :finish,
                        condition = :condition,
                        status = :status,
                        estimated_value = :estimated_value,
                        value_updated_on = :value_updated_on,
                        verified_on = :verified_on,
                        acquisition_type = :acquisition_type,
                        acquisition_source = :acquisition_source,
                        acquisition_date = :acquisition_date,
                        acquisition_price = :acquisition_price,
                        storage_location_id = :storage_location_id,
                        disposition_type = :disposition_type,
                        disposition_recipient = :disposition_recipient,
                        disposition_date = :disposition_date,
                        disposition_price = :disposition_price,
                        insurance_policy_id = :insurance_policy_id,
                        scheduled_coverage_amount = :scheduled_coverage_amount,
                        origin = :origin,
                        year_of_manufacture = :year_of_manufacture,
                        country_of_manufacture = :country_of_manufacture,
                        importer_name = :importer_name,
                        original_make = :original_make,
                        original_model = :original_model,
                        original_serial_number = :original_serial_number,
                        registration_class_id = :registration_class_id,
                        registration_form = :registration_form,
                        registration_approved = :registration_approved,
                        registered_to = :registered_to,
                        updated_at = datetime('now')
                    WHERE id = :id",
                    named_params! {
                        ":id": id,
                        ":make": input.make,
                        ":model": input.model,
                        ":serial_number": input.serial_number,
                        ":no_serial_attested": input.no_serial_attested,
                        ":caliber": input.caliber,
                        ":cartridge": input.cartridge,
                        ":firearm_type_id": input.firearm_type_id,
                        ":action_type_id": input.action_type_id,
                        ":nickname": input.nickname,
                        ":notes": input.notes,
                        ":accessories": input.accessories,
                        ":barrel_length_hundredths": input.barrel_length_hundredths,
                        ":overall_length_hundredths": input.overall_length_hundredths,
                        ":weight_tenths_oz": input.weight_tenths_oz,
                        ":capacity": input.capacity,
                        ":finish": input.finish,
                        ":condition": input.condition,
                        ":status": input.status,
                        ":estimated_value": input.estimated_value,
                        // 023 FR-002, research.md §2: kept, today or the
                        // day sent, by whether the amount changed.
                        ":value_updated_on": review_dates::value_date_to_store(
                            stored.as_ref().map(|f| (f.estimated_value, f.value_updated_on.as_deref())),
                            input.estimated_value,
                            input.value_updated_on.as_deref(),
                            review_dates::today(),
                        ),
                        ":verified_on": input.verified_on,
                        ":acquisition_type": input.acquisition_type,
                        ":acquisition_source": input.acquisition_source,
                        ":acquisition_date": input.acquisition_date,
                        ":acquisition_price": input.acquisition_price,
                        ":storage_location_id": input.storage_location_id,
                        ":disposition_type": input.disposition_type,
                        ":disposition_recipient": input.disposition_recipient,
                        ":disposition_date": input.disposition_date,
                        ":disposition_price": input.disposition_price,
                        ":insurance_policy_id": input.insurance_policy_id,
                            ":scheduled_coverage_amount": input.scheduled_coverage_amount,
                        ":origin": input.origin,
                        ":year_of_manufacture": input.year_of_manufacture,
                        ":country_of_manufacture": input.country_of_manufacture,
                        ":importer_name": input.importer_name,
                        ":original_make": input.original_make,
                        ":original_model": input.original_model,
                        ":original_serial_number": input.original_serial_number,
                        ":registration_class_id": input.registration_class_id,
                        ":registration_form": input.registration_form,
                        ":registration_approved": input.registration_approved,
                        ":registered_to": input.registered_to,
                    },
                )
                .map_err(CommandError::from_db)?;
            if updated == 0 {
                return Err(CommandError::not_found("No firearm was found with that id."));
            }
            if input.status == FirearmStatus::Active {
                mounts::save_form_mount(
                    conn,
                    RecordRef::Firearm(id),
                    input.status,
                    input.mounted_on,
                )?;
            }
            storage_locations::settle(conn, RecordRef::Firearm(id))?;
            Ok(())
        })?;
        get_firearm(conn, id)
    }

    /// [`update_firearm`] with the edit form's Mounted list (014 FR-027): the
    /// record, its Mounted on and the list's changes are saved together or not
    /// at all. A disposed record has no Mounted list, so its changes are
    /// ignored (014 FR-024).
    pub fn update_firearm_with_mounted(
        conn: &Connection,
        id: i64,
        input: &FirearmInput,
        confirmed_warnings: bool,
        mount_changes: &[mounts::MountChange],
    ) -> Result<Firearm, CommandError> {
        if mount_changes.is_empty() || input.status != FirearmStatus::Active {
            return update_firearm(conn, id, input, confirmed_warnings);
        }
        mounts::atomically(conn, || {
            update_firearm(conn, id, input, confirmed_warnings)?;
            mounts::save_mounted_changes(conn, RecordRef::Firearm(id), mount_changes)?;
            get_firearm(conn, id)
        })
    }

    /// Disposes of the firearm, and of the listed records mounted below it,
    /// in one step (006 research.md §9): see `mounts::ops::dispose_with_mounted`.
    pub fn dispose_firearm(
        conn: &Connection,
        id: i64,
        input: &DisposeInput,
    ) -> Result<Firearm, CommandError> {
        get_firearm(conn, id)?;
        input.check_recipient()?;
        crate::commands::mounts::ops::dispose_with_mounted(conn, RecordRef::Firearm(id), input)?;
        get_firearm(conn, id)
    }

    /// Saves the firearm alone as disposed, with `disposition` and `price`
    /// (blank for a record disposed of along with its host).
    pub fn save_disposed(
        conn: &Connection,
        id: i64,
        disposition: Disposition<'_>,
        price: Option<i64>,
    ) -> Result<Firearm, CommandError> {
        let current = get_firearm(conn, id)?;

        let updated_input = FirearmInput {
            status: FirearmStatus::Disposed,
            disposition_type: Some(disposition.disposition_type),
            disposition_recipient: Some(disposition.recipient.to_owned()),
            disposition_date: Some(disposition.date.to_owned()),
            disposition_price: price,
            ..FirearmInput::from(&current)
        };

        // Leaving active status behind, so 002 FR-009 never applies here
        // (002 research.md §5); `confirmed_warnings: true` skips the check.
        update_firearm(conn, id, &updated_input, true)
    }

    pub fn get_firearm_detail(conn: &Connection, id: i64) -> Result<FirearmDetail, CommandError> {
        let firearm = get_firearm(conn, id)?;
        let mut stmt = conn
            .prepare(
                "SELECT * FROM disposition_history WHERE firearm_id = :id
                 ORDER BY reversed_at DESC, id DESC",
            )
            .map_err(CommandError::from_db)?;
        let disposition_history = stmt
            .query_map(named_params! { ":id": id }, DispositionHistoryEntry::from_row)
            .map_err(CommandError::from_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(CommandError::from_db)?;
        let mount = mounts::detail(conn, RecordRef::Firearm(id))?;
        Ok(FirearmDetail { firearm, disposition_history, mount })
    }

    /// Restores a disposed firearm to active status (001 FR-033). With `keep`
    /// the current disposition is copied to `disposition_history` first.
    /// Runs in one transaction, and the restored record goes through the
    /// same save path as an edit, so 001 FR-031/FR-032 are re-applied against
    /// the firearms active now: a clash fails the whole reversal, naming
    /// the other record, with nothing changed.
    pub fn reverse_disposition(
        conn: &Connection,
        id: i64,
        input: &ReverseDispositionInput,
    ) -> Result<Firearm, CommandError> {
        let current = get_firearm(conn, id)?;
        let (Some(disposition_type), Some(recipient), Some(date)) = (
            current.disposition_type,
            current.disposition_recipient.clone(),
            current.disposition_date.clone(),
        ) else {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "Only a disposed firearm can have its disposition reversed.",
            ));
        };
        if current.status != FirearmStatus::Disposed {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "Only a disposed firearm can have its disposition reversed.",
            ));
        }

        let restored = FirearmInput {
            status: FirearmStatus::Active,
            disposition_type: None,
            disposition_recipient: None,
            disposition_date: None,
            disposition_price: None,
            nickname: match input.nickname.as_deref().map(str::trim) {
                Some(renamed) if !renamed.is_empty() => Some(renamed.to_owned()),
                _ => current.nickname.clone(),
            },
            ..FirearmInput::from(&current)
        };

        // Dropped without commit on any error below, which rolls it back.
        let tx = conn.unchecked_transaction().map_err(CommandError::from_db)?;
        if input.history == HistoryChoice::Keep {
            let owner = RecordRef::Firearm(id).owner_columns();
            conn.execute(
                "INSERT INTO disposition_history (
                    firearm_id, accessory_id, disposition_type, disposition_recipient,
                    disposition_date, disposition_price, reversed_at
                ) VALUES (
                    :firearm_id, :accessory_id, :type, :recipient, :date, :price,
                    datetime('now')
                )",
                named_params! {
                    ":firearm_id": owner.0,
                    ":accessory_id": owner.1,
                    ":type": disposition_type,
                    ":recipient": recipient,
                    ":date": date,
                    ":price": current.disposition_price,
                },
            )
            .map_err(CommandError::from_db)?;
        }
        let restored = update_firearm(conn, id, &restored, input.confirmed_warnings)?;
        tx.commit().map_err(CommandError::from_db)?;
        Ok(restored)
    }

    pub fn delete_firearm(
        conn: &Connection,
        id: i64,
        confirmed: bool,
    ) -> Result<DeleteResult, CommandError> {
        if !confirmed {
            return Err(CommandError::new(
                "CONFIRMATION_REQUIRED",
                "Deletion must be explicitly confirmed.",
            ));
        }
        // ON DELETE CASCADE (foreign_keys=ON, set at connection open) removes
        // this firearm's Photos and DocumentAttachments automatically.
        let deleted = conn
            .execute("DELETE FROM firearms WHERE id = :id", named_params! { ":id": id })
            .map_err(CommandError::from_db)?;

        if deleted == 0 {
            return Err(CommandError::not_found("No firearm was found with that id."));
        }
        // Its photos, documents and search entry went with it: return their
        // space and leave none of their content behind (Constitution V).
        crate::db::reclaim_deleted_record(conn);
        Ok(DeleteResult { deleted: true })
    }

    /// Browse/search/group across the collection (001 US2). Runs a
    /// single indexed query (FTS5 for `query`, indexed columns otherwise)
    /// so it stays within the 500ms/10k-record budget (Principle IV)
    /// rather than scanning and grouping in application code.
    pub fn list_firearms(
        conn: &Connection,
        input: &ListFirearmsInput,
    ) -> Result<ListFirearmsOutput, CommandError> {
        // The index is external-content, so a short search's `LIKE` reads
        // `firearms` and its joins, not the index's columns: its type, action,
        // origin and country values only exist inside its triggers
        // (0002_fts5.sql). How the text is quoted: `SearchTerms`.
        let terms = SearchTerms::new(input.query.as_deref());
        let (loc_mode, loc_id) = input.storage_location.as_sql();
        let location_ids = storage_locations::matching_ids(conn, input.query.as_deref())?;

        let insurance = crate::services::insurance_status::load_context(conn)?;
        let review_periods = ReviewPeriods::load(conn)?;
        let (value_cutoff, verify_cutoff) = review_periods.cutoffs(review_dates::today()).as_sql();

        // Only the columns a summary needs, read by position: at 10,000
        // records, decoding every column and looking each up by name took
        // most of the 500ms budget (Principle IV).
        // 022 research.md §2: the order and the sorted value are fixed text
        // chosen by `input.sort`'s enum, never text from the input.
        let mut stmt = conn
            .prepare(&format!(
                "SELECT f.id, f.make, f.model, f.nickname, f.serial_number, f.caliber, f.cartridge,
                        f.status, f.thumbnail_photo_id, f.estimated_value, f.insurance_policy_id,
                        f.scheduled_coverage_amount, f.origin,
                        ft.name, ft.generic_thumbnail_key, at.name, rc.name, f.registered_to,
                        f.value_updated_on, f.verified_on, {sort_value}, f.acquisition_type, f.acquisition_source,
                        f.storage_location_id
                 FROM firearms f
                 JOIN firearm_types ft ON ft.id = f.firearm_type_id
                 LEFT JOIN action_types at ON at.id = f.action_type_id
                 LEFT JOIN registration_classes rc ON rc.id = f.registration_class_id
                 WHERE (:include_disposed = 1 OR f.status = 'active')
                   -- 021 research.md §1: the photos themselves, through
                   -- idx_photos_firearm, not thumbnail_photo_id, which only
                   -- designates one of them.
                   AND (:photos = 'any'
                        OR (:photos = 'with') = EXISTS (SELECT 1 FROM photos p WHERE p.firearm_id = f.id))
                   -- 034 research.md §1: the firearm's own documents, through
                   -- idx_document_attachments_firearm, never a mounted record's.
                   AND (:documents = 'any'
                        OR (:documents = 'with') = {has_documents})
                   -- 023 FR-014 (023 research.md §6): stored days are YYYY-MM-DD,
                   -- so text order is day order; none counts as out of date, and
                   -- a record with no value has no value date to be out of.
                   AND (:value_over = 0 OR (f.estimated_value IS NOT NULL
                        AND (f.value_updated_on IS NULL OR f.value_updated_on < :value_cutoff)))
                   AND (:verify_over = 0 OR f.verified_on IS NULL OR f.verified_on < :verify_cutoff)
                   {location_filter}
                   AND (:has_query = 0
                        -- 029 research.md §9: a location's name finds its records.
                        OR f.storage_location_id IN (SELECT value FROM json_each(:loc_ids))
                        OR (:short_query = 0 AND f.id IN (SELECT rowid FROM firearms_fts WHERE firearms_fts MATCH :query))
                        -- The names of the firearm's own documents (007 FR-015,
                        -- research.md §19), never those of a record mounted on it.
                        OR (:short_query = 0 AND f.id IN (SELECT d.firearm_id FROM document_attachments d WHERE d.id IN (SELECT rowid FROM document_names_fts WHERE document_names_fts MATCH :query)))
                        OR (:short_query = 1 AND {own_documents})
                        OR (:short_query = 1 AND (
                            f.make LIKE :like ESCAPE '\\'
                            OR f.model LIKE :like ESCAPE '\\'
                            OR f.nickname LIKE :like ESCAPE '\\'
                            OR f.serial_number LIKE :like ESCAPE '\\'
                            OR f.caliber LIKE :like ESCAPE '\\'
                            OR f.notes LIKE :like ESCAPE '\\'
                            OR f.accessories LIKE :like ESCAPE '\\'
                            OR f.finish LIKE :like ESCAPE '\\'
                            OR f.year_of_manufacture LIKE :like ESCAPE '\\'
                            OR f.importer_name LIKE :like ESCAPE '\\'
                            OR f.original_make LIKE :like ESCAPE '\\'
                            OR f.original_model LIKE :like ESCAPE '\\'
                            OR f.original_serial_number LIKE :like ESCAPE '\\'
                            OR f.cartridge LIKE :like ESCAPE '\\'
                            OR ft.name LIKE :like ESCAPE '\\'
                            OR at.name LIKE :like ESCAPE '\\'
                            OR rc.name LIKE :like ESCAPE '\\'
                            OR f.registration_form LIKE :like ESCAPE '\\'
                            OR f.registered_to LIKE :like ESCAPE '\\'
                            OR f.acquisition_source LIKE :like ESCAPE '\\'
                            OR (CASE f.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END) LIKE :like ESCAPE '\\'
                            OR (CASE f.origin WHEN 'domestic' THEN 'Domestic' WHEN 'imported' THEN 'Imported' WHEN 'reimported' THEN 'Re-imported' END) LIKE :like ESCAPE '\\'
                            OR (CASE WHEN f.origin = 'reimported' THEN 'United States' ELSE f.country_of_manufacture END) LIKE :like ESCAPE '\\')))
                 ORDER BY {order_by}",
                own_documents = OWN_DOCUMENT_NAME_LIKE_SQL,
                has_documents = HAS_DOCUMENTS_SQL,
                sort_value = input.sort.sorted_value("f"),
                order_by = input.sort.order_by("f", "f.make, f.model, f.id"),
                location_filter = storage_locations::filter_sql("f"),
            ))
            .map_err(CommandError::from_db)?;
        let rows = stmt
            .query_map(
                named_params! {
                    ":include_disposed": input.include_disposed,
                    ":photos": input.photos.as_sql(),
                    ":documents": input.documents.as_sql(),
                    ":value_over": input.value_updated.is_over(),
                    ":value_cutoff": value_cutoff,
                    ":verify_over": input.last_verified.is_over(),
                    ":verify_cutoff": verify_cutoff,
                    ":has_query": terms.has_query,
                    ":short_query": terms.short,
                    ":query": terms.fts,
                    ":like": terms.like,
                    ":loc_mode": loc_mode,
                    ":loc_id": loc_id,
                    ":loc_ids": location_ids,
                },
                |row| {
                    let estimated_value = row.get(9)?;
                    let insurance_policy_id = row.get(10)?;
                    let scheduled_coverage_amount = row.get(11)?;
                    let origin: Option<Origin> = row.get(12)?;
                    let value_updated_on: Option<String> = row.get(18)?;
                    let verified_on: Option<String> = row.get(19)?;
                    let storage_location_id: Option<i64> = row.get(23)?;
                    let summary = FirearmSummary {
                        id: row.get(0)?,
                        make: row.get(1)?,
                        model: row.get(2)?,
                        nickname: row.get(3)?,
                        serial_number: row.get(4)?,
                        caliber: row.get(5)?,
                        cartridge: row.get(6)?,
                        status: row.get(7)?,
                        thumbnail_photo_id: row.get(8)?,
                        estimated_value,
                        insurance_warning: crate::services::insurance_status::record_warning(
                            crate::models::record::RecordRef::Firearm(row.get(0)?),
                            estimated_value,
                            insurance_policy_id,
                            scheduled_coverage_amount,
                            storage_location_id,
                            &insurance,
                        ),
                        insurance_policy_id,
                        scheduled_coverage_amount,
                        firearm_type_name: row.get(13)?,
                        generic_thumbnail_key: row.get(14)?,
                        action_type_name: row.get(15)?,
                        registered_as: row.get(16)?,
                        mounted_on: None,
                        mounted_counts: RecordCounts::default(),
                        sort_value: SortValue::from_sql(row.get(20)?),
                        value_overdue: review_dates::value_overdue(
                            estimated_value,
                            value_updated_on.as_deref(),
                            &value_cutoff,
                        ),
                        verification_due: review_dates::verification_due(
                            verified_on.as_deref(),
                            &verify_cutoff,
                        ),
                        value_updated_on,
                        verified_on,
                        storage_location_id,
                    };
                    let registered_to: Option<String> = row.get(17)?;
                    let acquired: (Option<AcquisitionType>, Option<String>) =
                        (row.get(21)?, row.get(22)?);
                    Ok((summary, origin, registered_to, acquired))
                },
            )
            .map_err(CommandError::from_db)?;

        // 006 FR-013, FR-016a: the whole mount graph once, and one label query
        // per table for every host named (006 research.md §5, §22).
        let graph = MountGraph::load(conn)?;
        let mut rows_read = Vec::new();
        for row in rows {
            rows_read.push(row.map_err(CommandError::from_db)?);
        }
        let host_labels = {
            let hosts: Vec<RecordRef> = rows_read
                .iter()
                .filter_map(|(summary, ..)| graph.host_of(RecordRef::Firearm(summary.id)))
                .collect();
            mounts::labels(conn, &hosts)?
        };
        let mut counts = std::collections::HashMap::new();
        let shown_value = shown_value(conn, &graph, rows_read.iter().map(|(summary, ..)| summary))?;

        let location_names = match input.group_by {
            Some(GroupBy::StorageLocation) => storage_locations::names(conn)?,
            _ => Default::default(),
        };
        let mut summaries = Vec::new();
        for (mut summary, origin, registered_to, (acquisition_type, acquisition_source)) in
            rows_read
        {
            let record = RecordRef::Firearm(summary.id);
            summary.mounted_on =
                graph.host_of(record).and_then(|host| host_labels.get(&host).cloned());
            summary.mounted_counts = graph.count_below(record, &mut counts);
            let key = match input.group_by {
                Some(GroupBy::Type) => summary.firearm_type_name.clone(),
                Some(GroupBy::Caliber) => summary.caliber.clone(),
                Some(GroupBy::Make) => summary.make.clone(),
                Some(GroupBy::Origin) => {
                    origin.map_or_else(|| UNSPECIFIED.to_string(), |o| o.label().to_string())
                }
                Some(GroupBy::Cartridge) => {
                    summary.cartridge.clone().unwrap_or_else(|| UNSPECIFIED.to_string())
                }
                Some(GroupBy::ActionType) => {
                    summary.action_type_name.clone().unwrap_or_else(|| UNSPECIFIED.to_string())
                }
                Some(GroupBy::RegisteredAs) => {
                    summary.registered_as.clone().unwrap_or_else(|| UNSPECIFIED.to_string())
                }
                Some(GroupBy::RegisteredTo) => {
                    registered_to.unwrap_or_else(|| UNSPECIFIED.to_string())
                }
                Some(GroupBy::AcquisitionType) => acquisition_type
                    .map_or_else(|| UNSPECIFIED.to_string(), |t| t.label().to_string()),
                Some(GroupBy::AcquisitionSource) => {
                    acquisition_source.unwrap_or_else(|| UNSPECIFIED.to_string())
                }
                Some(GroupBy::StorageLocation) => summary
                    .storage_location_id
                    .and_then(|id| location_names.get(&id).cloned())
                    .unwrap_or_else(|| NO_LOCATION.to_string()),
                None => "All".to_string(),
            };
            summaries.push((key, summary));
        }

        // A map from key to group index, not a search of the groups for
        // every row (006 research.md §12, §13).
        let mut groups: Vec<FirearmGroup> = Vec::new();
        let mut group_index: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for (key, summary) in summaries {
            match group_index.get(&key) {
                Some(index) => groups[*index].firearms.push(summary),
                None => {
                    group_index.insert(key.clone(), groups.len());
                    groups.push(FirearmGroup { key, firearms: vec![summary] });
                }
            }
        }
        match input.group_by {
            Some(GroupBy::Origin) => {
                // 002 US4-1 and research.md §10: a
                // fixed order, not alphabetical, so "Unspecified" is always
                // last rather than sorting between "Imported" and
                // "Re-imported".
                const ORIGIN_ORDER: [&str; 4] =
                    ["Domestic", "Imported", "Re-imported", UNSPECIFIED];
                groups.sort_by_key(|g| {
                    ORIGIN_ORDER.iter().position(|o| *o == g.key).unwrap_or(ORIGIN_ORDER.len())
                });
            }
            // 004 research.md §11: firearms
            // with no cartridge last, the rest alphabetical.
            Some(GroupBy::Cartridge) => groups.sort_by(|a, b| {
                (a.key == UNSPECIFIED, &a.key).cmp(&(b.key == UNSPECIFIED, &b.key))
            }),
            // 004 FR-020: the action list's order, not alphabetical; "Unspecified"
            // is not on the list, so it sorts last.
            Some(GroupBy::ActionType) => {
                let mut stmt = conn
                    .prepare("SELECT name FROM action_types ORDER BY sort_order")
                    .map_err(CommandError::from_db)?;
                let order = stmt
                    .query_map([], |row| row.get::<_, String>(0))
                    .map_err(CommandError::from_db)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(CommandError::from_db)?;
                groups.sort_by_key(|g| {
                    order.iter().position(|name| *name == g.key).unwrap_or(order.len())
                });
            }
            // 005 FR-016: the classification list's order, "Unspecified" last.
            Some(GroupBy::RegisteredAs) => {
                let mut stmt = conn
                    .prepare("SELECT name FROM registration_classes ORDER BY sort_order")
                    .map_err(CommandError::from_db)?;
                let order = stmt
                    .query_map([], |row| row.get::<_, String>(0))
                    .map_err(CommandError::from_db)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(CommandError::from_db)?;
                groups.sort_by_key(|g| {
                    order.iter().position(|name| *name == g.key).unwrap_or(order.len())
                });
            }
            // 027 FR-013: the list's order, "Unspecified" last.
            Some(GroupBy::AcquisitionType) => {
                let order = AcquisitionType::ALL.map(|t| t.label());
                groups.sort_by_key(|g| {
                    order.iter().position(|label| *label == g.key).unwrap_or(order.len())
                });
            }
            // 005 FR-016 and 027 FR-013: alphabetical by stored text,
            // "Unspecified" last.
            Some(GroupBy::RegisteredTo | GroupBy::AcquisitionSource) => groups.sort_by(|a, b| {
                (a.key == UNSPECIFIED, &a.key).cmp(&(b.key == UNSPECIFIED, &b.key))
            }),
            Some(GroupBy::StorageLocation) => {
                groups.sort_by(|a, b| storage_locations::group_order(&a.key, &b.key));
            }
            _ => groups.sort_by(|a, b| a.key.cmp(&b.key)),
        }

        Ok(ListFirearmsOutput { groups, shown_value, review_periods })
    }

    /// 021 FR-010 (021 research.md §3): the value of the active firearms listed
    /// and of every active record mounted below them, each counted once (a
    /// record below one listed firearm may be another listed firearm), as
    /// "Current results" would export them.
    fn shown_value<'a>(
        conn: &Connection,
        graph: &MountGraph,
        listed: impl Iterator<Item = &'a FirearmSummary>,
    ) -> Result<i64, CommandError> {
        let mut values = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut below = Vec::new();
        for firearm in listed.filter(|f| f.status == FirearmStatus::Active) {
            if seen.insert(RecordRef::Firearm(firearm.id)) {
                values.push(firearm.estimated_value.unwrap_or(0));
            }
            below
                .extend(graph.below(RecordRef::Firearm(firearm.id)).into_iter().map(|(r, _, _)| r));
        }
        below.retain(|record| seen.insert(*record));
        if !below.is_empty() {
            let active = |sql: &str| -> Result<std::collections::HashMap<i64, i64>, CommandError> {
                let mut stmt = conn.prepare(sql).map_err(CommandError::from_db)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?.unwrap_or(0)))
                    })
                    .map_err(CommandError::from_db)?;
                rows.collect::<Result<_, _>>().map_err(CommandError::from_db)
            };
            let firearms =
                active("SELECT id, estimated_value FROM firearms WHERE status = 'active'")?;
            let accessories =
                active("SELECT id, estimated_value FROM accessories WHERE status = 'active'")?;
            // A disposed record below adds nothing, as it adds nothing to the
            // collection total (001 FR-025).
            values.extend(below.iter().filter_map(|record| match record {
                RecordRef::Firearm(id) => firearms.get(id).copied(),
                RecordRef::Accessory(id) => accessories.get(id).copied(),
            }));
        }
        Ok(crate::models::rules::saturating_total(values))
    }
}

#[tauri::command]
pub async fn create_firearm(
    input: FirearmInput,
    confirmed_warnings: Option<bool>,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session
        .write(|conn| ops::create_firearm(conn, &input, confirmed_warnings.unwrap_or(false), None))
}

#[tauri::command]
pub async fn update_firearm(
    id: i64,
    input: FirearmInput,
    confirmed_warnings: Option<bool>,
    mount_changes: Option<Vec<mounts::MountChange>>,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session.write(|conn| {
        ops::update_firearm_with_mounted(
            conn,
            id,
            &input,
            confirmed_warnings.unwrap_or(false),
            mount_changes.as_deref().unwrap_or_default(),
        )
    })
}

#[tauri::command]
pub async fn dispose_firearm(
    id: i64,
    input: DisposeInput,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session.write(|conn| ops::dispose_firearm(conn, id, &input))
}

#[tauri::command]
pub async fn reverse_disposition(
    id: i64,
    input: ReverseDispositionInput,
    session: ScopedSession,
) -> Result<Firearm, CommandError> {
    session.write(|conn| ops::reverse_disposition(conn, id, &input))
}

#[tauri::command]
pub async fn delete_firearm(
    id: i64,
    confirmed: bool,
    session: ScopedSession,
) -> Result<DeleteResult, CommandError> {
    session.write(|conn| ops::delete_firearm(conn, id, confirmed))
}

#[tauri::command]
pub async fn get_firearm(id: i64, session: ScopedSession) -> Result<FirearmDetail, CommandError> {
    session.read(|conn| ops::get_firearm_detail(conn, id))
}

#[tauri::command]
pub async fn list_firearms(
    input: ListFirearmsInput,
    session: ScopedSession,
) -> Result<ListFirearmsOutput, CommandError> {
    session.read(|conn| ops::list_firearms(conn, &input))
}
