//! The order `list_firearms` and `list_accessories` list in (022 FR-001 to
//! FR-006; 022 contracts/tauri-commands.md): a closed set of fields and a
//! direction, turned into the statement's `ORDER BY` and the column that
//! carries the sorted value back (022 research.md §1 to §3).

use serde::{Deserialize, Serialize};

/// What the list is sorted by. The names are the columns'; the page's words
/// ("Est. value", "Date added") are the frontend's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    /// Today's order, and the default.
    #[default]
    MakeModel,
    EstimatedValue,
    AcquisitionPrice,
    AcquisitionDate,
    /// Firearms only: accessories record none (022 FR-013).
    YearOfManufacture,
    CreatedAt,
    UpdatedAt,
    /// 023 FR-016: the day the value was last updated, and the day last verified.
    ValueUpdatedOn,
    VerifiedOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}

/// Both fields are required when `sort` is sent, so no direction is guessed
/// (022 research.md §1); `sort` itself defaults to make and model, A to Z.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub struct ListSort {
    pub by: SortBy,
    pub direction: SortDirection,
}

/// The sorted value of one record, for the line the page shows under it
/// (022 FR-011, research.md §3): money and years as numbers, dates as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SortValue {
    Number(i64),
    Text(String),
}

impl SortValue {
    /// A `sort_value` column as read; `NULL` (nothing recorded, or a sort
    /// whose value the list already shows) is none.
    pub fn from_sql(value: rusqlite::types::Value) -> Option<Self> {
        match value {
            rusqlite::types::Value::Integer(number) => Some(Self::Number(number)),
            rusqlite::types::Value::Text(text) => Some(Self::Text(text)),
            _ => None,
        }
    }
}

// Every piece of SQL below is a fixed string chosen by matching the enum, and
// `alias` is a literal at each call site: no text from the input reaches the
// statement (022 research.md §2, §8).
impl ListSort {
    /// The sorted value, `None` for make and model. A blank acquisition date,
    /// which only a hand-made call could store, counts as none.
    fn value(self, alias: &str) -> Option<String> {
        let column = match self.by {
            SortBy::MakeModel => return None,
            SortBy::EstimatedValue => "estimated_value",
            SortBy::AcquisitionPrice => "acquisition_price",
            SortBy::AcquisitionDate => {
                return Some(format!("NULLIF(TRIM({alias}.acquisition_date), '')"));
            }
            SortBy::YearOfManufacture => "year_of_manufacture",
            SortBy::CreatedAt => "created_at",
            SortBy::UpdatedAt => "updated_at",
            SortBy::ValueUpdatedOn => "value_updated_on",
            SortBy::VerifiedOn => "verified_on",
        };
        Some(format!("{alias}.{column}"))
    }

    /// The column the statement selects as `sort_value`: `NULL` for make and
    /// model and for the estimated value, which the list already shows
    /// (022 FR-011), and for 023's dates, which every summary carries
    /// (023 research.md §6).
    pub fn sorted_value(self, alias: &str) -> String {
        match (self.by, self.value(alias)) {
            (SortBy::EstimatedValue | SortBy::ValueUpdatedOn | SortBy::VerifiedOn, _)
            | (_, None) => "NULL".to_string(),
            (_, Some(value)) => value,
        }
    }

    /// The statement's `ORDER BY` terms (022 research.md §2): the sorted value
    /// with the records that have none last in both directions, then `ties`,
    /// always ascending (022 FR-003, FR-004). Make and model sort in the
    /// chosen direction; `ties` must start with them, as `<alias>.make,
    /// <alias>.model`, and the rest of it follows in its own order.
    pub fn order_by(self, alias: &str, ties: &str) -> String {
        let direction = match self.direction {
            SortDirection::Asc => "ASC",
            SortDirection::Desc => "DESC",
        };
        match (self.by, self.value(alias)) {
            // 023 FR-016: an undated record is older than any date, so SQLite's
            // own NULL order (first going up, last going down) is the one
            // wanted; under the value date, records with no value come last
            // both ways (023 research.md §6).
            (SortBy::ValueUpdatedOn, Some(value)) => {
                format!("{alias}.estimated_value IS NULL, {value} {direction}, {ties}")
            }
            (SortBy::VerifiedOn, Some(value)) => format!("{value} {direction}, {ties}"),
            (_, Some(value)) => format!("{value} IS NULL, {value} {direction}, {ties}"),
            (_, None) => {
                let rest = ties
                    .strip_prefix(&format!("{alias}.make, {alias}.model, "))
                    .expect("ties start with make and model");
                format!("{alias}.make {direction}, {alias}.model {direction}, {rest}")
            }
        }
    }
}
