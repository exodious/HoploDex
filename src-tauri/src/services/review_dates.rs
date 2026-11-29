//! When a record's estimated value was last updated and when it was last
//! physically verified (023 FR-001, FR-005), and how old each may get before it
//! is out of date (023 FR-013). The cutoffs are worked out here once, so the
//! lists' flags, the filters and the Insurance page's line agree
//! (023 research.md §5).

use chrono::{Months, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;

use crate::commands::CommandError;

/// The periods a database may choose, in months (023 FR-013).
pub const PERIOD_MONTHS: [u32; 6] = [3, 6, 12, 24, 36, 60];

/// The database's two periods, in months.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPeriods {
    pub value_months: u32,
    pub verification_months: u32,
}

impl ReviewPeriods {
    pub fn load(conn: &Connection) -> Result<Self, CommandError> {
        conn.query_row(
            "SELECT value_review_months, verification_review_months FROM collection_settings",
            [],
            |row| Ok(Self { value_months: row.get(0)?, verification_months: row.get(1)? }),
        )
        .map_err(CommandError::from_db)
    }

    /// The two cutoffs on `today`.
    pub fn cutoffs(self, today: NaiveDate) -> Cutoffs {
        Cutoffs {
            value: cutoff(today, self.value_months),
            verification: cutoff(today, self.verification_months),
        }
    }
}

/// The first day that is not out of date: a date before it is (023 Edge
/// Cases: "before the same day of the month a year ago").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cutoffs {
    pub value: NaiveDate,
    pub verification: NaiveDate,
}

impl Cutoffs {
    /// The cutoffs as the list statements bind them.
    pub fn as_sql(self) -> (String, String) {
        (day(self.value), day(self.verification))
    }
}

/// `today` less `months`. chrono clamps to the month's last day, so Feb 29
/// less a year is Feb 28 (023 Edge Cases).
pub fn cutoff(today: NaiveDate, months: u32) -> NaiveDate {
    today.checked_sub_months(Months::new(months)).unwrap_or(NaiveDate::MIN)
}

/// A stored day, `YYYY-MM-DD`.
pub fn day(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// A list's filter by one of the two dates (023 FR-014): every record, or
/// those whose date is none or before its period's cutoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewFilter {
    #[default]
    Any,
    Over,
}

impl ReviewFilter {
    /// Whether the list statements apply the cutoff (`:value_over`, `:verify_over`).
    pub fn is_over(self) -> bool {
        self == Self::Over
    }
}

/// The local calendar day, as the forms' date checks judge it.
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// 023 FR-014, FR-017: a record with a value whose value date is none or
/// before the cutoff. Stored days are `YYYY-MM-DD`, so text order is day order.
pub fn value_overdue(
    estimated_value: Option<i64>,
    value_updated_on: Option<&str>,
    cutoff: &str,
) -> bool {
    estimated_value.is_some() && value_updated_on.is_none_or(|on| on < cutoff)
}

/// 023 FR-014: a record never verified or verified before the cutoff.
pub fn verification_due(verified_on: Option<&str>, cutoff: &str) -> bool {
    verified_on.is_none_or(|on| on < cutoff)
}

/// The value date a save stores (023 FR-002, 023 research.md §2; 023 data-model.md's
/// table). `stored` is the record an update replaces, as its amount and value
/// date; `None` on create. `sent` is the day the form or the spreadsheet gave,
/// already checked. The refusal of a day with no amount is the input's check.
pub fn value_date_to_store(
    stored: Option<(Option<i64>, Option<&str>)>,
    amount: Option<i64>,
    sent: Option<&str>,
    today: NaiveDate,
) -> Option<String> {
    amount?;
    let today = || day(today);
    match stored {
        None => Some(sent.map_or_else(today, str::to_owned)),
        Some((stored_amount, stored_date)) => match sent {
            Some(sent) if Some(sent) != stored_date => Some(sent.to_owned()),
            _ if stored_amount != amount => Some(today()),
            _ => stored_date.map(str::to_owned),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_cutoff_is_the_same_day_of_the_month_that_many_months_back() {
        let today = date("2026-11-29");
        let expected = [
            (3, "2026-08-29"),
            (6, "2026-05-29"),
            (12, "2025-11-29"),
            (24, "2024-11-29"),
            (36, "2023-11-29"),
            (60, "2021-11-29"),
        ];
        for (months, day_back) in expected {
            assert_eq!(cutoff(today, months), date(day_back), "{months} months");
        }
        assert_eq!(PERIOD_MONTHS, [3, 6, 12, 24, 36, 60]);
    }

    #[test]
    fn feb_29_counts_as_feb_28_in_other_years() {
        // 023 Edge Cases.
        assert_eq!(cutoff(date("2028-02-29"), 12), date("2027-02-28"));
        assert_eq!(cutoff(date("2026-05-31"), 3), date("2026-02-28"));
    }

    #[test]
    fn exactly_the_cutoff_day_is_not_over() {
        let cutoff = "2025-11-29";
        assert!(!value_overdue(Some(1), Some("2025-11-29"), cutoff));
        assert!(value_overdue(Some(1), Some("2025-11-28"), cutoff));
        assert!(!verification_due(Some("2025-11-29"), cutoff));
        assert!(verification_due(Some("2025-11-28"), cutoff));
    }

    #[test]
    fn undated_is_out_of_date_and_no_value_never_is() {
        let cutoff = "2025-11-29";
        assert!(value_overdue(Some(0), None, cutoff), "$0 is a value (020 FR-001)");
        assert!(!value_overdue(None, None, cutoff));
        assert!(verification_due(None, cutoff));
    }

    #[test]
    fn the_value_date_follows_data_models_table() {
        let today = date("2026-11-29");
        let t = Some("2026-11-29".to_string());
        let d = |s: &str| Some(s.to_string());
        // create
        assert_eq!(value_date_to_store(None, None, None, today), None);
        assert_eq!(value_date_to_store(None, Some(500), None, today), t);
        assert_eq!(
            value_date_to_store(None, Some(500), Some("2025-03-03"), today),
            d("2025-03-03")
        );
        // update: cleared
        assert_eq!(
            value_date_to_store(Some((Some(500), Some("2025-03-03"))), None, None, today),
            None
        );
        // update: unchanged amount, no date or the stored one
        let stored = Some((Some(500), Some("2025-03-03")));
        assert_eq!(value_date_to_store(stored, Some(500), None, today), d("2025-03-03"));
        assert_eq!(
            value_date_to_store(stored, Some(500), Some("2025-03-03"), today),
            d("2025-03-03")
        );
        assert_eq!(value_date_to_store(Some((Some(500), None)), Some(500), None, today), None);
        // update: changed amount, no date or the stored one
        assert_eq!(value_date_to_store(stored, Some(600), None, today), t);
        assert_eq!(value_date_to_store(stored, Some(600), Some("2025-03-03"), today), t);
        assert_eq!(value_date_to_store(Some((None, None)), Some(600), None, today), t);
        // update: another day sent
        assert_eq!(
            value_date_to_store(stored, Some(500), Some("2024-01-01"), today),
            d("2024-01-01")
        );
        assert_eq!(
            value_date_to_store(stored, Some(600), Some("2024-01-01"), today),
            d("2024-01-01")
        );
    }
}
