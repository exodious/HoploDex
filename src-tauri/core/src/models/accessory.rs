//! 006 data-model.md "Entity: Accessory": the accessory
//! record, its input and its validation.

use std::collections::HashMap;

use rusqlite::Row;
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::models::firearm::{AcquisitionType, DispositionType, FirearmStatus};
use crate::models::record::RecordRef;
use crate::models::rules::{
    DispositionFields, MAX_LONG_TEXT_CHARS, MAX_SHORT_TEXT_CHARS, check_amounts,
    check_coverage_pair, check_dates_and_disposition, check_optional_text_length,
    check_review_dates,
};
use crate::services::entry_text::{EntryField, check_entry_text, check_optional_entry_text};

/// A stored accessory: every column of `accessories`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessory {
    pub id: i64,
    /// 006 FR-019: the record identifier. Set once at creation and never sent
    /// over IPC; only the spreadsheet carries it.
    #[serde(skip)]
    pub uid: String,
    pub accessory_kind_id: i64,
    pub make: String,
    pub model: String,
    pub serial_number: Option<String>,
    pub caliber: Option<String>,
    pub cartridge: Option<String>,
    pub notes: Option<String>,
    pub status: FirearmStatus,
    pub estimated_value: Option<i64>,
    /// 023 FR-001: as `Firearm::value_updated_on`.
    pub value_updated_on: Option<String>,
    /// 023 FR-005: as `Firearm::verified_on`.
    pub verified_on: Option<String>,
    /// 027 FR-001.
    pub acquisition_type: Option<AcquisitionType>,
    pub acquisition_source: Option<String>,
    /// 029 FR-004: the effective storage location, a mounted record's being its host's;
    /// `None` = none. Input for a mounted record is ignored.
    pub storage_location_id: Option<i64>,
    pub acquisition_date: Option<String>,
    pub acquisition_price: Option<i64>,
    pub disposition_type: Option<DispositionType>,
    pub disposition_recipient: Option<String>,
    pub disposition_date: Option<String>,
    pub disposition_price: Option<i64>,
    pub thumbnail_photo_id: Option<i64>,
    pub insurance_policy_id: Option<i64>,
    pub scheduled_coverage_amount: Option<i64>,
    /// 006 research.md §8: the direct host. Not a column: `from_row` leaves it
    /// `None` and the loaders fill it from `mounts`.
    pub mounted_on: Option<RecordRef>,
    pub created_at: String,
    pub updated_at: String,
}

impl Accessory {
    pub fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            uid: row.get("uid")?,
            accessory_kind_id: row.get("accessory_kind_id")?,
            make: row.get("make")?,
            model: row.get("model")?,
            serial_number: row.get("serial_number")?,
            caliber: row.get("caliber")?,
            cartridge: row.get("cartridge")?,
            notes: row.get("notes")?,
            status: row.get("status")?,
            estimated_value: row.get("estimated_value")?,
            value_updated_on: row.get("value_updated_on")?,
            verified_on: row.get("verified_on")?,
            acquisition_type: row.get("acquisition_type")?,
            acquisition_source: row.get("acquisition_source")?,
            storage_location_id: row.get("storage_location_id")?,
            acquisition_date: row.get("acquisition_date")?,
            acquisition_price: row.get("acquisition_price")?,
            disposition_type: row.get("disposition_type")?,
            disposition_recipient: row.get("disposition_recipient")?,
            disposition_date: row.get("disposition_date")?,
            disposition_price: row.get("disposition_price")?,
            thumbnail_photo_id: row.get("thumbnail_photo_id")?,
            insurance_policy_id: row.get("insurance_policy_id")?,
            scheduled_coverage_amount: row.get("scheduled_coverage_amount")?,
            mounted_on: None,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}

/// All `Accessory` fields except `id`, `uid`, `thumbnailPhotoId` and the
/// timestamps, per 006 contracts/tauri-commands.md's `AccessoryInput`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessoryInput {
    pub accessory_kind_id: i64,
    pub make: String,
    pub model: String,
    #[serde(default)]
    pub serial_number: Option<String>,
    #[serde(default)]
    pub caliber: Option<String>,
    #[serde(default)]
    pub cartridge: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    pub status: FirearmStatus,
    #[serde(default)]
    pub estimated_value: Option<i64>,
    /// 023 FR-002, FR-004: as `FirearmInput::value_updated_on`.
    #[serde(default)]
    pub value_updated_on: Option<String>,
    /// 023 FR-009: as `FirearmInput::verified_on`.
    #[serde(default)]
    pub verified_on: Option<String>,
    #[serde(default)]
    /// 027 FR-001.
    pub acquisition_type: Option<AcquisitionType>,
    pub acquisition_source: Option<String>,
    /// 029 FR-004: the effective storage location, a mounted record's being its host's;
    /// `None` = none. Ignored while the saved record is mounted.
    #[serde(default)]
    pub storage_location_id: Option<i64>,
    #[serde(default)]
    pub acquisition_date: Option<String>,
    #[serde(default)]
    pub acquisition_price: Option<i64>,
    #[serde(default)]
    pub disposition_type: Option<DispositionType>,
    #[serde(default)]
    pub disposition_recipient: Option<String>,
    #[serde(default)]
    pub disposition_date: Option<String>,
    #[serde(default)]
    pub disposition_price: Option<i64>,
    #[serde(default)]
    pub insurance_policy_id: Option<i64>,
    #[serde(default)]
    pub scheduled_coverage_amount: Option<i64>,
    /// 006 FR-010; checked and saved by the command, as `FirearmInput`'s.
    #[serde(default)]
    pub mounted_on: Option<RecordRef>,
}

/// The record as an input that would save it unchanged — the starting point
/// for commands that change only part of an accessory (dispose, reverse a
/// disposition, assign coverage).
impl From<&Accessory> for AccessoryInput {
    fn from(accessory: &Accessory) -> Self {
        Self {
            accessory_kind_id: accessory.accessory_kind_id,
            make: accessory.make.clone(),
            model: accessory.model.clone(),
            serial_number: accessory.serial_number.clone(),
            caliber: accessory.caliber.clone(),
            cartridge: accessory.cartridge.clone(),
            notes: accessory.notes.clone(),
            status: accessory.status,
            estimated_value: accessory.estimated_value,
            value_updated_on: accessory.value_updated_on.clone(),
            verified_on: accessory.verified_on.clone(),
            acquisition_type: accessory.acquisition_type,
            acquisition_source: accessory.acquisition_source.clone(),
            storage_location_id: accessory.storage_location_id,
            acquisition_date: accessory.acquisition_date.clone(),
            acquisition_price: accessory.acquisition_price,
            disposition_type: accessory.disposition_type,
            disposition_recipient: accessory.disposition_recipient.clone(),
            disposition_date: accessory.disposition_date.clone(),
            disposition_price: accessory.disposition_price,
            insurance_policy_id: accessory.insurance_policy_id,
            scheduled_coverage_amount: accessory.scheduled_coverage_amount,
            mounted_on: accessory.mounted_on,
        }
    }
}

impl AccessoryInput {
    /// The input as it is stored: every text field is trimmed and a blank
    /// one becomes `None`, as for `FirearmInput` (006 FR-001, FR-003).
    pub fn normalized(&self) -> Self {
        let trimmed = |value: &Option<String>| {
            value.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned)
        };
        Self {
            make: self.make.trim().to_owned(),
            model: self.model.trim().to_owned(),
            serial_number: trimmed(&self.serial_number),
            caliber: trimmed(&self.caliber),
            cartridge: trimmed(&self.cartridge),
            notes: trimmed(&self.notes),
            acquisition_source: trimmed(&self.acquisition_source),
            acquisition_date: trimmed(&self.acquisition_date),
            disposition_recipient: trimmed(&self.disposition_recipient),
            disposition_date: trimmed(&self.disposition_date),
            value_updated_on: trimmed(&self.value_updated_on),
            verified_on: trimmed(&self.verified_on),
            ..self.clone()
        }
    }
}

/// 006 data-model.md "Validation rules", shared by the commands and import
/// (006 FR-024). `stored` is the record an update replaces: 004's entry rules
/// then apply only to a make, model, cartridge or caliber whose trimmed
/// value differs from the stored one, so an existing value over the cap
/// stays valid until that field is edited. Create and import pass `None`.
/// That the kind exists is the command's check (it needs the database).
pub fn validate_accessory_input(
    input: &AccessoryInput,
    stored: Option<&Accessory>,
) -> Result<(), CommandError> {
    let mut errors: HashMap<String, String> = HashMap::new();

    for (field, value, stored_value) in [
        (EntryField::Make, input.make.as_str(), stored.map(|a| a.make.as_str())),
        (EntryField::Model, input.model.as_str(), stored.map(|a| a.model.as_str())),
        (
            EntryField::Cartridge,
            input.cartridge.as_deref().unwrap_or(""),
            stored.map(|a| a.cartridge.as_deref().unwrap_or("")),
        ),
        (
            EntryField::Caliber,
            input.caliber.as_deref().unwrap_or(""),
            stored.map(|a| a.caliber.as_deref().unwrap_or("")),
        ),
        (
            EntryField::AcquisitionSource,
            input.acquisition_source.as_deref().unwrap_or(""),
            stored.map(|a| a.acquisition_source.as_deref().unwrap_or("")),
        ),
    ] {
        if stored_value.is_some_and(|stored| stored.trim() == value.trim()) {
            continue;
        }
        // 006 FR-001: make and model are required, as a firearm's are; a
        // caliber, required of a firearm, is optional here.
        let checked = if field == EntryField::Caliber {
            check_optional_entry_text(field, value)
        } else {
            check_entry_text(field, value)
        };
        if let Err(message) = checked {
            errors.insert(field.ipc_name().into(), message);
        }
    }

    // 008 research.md §10: the free-text maximums.
    for (field, label, value, max) in [
        ("serialNumber", "Serial number", &input.serial_number, MAX_SHORT_TEXT_CHARS),
        ("acquisitionSource", "Acquired from", &input.acquisition_source, MAX_SHORT_TEXT_CHARS),
        (
            "dispositionRecipient",
            "Transferred to",
            &input.disposition_recipient,
            MAX_SHORT_TEXT_CHARS,
        ),
        ("notes", "Notes", &input.notes, MAX_LONG_TEXT_CHARS),
    ] {
        check_optional_text_length(field, label, value, max, &mut errors);
    }

    check_amounts(
        input.estimated_value,
        input.acquisition_price,
        input.disposition_price,
        input.scheduled_coverage_amount,
        &mut errors,
    );

    // Judged against the user's local date, not UTC.
    let today = crate::services::review_dates::today();
    check_dates_and_disposition(
        &DispositionFields {
            noun: "accessory",
            status: input.status,
            acquisition_date: &input.acquisition_date,
            disposition_type: input.disposition_type,
            disposition_recipient: &input.disposition_recipient,
            disposition_date: &input.disposition_date,
            disposition_price: input.disposition_price,
        },
        today,
        &mut errors,
    );
    check_review_dates(
        input.estimated_value,
        &input.value_updated_on,
        &input.verified_on,
        today,
        &mut errors,
    );

    check_coverage_pair(input.insurance_policy_id, input.scheduled_coverage_amount, &mut errors);

    if errors.is_empty() {
        Ok(())
    } else {
        Err(CommandError::validation("The accessory record has validation errors.", errors))
    }
}
