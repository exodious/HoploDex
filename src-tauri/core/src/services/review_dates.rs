//! When a record's estimated value was last updated and when it was last
//! physically verified (023 FR-001, FR-005), and how old each may get before it
//! is out of date (023 FR-013). The cutoffs are worked out here once, so the
//! lists' `value_overdue`, the filters and the Insurance page's line agree
//! (023 research.md §5).

use std::borrow::Cow;

use jiff::Span;
use jiff::civil::Date;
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
    pub fn cutoffs(self, today: Date) -> Cutoffs {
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
    pub value: Date,
    pub verification: Date,
}

impl Cutoffs {
    /// The cutoffs as the list statements bind them.
    pub fn as_sql(self) -> (String, String) {
        (day(self.value), day(self.verification))
    }
}

/// `today` less `months`. jiff clamps to the month's last day, so Feb 29
/// less a year is Feb 28 (023 Edge Cases).
pub fn cutoff(today: Date, months: u32) -> Date {
    Span::new()
        .try_months(i64::from(months))
        .and_then(|span| today.checked_sub(span))
        .unwrap_or(Date::MIN)
}

/// A stored day, `YYYY-MM-DD`. A year before 1 keeps four digits after its
/// sign (`-0001-01-01`), as chrono wrote it, where jiff's `%Y` writes `-001`.
pub fn day(date: Date) -> String {
    let year = date.year();
    let sign = if year < 0 { "-" } else { "" };
    format!("{sign}{:04}-{:02}-{:02}", year.unsigned_abs(), date.month(), date.day())
}

/// `text` with every Unicode whitespace character made a plain space. chrono
/// took any whitespace where a date pattern has a space, or before a number;
/// jiff takes only ASCII, so a date read through this reads as it did.
pub fn spaced(text: &str) -> Cow<'_, str> {
    if text.chars().all(|c| c == ' ' || !c.is_whitespace()) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect())
    }
}

/// The day `text` reads as by a strftime `pattern`, whitespace as [`spaced`].
pub fn parse_day(text: &str, pattern: &str) -> Option<Date> {
    Date::strptime(pattern, spaced(text).as_ref()).ok()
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
pub fn today() -> Date {
    jiff::ZonedDateTime::now().date()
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

/// 023 FR-013, 039 FR-006: a record whose verification date is none or before
/// the cutoff; any record can be due, with a value or without.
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
    today: Date,
) -> Option<String> {
    amount?;
    if let Some(sent) = sent {
        return Some(sent.to_owned());
    }
    match stored {
        Some((stored_amount, stored_date)) if stored_amount == amount => {
            stored_date.map(str::to_owned)
        }
        _ => Some(day(today)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        parse_day(text, "%Y-%m-%d").unwrap()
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
    fn a_day_is_written_as_chrono_wrote_it() {
        // #197: jiff's `%Y` writes a year before 1 as `-001`; chrono, and so a
        // stored day, as `-0001`.
        assert_eq!(day(Date::new(2024, 3, 1).unwrap()), "2024-03-01");
        assert_eq!(day(Date::new(999, 12, 31).unwrap()), "0999-12-31");
        assert_eq!(day(Date::new(0, 1, 1).unwrap()), "0000-01-01");
        assert_eq!(day(Date::new(-1, 1, 1).unwrap()), "-0001-01-01");
        assert_eq!(day(Date::new(9999, 12, 31).unwrap()), "9999-12-31");
        assert_eq!(parse_day("-0001-01-01", "%Y-%m-%d").map(day).as_deref(), Some("-0001-01-01"));
    }

    #[test]
    fn any_whitespace_reads_as_a_space_as_chrono_read_it() {
        // #197: chrono took a no-break or other Unicode space where a pattern
        // has a space or before a number; jiff takes only ASCII ones.
        assert_eq!(parse_day("2024-\u{a0}3-01", "%Y-%m-%d"), Some(date("2024-03-01")));
        assert_eq!(parse_day("1\u{2009}March\u{a0}2024", "%d %B %Y"), Some(date("2024-03-01")));
        assert_eq!(spaced("plain text"), "plain text");
        assert_eq!(spaced("a\u{a0}b\tc"), "a b c");
    }

    #[test]
    fn a_year_past_9999_is_no_day() {
        // #197 (owner, 2026-12-03): chrono read a signed five-digit year; jiff's
        // days end at 9999.
        assert_eq!(parse_day("+12024-01-01", "%Y-%m-%d"), None);
        assert_eq!(parse_day("12024-01-01", "%Y-%m-%d"), None);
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
    }

    #[test]
    fn undated_is_out_of_date_and_no_value_never_is() {
        let cutoff = "2025-11-29";
        assert!(value_overdue(Some(0), None, cutoff), "$0 is a value (020 FR-001)");
        assert!(!value_overdue(None, None, cutoff));
    }

    #[test]
    fn verification_is_due_when_none_or_before_the_cutoff() {
        let cutoff = "2025-11-29";
        assert!(!verification_due(Some("2025-11-29"), cutoff), "the cutoff day is in period");
        assert!(verification_due(Some("2025-11-28"), cutoff));
        assert!(verification_due(None, cutoff), "never verified is due");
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
        // update: changed amount, no date
        assert_eq!(value_date_to_store(stored, Some(600), None, today), t);
        assert_eq!(value_date_to_store(Some((None, None)), Some(600), None, today), t);
        // update: changed amount, the stored date sent (023 FR-021; D10)
        assert_eq!(
            value_date_to_store(stored, Some(600), Some("2025-03-03"), today),
            d("2025-03-03")
        );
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
