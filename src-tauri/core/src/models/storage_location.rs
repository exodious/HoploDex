//! 029 data-model.md "storage_locations": a place the collection is kept.

use std::collections::HashMap;

use rusqlite::Row;
use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::models::rules::{
    MAX_LONG_TEXT_CHARS, MAX_SHORT_TEXT_CHARS, check_optional_text_length, check_text_length,
};

/// What the lists call records with no location, so no location may be
/// named it (029 FR-001).
pub const NO_LOCATION: &str = "No storage location";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StorageLocation {
    pub id: i64,
    pub name: String,
    pub notes: Option<String>,
}

impl StorageLocation {
    pub fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self { id: row.get("id")?, name: row.get("name")?, notes: row.get("notes")? })
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageLocationInput {
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
}

impl StorageLocationInput {
    /// As stored: the name trimmed, blank notes none (029 FR-001).
    pub fn normalized(&self) -> Self {
        Self {
            name: self.name.trim().to_owned(),
            notes: self
                .notes
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_owned),
        }
    }
}

/// The name rules of 029 FR-001, as `Err(message)` for the field. Also the
/// import's rule for a name in a row.
pub fn check_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name is required.".into());
    }
    check_text_length("Name", name, MAX_SHORT_TEXT_CHARS)?;
    if name.chars().any(char::is_control) {
        return Err("Name has to fit on one line.".into());
    }
    if name.eq_ignore_ascii_case(NO_LOCATION) {
        return Err(format!(
            "\"{NO_LOCATION}\" is what the lists call records with no location, so it can't be a location's name."
        ));
    }
    Ok(())
}

pub fn validate_storage_location_input(input: &StorageLocationInput) -> Result<(), CommandError> {
    let mut errors: HashMap<String, String> = HashMap::new();
    if let Err(message) = check_name(&input.name) {
        errors.insert("name".into(), message);
    }
    check_optional_text_length("notes", "Notes", &input.notes, MAX_LONG_TEXT_CHARS, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CommandError::validation("The storage location has validation errors.", errors))
    }
}
