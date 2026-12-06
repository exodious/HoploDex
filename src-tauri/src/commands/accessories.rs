//! 006 contracts/tauri-commands.md "Accessories (new)":
//! the accessory commands. Each `#[tauri::command]` is thin and calls the
//! matching function in `ops`, which takes a `&Connection`.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, named_params};
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::commands::firearms::{
    DeleteResult, DisposeInput, Disposition, DocumentFilter, HistoryChoice, PhotoFilter,
    UNSPECIFIED,
};
use crate::commands::list_sort::{ListSort, SortBy, SortValue};
use crate::commands::search_terms::SearchTerms;
use crate::models::accessory::{Accessory, AccessoryInput, validate_accessory_input};
use crate::models::disposition_history::DispositionHistoryEntry;
use crate::models::firearm::{AcquisitionType, FirearmStatus};
use crate::models::record::{MountDetail, RecordCounts, RecordLabel, RecordRef};
use crate::models::storage_location::NO_LOCATION;
use crate::services::insurance_status::InsuranceWarning;
use crate::services::mounts::{self, MountGraph};
use crate::services::review_dates::{self, ReviewFilter, ReviewPeriods};
use crate::services::storage_locations::{self, LocationFilter};
use crate::session::scoped::ScopedSession;

/// Input for `reverse_accessory_disposition`. An accessory has no nickname
/// and no identity, so there is nothing to re-check or rename (006 FR-006).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReverseAccessoryDispositionInput {
    pub history: HistoryChoice,
}

/// `get_accessory`'s output: the record, its retained dispositions (newest
/// first) and what it is mounted on and carries (006 FR-013).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessoryDetail {
    #[serde(flatten)]
    pub accessory: Accessory,
    pub disposition_history: Vec<DispositionHistoryEntry>,
    pub mount: MountDetail,
}

/// Grouping key for `list_accessories`, per 006 contracts/tauri-commands.md
/// "Group order" (006 FR-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessoryGroupBy {
    /// The kind list's order.
    Kind,
    /// Alphabetical.
    Make,
    /// Alphabetical, "Unspecified" last.
    Caliber,
    /// Alphabetical, "Unspecified" last.
    Cartridge,
    /// 027 FR-013: the How acquired list's order, "Unspecified" last.
    AcquisitionType,
    /// 027 FR-013: Acquired from, alphabetical, "Unspecified" last.
    AcquisitionSource,
    /// One group per host record, sorted by its name, "Not mounted" last.
    MountedOn,
    /// 029 FR-006: the location's name, alphabetical, "No storage location" last.
    StorageLocation,
}

/// The group of accessories that sit on no host, always last (006 FR-017).
pub const NOT_MOUNTED: &str = "Not mounted";

/// Input for `list_accessories` (006 FR-016 to FR-018).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListAccessoriesInput {
    /// Free text over every accessory text field (006 FR-018): three or more
    /// characters through `accessories_fts`, one or two through `LIKE`.
    pub query: Option<String>,
    pub group_by: Option<AccessoryGroupBy>,
    #[serde(default)]
    pub include_disposed: bool,
    /// 021 FR-013: by the accessory's own photos; `Any` when left out.
    #[serde(default)]
    pub photos: PhotoFilter,
    /// 034 FR-001: by the accessory's own documents; `Any` when left out.
    #[serde(default)]
    pub documents: DocumentFilter,
    /// 022 FR-013: the order within each group; make and model, A to Z, when
    /// absent. Accessories have no year of manufacture.
    #[serde(default)]
    pub sort: ListSort,
    /// 023 FR-014: as `ListFirearmsInput`'s.
    #[serde(default)]
    pub value_updated: ReviewFilter,
    #[serde(default)]
    pub last_verified: ReviewFilter,
    /// 029 FR-006: by where the accessory is kept; `Any` when left out.
    #[serde(default)]
    pub storage_location: LocationFilter,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccessorySummary {
    pub id: i64,
    pub accessory_kind_id: i64,
    pub kind_name: String,
    pub generic_thumbnail_key: String,
    pub make: String,
    pub model: String,
    pub serial_number: Option<String>,
    pub caliber: Option<String>,
    pub cartridge: Option<String>,
    pub status: FirearmStatus,
    pub thumbnail_photo_id: Option<i64>,
    pub estimated_value: Option<i64>,
    pub insurance_warning: InsuranceWarning,
    pub insurance_policy_id: Option<i64>,
    pub scheduled_coverage_amount: Option<i64>,
    /// The direct host only (006 FR-013).
    pub mounted_on: Option<RecordLabel>,
    /// 006 FR-016: everything below it, at any depth, by kind, as a firearm's
    /// `mounted_counts` on the collection page (006 FR-016a).
    pub mounted_counts: RecordCounts,
    /// 022 FR-011, FR-013: the value the list is sorted by, when the list
    /// doesn't show it and the accessory has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_value: Option<SortValue>,
    /// 023 FR-001, FR-005, FR-014: as `FirearmSummary`'s.
    pub value_updated_on: Option<String>,
    pub verified_on: Option<String>,
    pub value_overdue: bool,
    pub verification_due: bool,
    /// 029 FR-004: where it is kept; `None` = no location.
    pub storage_location_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccessoryGroup {
    pub key: String,
    /// Set only when grouped by `mounted_on`, for a host's group.
    pub host: Option<RecordLabel>,
    pub accessories: Vec<AccessorySummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListAccessoriesOutput {
    pub groups: Vec<AccessoryGroup>,
    /// 023 FR-013: as `ListFirearmsOutput`'s.
    pub review_periods: ReviewPeriods,
}

/// Pure, `Connection`-based business logic, mirroring
/// `commands::firearms::ops`.
pub mod ops {
    /// As the firearms' (`firearms::ops::HAS_DOCUMENTS_SQL`), for an accessory.
    pub const HAS_DOCUMENTS_SQL: &str =
        "EXISTS (SELECT 1 FROM document_attachments d WHERE d.accessory_id = a.id)";

    /// As the firearms' (`firearms::ops::OWN_DOCUMENT_NAME_LIKE_SQL`), for
    /// `idx_document_attachments_accessory`.
    pub const OWN_DOCUMENT_NAME_LIKE_SQL: &str = "EXISTS (SELECT 1 FROM document_attachments d WHERE d.accessory_id = a.id AND d.original_filename LIKE :like ESCAPE '\\')";

    use super::*;

    const NOT_FOUND: &str = "No accessory was found with that id.";

    fn find_accessory(conn: &Connection, id: i64) -> Result<Option<Accessory>, CommandError> {
        conn.query_row(
            "SELECT * FROM accessories WHERE id = :id",
            named_params! { ":id": id },
            Accessory::from_row,
        )
        .optional()
        .map_err(CommandError::from_db)
    }

    /// The record as stored, with its direct host but without its history.
    fn load_accessory(conn: &Connection, id: i64) -> Result<Accessory, CommandError> {
        let mut accessory =
            find_accessory(conn, id)?.ok_or_else(|| CommandError::not_found(NOT_FOUND))?;
        accessory.mounted_on = mounts::host_of_record(conn, RecordRef::Accessory(id))?;
        Ok(accessory)
    }

    /// The validation of `validate_accessory_input` plus the one rule that
    /// needs the database: the kind must exist, offered or not (006 FR-002).
    /// Both are reported together, so a form shows every field at once.
    fn validate(
        conn: &Connection,
        input: &AccessoryInput,
        stored: Option<&Accessory>,
    ) -> Result<(), CommandError> {
        let kind_known: bool = conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM accessory_kinds WHERE id = :id)",
                named_params! { ":id": input.accessory_kind_id },
                |row| row.get(0),
            )
            .map_err(CommandError::from_db)?;
        match validate_accessory_input(input, stored) {
            Ok(()) if kind_known => Ok(()),
            Ok(()) => {
                let message = "Choose a kind.";
                Err(CommandError::validation(message, Default::default())
                    .on_field("accessoryKindId", message))
            }
            Err(err) if kind_known => Err(err),
            Err(err) => Err(err.on_field("accessoryKindId", "Choose a kind.")),
        }
    }

    /// Every check a save as `input` (already normalized) goes through before
    /// it writes; the edit form's update and 035's bulk edit both run it
    /// (035 research.md §1).
    pub fn check_accessory_save(
        conn: &Connection,
        input: &AccessoryInput,
        stored: Option<&Accessory>,
    ) -> Result<(), CommandError> {
        validate(conn, input, stored)?;
        storage_locations::check_input(conn, input.storage_location_id)
    }

    /// `uid` is the record's identifier, generated when `None` (006 FR-019).
    /// Import passes the row's `record_id`, already parsed and checked unused
    /// (006 research.md §17).
    pub fn create_accessory(
        conn: &Connection,
        input: &AccessoryInput,
        uid: Option<&str>,
    ) -> Result<Accessory, CommandError> {
        create_accessory_excusing(conn, input, uid, None)
    }

    /// [`create_accessory`] with a record to excuse from the entry rules, as
    /// [`firearms::ops::create_firearm_excusing`] does (032 FR-013).
    pub fn create_accessory_excusing(
        conn: &Connection,
        input: &AccessoryInput,
        uid: Option<&str>,
        excuse: Option<&Accessory>,
    ) -> Result<Accessory, CommandError> {
        let input = &input.normalized();
        validate(conn, input, excuse)?;
        storage_locations::check_input(conn, input.storage_location_id)?;
        // The row and its mount stand or fall together (006 research.md §8).
        let id = mounts::atomically(conn, || {
            conn.execute(
                "INSERT INTO accessories (
                    uid, accessory_kind_id, make, model, serial_number, caliber, cartridge, notes,
                    status, estimated_value, value_updated_on, verified_on,
                    acquisition_type, acquisition_source, acquisition_date, acquisition_price,
                    storage_location_id,
                    disposition_type, disposition_recipient, disposition_date, disposition_price,
                    insurance_policy_id, scheduled_coverage_amount, created_at, updated_at
                ) VALUES (
                    :uid, :accessory_kind_id, :make, :model, :serial_number, :caliber, :cartridge, :notes,
                    :status, :estimated_value, :value_updated_on, :verified_on,
                    :acquisition_type, :acquisition_source, :acquisition_date, :acquisition_price,
                    :storage_location_id,
                    :disposition_type, :disposition_recipient, :disposition_date, :disposition_price,
                    :insurance_policy_id, :scheduled_coverage_amount, datetime('now'), datetime('now')
                )",
                named_params! {
                    // 006 FR-019: set here and never in an UPDATE.
                    ":uid": uid.map_or_else(crate::services::record_id::generate, str::to_owned),
                    ":accessory_kind_id": input.accessory_kind_id,
                    ":make": input.make,
                    ":model": input.model,
                    ":serial_number": input.serial_number,
                    ":caliber": input.caliber,
                    ":cartridge": input.cartridge,
                    ":notes": input.notes,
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
                },
            )
            .map_err(CommandError::from_db)?;
            let id = conn.last_insert_rowid();
            mounts::save_form_mount(
                conn,
                RecordRef::Accessory(id),
                input.status,
                input.mounted_on,
            )?;
            storage_locations::settle(conn, RecordRef::Accessory(id))?;
            Ok(id)
        })?;

        load_accessory(conn, id)
    }

    /// [`update_accessory`] with the edit form's Mounted list, all or none
    /// (014 FR-027), as `firearms::ops::update_firearm_with_mounted` does.
    pub fn update_accessory_with_mounted(
        conn: &Connection,
        id: i64,
        input: &AccessoryInput,
        mount_changes: &[mounts::MountChange],
    ) -> Result<Accessory, CommandError> {
        if mount_changes.is_empty() || input.status != FirearmStatus::Active {
            return update_accessory(conn, id, input);
        }
        mounts::atomically(conn, || {
            update_accessory(conn, id, input)?;
            mounts::save_mounted_changes(conn, RecordRef::Accessory(id), mount_changes)?;
            load_accessory(conn, id)
        })
    }

    pub fn update_accessory(
        conn: &Connection,
        id: i64,
        input: &AccessoryInput,
    ) -> Result<Accessory, CommandError> {
        update_accessory_excusing(conn, id, input, None)
    }

    /// [`update_accessory`] with a record to excuse as the stored one, for a
    /// restore (031 research.md §6).
    pub fn update_accessory_excusing(
        conn: &Connection,
        id: i64,
        input: &AccessoryInput,
        excuse: Option<&Accessory>,
    ) -> Result<Accessory, CommandError> {
        let input = &input.normalized();
        // A missing record is reported by the update below, after the
        // checks, as for a firearm.
        let stored = find_accessory(conn, id)?;
        check_accessory_save(conn, input, excuse.or(stored.as_ref()))?;
        // The row and its mount stand or fall together (006 research.md §8).
        mounts::atomically(conn, || {
            // A disposed record is in no mount (006 FR-014), and the status
            // triggers refuse the save while it is.
            if input.status == FirearmStatus::Disposed {
                mounts::clear_mounts(conn, RecordRef::Accessory(id))?;
            }
            let updated = conn
                .execute(
                    "UPDATE accessories SET
                        accessory_kind_id = :accessory_kind_id,
                        make = :make,
                        model = :model,
                        serial_number = :serial_number,
                        caliber = :caliber,
                        cartridge = :cartridge,
                        notes = :notes,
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
                        updated_at = datetime('now')
                    WHERE id = :id",
                    named_params! {
                        ":id": id,
                        ":accessory_kind_id": input.accessory_kind_id,
                        ":make": input.make,
                        ":model": input.model,
                        ":serial_number": input.serial_number,
                        ":caliber": input.caliber,
                        ":cartridge": input.cartridge,
                        ":notes": input.notes,
                        ":status": input.status,
                        ":estimated_value": input.estimated_value,
                        // 023 FR-002, research.md §2, as for a firearm.
                        ":value_updated_on": review_dates::value_date_to_store(
                            stored.as_ref().map(|a| (a.estimated_value, a.value_updated_on.as_deref())),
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
                    },
                )
                .map_err(CommandError::from_db)?;

            if updated == 0 {
                return Err(CommandError::not_found(NOT_FOUND));
            }
            if input.status == FirearmStatus::Active {
                mounts::save_form_mount(
                    conn,
                    RecordRef::Accessory(id),
                    input.status,
                    input.mounted_on,
                )?;
            }
            storage_locations::settle(conn, RecordRef::Accessory(id))?;
            Ok(())
        })?;
        load_accessory(conn, id)
    }

    pub fn get_accessory(conn: &Connection, id: i64) -> Result<AccessoryDetail, CommandError> {
        let accessory = load_accessory(conn, id)?;
        let mut stmt = conn
            .prepare(
                "SELECT * FROM disposition_history WHERE accessory_id = :id
                 ORDER BY reversed_at DESC, id DESC",
            )
            .map_err(CommandError::from_db)?;
        let disposition_history = stmt
            .query_map(named_params! { ":id": id }, DispositionHistoryEntry::from_row)
            .map_err(CommandError::from_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(CommandError::from_db)?;
        let mount = mounts::detail(conn, RecordRef::Accessory(id))?;
        Ok(AccessoryDetail { accessory, disposition_history, mount })
    }

    /// Disposes of the accessory, and of the listed records mounted below
    /// it, in one step (006 research.md §9): see
    /// `mounts::ops::dispose_with_mounted`.
    pub fn dispose_accessory(
        conn: &Connection,
        id: i64,
        input: &DisposeInput,
    ) -> Result<Accessory, CommandError> {
        load_accessory(conn, id)?;
        input.check_recipient()?;
        crate::commands::mounts::ops::dispose_with_mounted(conn, RecordRef::Accessory(id), input)?;
        load_accessory(conn, id)
    }

    /// The same checks and result as saving the accessory alone with
    /// `status: "disposed"`, `disposition` and `price` (blank for a record
    /// disposed of along with its host).
    pub fn save_disposed(
        conn: &Connection,
        id: i64,
        disposition: Disposition<'_>,
        price: Option<i64>,
    ) -> Result<Accessory, CommandError> {
        let current = load_accessory(conn, id)?;
        let updated_input = AccessoryInput {
            status: FirearmStatus::Disposed,
            disposition_type: Some(disposition.disposition_type),
            disposition_recipient: Some(disposition.recipient.to_owned()),
            disposition_date: Some(disposition.date.to_owned()),
            disposition_price: price,
            ..AccessoryInput::from(&current)
        };
        update_accessory(conn, id, &updated_input)
    }

    /// Restores a disposed accessory to active status (006 FR-006). With `keep`
    /// the current disposition is copied to `disposition_history` first.
    /// Runs in one transaction. No nickname or identity is re-checked: an
    /// accessory has neither (006 FR-004).
    pub fn reverse_accessory_disposition(
        conn: &Connection,
        id: i64,
        input: &ReverseAccessoryDispositionInput,
    ) -> Result<Accessory, CommandError> {
        let current = load_accessory(conn, id)?;
        let only_disposed = || {
            CommandError::new(
                "VALIDATION_ERROR",
                "Only a disposed accessory can have its disposition reversed.",
            )
        };
        let (Some(disposition_type), Some(recipient), Some(date)) = (
            current.disposition_type,
            current.disposition_recipient.clone(),
            current.disposition_date.clone(),
        ) else {
            return Err(only_disposed());
        };
        if current.status != FirearmStatus::Disposed {
            return Err(only_disposed());
        }

        let restored = AccessoryInput {
            status: FirearmStatus::Active,
            disposition_type: None,
            disposition_recipient: None,
            disposition_date: None,
            disposition_price: None,
            ..AccessoryInput::from(&current)
        };

        // Dropped without commit on any error below, which rolls it back.
        let tx = conn.unchecked_transaction().map_err(CommandError::from_db)?;
        if input.history == HistoryChoice::Keep {
            conn.execute(
                "INSERT INTO disposition_history (
                    accessory_id, disposition_type, disposition_recipient,
                    disposition_date, disposition_price, reversed_at
                ) VALUES (:accessory_id, :type, :recipient, :date, :price, datetime('now'))",
                named_params! {
                    ":accessory_id": id,
                    ":type": disposition_type,
                    ":recipient": recipient,
                    ":date": date,
                    ":price": current.disposition_price,
                },
            )
            .map_err(CommandError::from_db)?;
        }
        let restored = update_accessory(conn, id, &restored)?;
        tx.commit().map_err(CommandError::from_db)?;
        Ok(restored)
    }

    pub fn delete_accessory(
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
        // ON DELETE CASCADE removes the accessory's photos, documents,
        // retained dispositions and mounts.
        let deleted = conn
            .execute("DELETE FROM accessories WHERE id = :id", named_params! { ":id": id })
            .map_err(CommandError::from_db)?;
        if deleted == 0 {
            return Err(CommandError::not_found(NOT_FOUND));
        }
        // Its photos, documents and search entry went with it: return their
        // space and leave none of their content behind (Constitution V).
        crate::db::reclaim_deleted_record(conn);
        Ok(DeleteResult { deleted: true })
    }

    /// The list (006 FR-016 to FR-018): searched, then grouped as asked. Within a
    /// group the order is the sort's, ties going by make, model, then the
    /// kind's place in the kind list (022 FR-013). Disposed accessories only
    /// on request.
    pub fn list_accessories(
        conn: &Connection,
        input: &ListAccessoriesInput,
    ) -> Result<ListAccessoriesOutput, CommandError> {
        // A short search's `LIKE` reads the same nine values the index
        // holds (the kind's name is joined, not stored). How the text is
        // quoted: `SearchTerms`.
        let terms = SearchTerms::new(input.query.as_deref());
        let (loc_mode, loc_id) = input.storage_location.as_sql();
        let location_ids = storage_locations::matching_ids(conn, input.query.as_deref())?;

        if input.sort.by == SortBy::YearOfManufacture {
            return Err(CommandError::new(
                "VALIDATION_ERROR",
                "Accessories have no year of manufacture.",
            ));
        }

        let insurance = crate::services::insurance_status::load_context(conn)?;
        let review_periods = ReviewPeriods::load(conn)?;
        let (value_cutoff, verify_cutoff) = review_periods.cutoffs(review_dates::today()).as_sql();

        // Only the columns a summary needs, read by position (as
        // `list_firearms`, for the same 500 ms budget). The order and the
        // sorted value are fixed text chosen by `input.sort`'s enum, never
        // text from the input (022 research.md §2).
        let mut stmt = conn
            .prepare(&format!(
                "SELECT a.id, a.accessory_kind_id, k.name, k.generic_thumbnail_key,
                        a.make, a.model, a.serial_number, a.caliber, a.cartridge, a.status,
                        a.thumbnail_photo_id, a.estimated_value, a.insurance_policy_id,
                        a.scheduled_coverage_amount, k.sort_order, a.value_updated_on, a.verified_on,
                        {sort_value}, a.acquisition_type, a.acquisition_source,
                        a.storage_location_id
                 FROM accessories a
                 JOIN accessory_kinds k ON k.id = a.accessory_kind_id
                 WHERE (:include_disposed = 1 OR a.status = 'active')
                   -- 021 research.md §1, as list_firearms.
                   AND (:photos = 'any'
                        OR (:photos = 'with') = EXISTS (SELECT 1 FROM photos p WHERE p.accessory_id = a.id))
                   -- 034 research.md §1, as list_firearms.
                   AND (:documents = 'any'
                        OR (:documents = 'with') = {has_documents})
                   -- 023 FR-014, as list_firearms'.
                   AND (:value_over = 0 OR (a.estimated_value IS NOT NULL
                        AND (a.value_updated_on IS NULL OR a.value_updated_on < :value_cutoff)))
                   AND (:verify_over = 0 OR a.verified_on IS NULL OR a.verified_on < :verify_cutoff)
                   {location_filter}
                   AND (:has_query = 0
                        -- 029 research.md §9: a location's name finds its records.
                        OR a.storage_location_id IN (SELECT value FROM json_each(:loc_ids))
                        OR (:short_query = 0 AND a.id IN
                              (SELECT rowid FROM accessories_fts WHERE accessories_fts MATCH :query))
                        -- The names of the accessory's own documents (007 FR-015,
                        -- research.md §19), never those of a record mounted on it.
                        OR (:short_query = 0 AND a.id IN (SELECT d.accessory_id FROM document_attachments d WHERE d.id IN (SELECT rowid FROM document_names_fts WHERE document_names_fts MATCH :query)))
                        OR (:short_query = 1 AND {own_documents})
                        OR (:short_query = 1 AND (
                            k.name LIKE :like ESCAPE '\\'
                            OR a.make LIKE :like ESCAPE '\\'
                            OR a.model LIKE :like ESCAPE '\\'
                            OR a.serial_number LIKE :like ESCAPE '\\'
                            OR a.caliber LIKE :like ESCAPE '\\'
                            OR a.cartridge LIKE :like ESCAPE '\\'
                            OR a.acquisition_source LIKE :like ESCAPE '\\'
                            OR (CASE a.acquisition_type WHEN 'bought' THEN 'Bought' WHEN 'traded' THEN 'Traded' WHEN 'gifted' THEN 'Gift' WHEN 'inherited' THEN 'Inherited' WHEN 'built' THEN 'Built' WHEN 'other' THEN 'Other' END) LIKE :like ESCAPE '\\'
                            OR a.notes LIKE :like ESCAPE '\\')))
                 ORDER BY {order_by}",
                own_documents = OWN_DOCUMENT_NAME_LIKE_SQL,
                has_documents = HAS_DOCUMENTS_SQL,
                sort_value = input.sort.sorted_value("a"),
                order_by = input.sort.order_by("a", "a.make, a.model, k.sort_order, a.id"),
                location_filter = storage_locations::filter_sql("a"),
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
                    let estimated_value = row.get(11)?;
                    let insurance_policy_id = row.get(12)?;
                    let scheduled_coverage_amount = row.get(13)?;
                    let value_updated_on: Option<String> = row.get(15)?;
                    let verified_on: Option<String> = row.get(16)?;
                    let storage_location_id: Option<i64> = row.get(20)?;
                    let summary = AccessorySummary {
                        id: row.get(0)?,
                        accessory_kind_id: row.get(1)?,
                        kind_name: row.get(2)?,
                        generic_thumbnail_key: row.get(3)?,
                        make: row.get(4)?,
                        model: row.get(5)?,
                        serial_number: row.get(6)?,
                        caliber: row.get(7)?,
                        cartridge: row.get(8)?,
                        status: row.get(9)?,
                        thumbnail_photo_id: row.get(10)?,
                        estimated_value,
                        insurance_warning: crate::services::insurance_status::record_warning(
                            crate::models::record::RecordRef::Accessory(row.get(0)?),
                            estimated_value,
                            insurance_policy_id,
                            scheduled_coverage_amount,
                            storage_location_id,
                            &insurance,
                        ),
                        insurance_policy_id,
                        scheduled_coverage_amount,
                        mounted_on: None,
                        mounted_counts: RecordCounts::default(),
                        sort_value: SortValue::from_sql(row.get(17)?),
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
                    let kind_order: i64 = row.get(14)?;
                    let acquired: (Option<AcquisitionType>, Option<String>) =
                        (row.get(18)?, row.get(19)?);
                    Ok((summary, kind_order, acquired))
                },
            )
            .map_err(CommandError::from_db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(CommandError::from_db)?;

        // 006 FR-013, FR-016: the direct host's label and the counts below, from
        // the whole graph once and one label query per table (006 research.md
        // §5, §22).
        let graph = MountGraph::load(conn)?;
        let hosts: Vec<RecordRef> = rows
            .iter()
            .filter_map(|(summary, ..)| graph.host_of(RecordRef::Accessory(summary.id)))
            .collect();
        let host_labels = mounts::labels(conn, &hosts)?;

        // The group each accessory belongs to (006 research.md §12): a map from
        // key to group index, not a search of the groups for every row.
        // "Mounted on" is keyed by the host's `RecordRef`, never its name,
        // because two hosts can share one.
        let mut groups: Vec<AccessoryGroup> = Vec::new();
        let mut order: Vec<GroupOrder> = Vec::new();
        let mut group_index: HashMap<GroupKey, usize> = HashMap::new();
        let mut counts = HashMap::new();
        let location_names = match input.group_by {
            Some(AccessoryGroupBy::StorageLocation) => storage_locations::names(conn)?,
            _ => HashMap::new(),
        };
        for (mut summary, kind_order, (acquisition_type, acquisition_source)) in rows {
            let record = RecordRef::Accessory(summary.id);
            summary.mounted_on =
                graph.host_of(record).and_then(|host| host_labels.get(&host).cloned());
            summary.mounted_counts = graph.count_below(record, &mut counts);
            let unspecified = |text: &Option<String>| {
                text.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)
            };
            let (key, heading, host, rank) = match input.group_by {
                None => (GroupKey::All, "All".to_string(), None, GroupOrder::First),
                Some(AccessoryGroupBy::Kind) => (
                    GroupKey::Text(summary.kind_name.clone()),
                    summary.kind_name.clone(),
                    None,
                    GroupOrder::Listed(kind_order),
                ),
                Some(
                    by @ (AccessoryGroupBy::Make
                    | AccessoryGroupBy::Caliber
                    | AccessoryGroupBy::Cartridge
                    | AccessoryGroupBy::AcquisitionSource),
                ) => {
                    // A make is always there (006 FR-001); caliber and cartridge
                    // may be blank.
                    let value = match by {
                        AccessoryGroupBy::Make => Some(summary.make.clone()),
                        AccessoryGroupBy::Caliber => unspecified(&summary.caliber),
                        AccessoryGroupBy::AcquisitionSource => unspecified(&acquisition_source),
                        _ => unspecified(&summary.cartridge),
                    };
                    match value {
                        Some(text) => (
                            GroupKey::Text(text.clone()),
                            text.clone(),
                            None,
                            GroupOrder::Text(text.into()),
                        ),
                        None => (
                            GroupKey::Text(UNSPECIFIED.to_string()),
                            UNSPECIFIED.to_string(),
                            None,
                            GroupOrder::Last,
                        ),
                    }
                }
                Some(AccessoryGroupBy::AcquisitionType) => match acquisition_type {
                    Some(how) => (
                        GroupKey::Text(how.label().to_string()),
                        how.label().to_string(),
                        None,
                        GroupOrder::Listed(how as i64),
                    ),
                    None => (
                        GroupKey::Text(UNSPECIFIED.to_string()),
                        UNSPECIFIED.to_string(),
                        None,
                        GroupOrder::Last,
                    ),
                },
                Some(AccessoryGroupBy::MountedOn) => match &summary.mounted_on {
                    Some(label) => {
                        let name = mounts::record_name(label);
                        (
                            GroupKey::Host(label.record),
                            name.clone(),
                            Some(label.clone()),
                            GroupOrder::Host(
                                name.into(),
                                label.record.kind() as u8,
                                label.record.id(),
                            ),
                        )
                    }
                    None => (GroupKey::NotMounted, NOT_MOUNTED.to_string(), None, GroupOrder::Last),
                },
                Some(AccessoryGroupBy::StorageLocation) => {
                    match summary.storage_location_id.and_then(|id| location_names.get(&id)) {
                        Some(name) => (
                            GroupKey::Text(name.clone()),
                            name.clone(),
                            None,
                            GroupOrder::Text(name.clone().into()),
                        ),
                        None => (
                            GroupKey::Text(NO_LOCATION.to_string()),
                            NO_LOCATION.to_string(),
                            None,
                            GroupOrder::Last,
                        ),
                    }
                }
            };
            let index = *group_index.entry(key).or_insert_with(|| {
                groups.push(AccessoryGroup { key: heading, host, accessories: Vec::new() });
                order.push(rank);
                groups.len() - 1
            });
            groups[index].accessories.push(summary);
        }

        // Stable sort of the groups by their rank; the accessories within a
        // group keep the query's make, model, kind order.
        let mut ranked: Vec<(GroupOrder, AccessoryGroup)> = order.into_iter().zip(groups).collect();
        ranked.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(ListAccessoriesOutput {
            groups: ranked.into_iter().map(|(_, group)| group).collect(),
            review_periods,
        })
    }

    /// The identity of a group while the rows are being sorted into groups.
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    enum GroupKey {
        All,
        Text(String),
        Host(RecordRef),
        NotMounted,
    }

    /// Where a group goes in the output (006 contracts/tauri-commands.md "Group
    /// order"). Variants of one grouping never mix, so the derived order
    /// between variants only has to put `Last` after the rest.
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    enum GroupOrder {
        First,
        /// The position in a fixed list: the kinds', or How acquired's.
        Listed(i64),
        /// Alphabetical: case-insensitively, then as written.
        Text(CaseFolded),
        /// By the host's name, then the host's kind (firearm first) and id.
        Host(CaseFolded, u8, i64),
        Last,
    }

    /// Text that sorts case-insensitively and falls back to the exact text,
    /// so spellings that differ only in case keep a stable order.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct CaseFolded(String, String);

    impl From<String> for CaseFolded {
        fn from(text: String) -> Self {
            Self(text.to_lowercase(), text)
        }
    }

    impl Ord for CaseFolded {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            self.cmp_key().cmp(&other.cmp_key())
        }
    }

    impl PartialOrd for CaseFolded {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }

    impl CaseFolded {
        fn cmp_key(&self) -> (&str, &str) {
            (&self.0, &self.1)
        }
    }
}

#[tauri::command]
pub async fn create_accessory(
    input: AccessoryInput,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| ops::create_accessory(conn, &input, None))
}

#[tauri::command]
pub async fn update_accessory(
    id: i64,
    input: AccessoryInput,
    mount_changes: Option<Vec<mounts::MountChange>>,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| {
        ops::update_accessory_with_mounted(
            conn,
            id,
            &input,
            mount_changes.as_deref().unwrap_or_default(),
        )
    })
}

#[tauri::command]
pub async fn get_accessory(
    id: i64,
    session: ScopedSession,
) -> Result<AccessoryDetail, CommandError> {
    session.read(|conn| ops::get_accessory(conn, id))
}

#[tauri::command]
pub async fn list_accessories(
    input: ListAccessoriesInput,
    session: ScopedSession,
) -> Result<ListAccessoriesOutput, CommandError> {
    session.read(|conn| ops::list_accessories(conn, &input))
}

#[tauri::command]
pub async fn dispose_accessory(
    id: i64,
    input: DisposeInput,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| ops::dispose_accessory(conn, id, &input))
}

#[tauri::command]
pub async fn reverse_accessory_disposition(
    id: i64,
    input: ReverseAccessoryDispositionInput,
    session: ScopedSession,
) -> Result<Accessory, CommandError> {
    session.write(|conn| ops::reverse_accessory_disposition(conn, id, &input))
}

#[tauri::command]
pub async fn delete_accessory(
    id: i64,
    confirmed: bool,
    session: ScopedSession,
) -> Result<DeleteResult, CommandError> {
    session.write(|conn| ops::delete_accessory(conn, id, confirmed))
}
