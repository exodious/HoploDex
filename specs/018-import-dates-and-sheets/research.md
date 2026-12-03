# Research: Import Dates and Sheets

## §1 How a workbook's date cells reach import

- **Decision**: In the import helper, a cell `calamine` gives as `DataRef::DateTime` is sent as `YYYY-MM-DD` when it is a date (`ExcelDateTime::is_datetime`) of at least one day: `to_ymd_hms_milli()` gives the year, month and day in the workbook's own date system, and `chrono::NaiveDate::from_ymd_opt` turns them into a date, which refuses Excel's 29 February 1900. Any other date-typed cell (a time of day alone, below one day; a duration; 29 February 1900; a value that isn't a number) is sent as today, as the number it holds. A `DataRef::DateTimeIso` cell (`t="d"`, an ISO 8601 date the cell stores as text) is sent as its date when `NaiveDate::parse_and_remainder(text, "%Y-%m-%d")` reads one followed by nothing or by `T` and a time; otherwise as its text.
- **Rationale**: `calamine` already marks a number cell as a date by its number format (the built-in date formats 14 to 22 and the like, and any custom format with date or time parts) and reads `date1904` from the workbook, passing it to every cell (`XlsxCellReader::new(…, is_1904)`), so 1900 and 1904 workbooks both convert exactly. `to_ymd_hms_milli` needs no `chrono` feature in `calamine`, and the app already depends on `chrono`. Today the helper writes `Data::DateTime(..).to_string()`, the bare day number, which is why every date cell fails.
- **Where**: the helper, where cells become text (`read_sheet`). The frames between helper and app don't change: a row is still a list of strings. The text is at most 10 bytes, under every limit in `limits.rs`.
- **A date cell in a column that isn't a date** gets the same text (spec FR-004): the helper doesn't know which column a cell is in, and the text is closer to what the spreadsheet program shows than the day number.
- **Alternatives considered**: sending typed cells to the app (a frame change, and the app would convert anyway); turning on `calamine`'s `dates` feature for `as_date()` (a feature change for the same result; `to_ymd_hms_milli` is already there).

_Amended 2026-12-02 (#197): the app moved from `chrono`, which RustSec marks unmaintained (RUSTSEC-2026-0543), to `jiff` 1.x. The helper turns `to_ymd_hms_milli()`'s parts into a day with `jiff::civil::Date::new`, which still refuses 29 February 1900, and reads a `t="d"` cell with `BrokenDownTime::parse_prefix("%Y-%m-%d", …)`, followed by nothing or by `T` as before (`import_reader/reader.rs`)._

## §2 Which programs write what

Excel, LibreOffice Calc, Numbers and Google Sheets all store a typed date as a number with a date format; none writes `t="d"` in an ordinary `.xlsx`. Excel for Mac before 2011 defaulted to the 1904 system, and a workbook keeps its system when it moves between programs. A CSV file holds what each cell showed, so a CSV saved from a spreadsheet set to US dates holds `3/1/2024`, and one set to UK dates holds `01/03/2024`; this is where ambiguous written dates come from (§4).

Fixtures: no second spreadsheet program is available to the tests. The workbooks are written by `rust_xlsxwriter` (Rust tests), by the hand-built writer in `e2e/support/spreadsheets.ts` (E2E), and by a hand-built archive in the Rust tests for what `rust_xlsxwriter` can't write (the 1904 system, a `t="d"` cell). Each is a real `.xlsx` read through the real helper; none is a mock.

## §3 Written dates through `chrono`'s format patterns

- **Decision**: `read_written_date(text)` trims the text and tries each of these `chrono` patterns with `NaiveDate::parse_from_str`, collecting the distinct dates read:

  | Form (spec FR-005) | Patterns |
  |---|---|
  | year first | `%Y-%m-%d`, `%Y/%m/%d`, `%Y.%m.%d` |
  | day, month name, year | `%d %B %Y`, `%d-%B-%Y`, `%d %B. %Y` |
  | month name, day, year | `%B %d, %Y`, `%B %d %Y`, `%B. %d, %Y`, `%B. %d %Y` |
  | day and month as numbers, then year | `%d/%m/%Y`, `%m/%d/%Y`, `%d-%m-%Y`, `%m-%d-%Y`, `%d.%m.%Y`, `%m.%d.%Y` |

  `%m` and `%d` take one or two digits. `%B` takes a full English month name or its three-letter abbreviation in any letter case. A space in a pattern matches any run of spaces. The result:
  - no reading: **not a date**; the text goes on to the column's validation unchanged, so its message is today's ("Acquisition date must be a date in YYYY-MM-DD format.");
  - every reading has a year below 1000, and no run of digits in the text is longer than three: **a short year** (§5). The second condition is there because a space in a `chrono` pattern also matches no space, so `%B %d %Y` reads `March 2024` as day 20 of the year 24, which is no date;
  - otherwise, readings with a year below 1000 are dropped; one date left: **that date**; two: **ambiguous** (§4).
- **Rationale**: the owner asked for library parsing, not a date reader of our own (2026-11-28). `chrono` is already a dependency and these patterns cover every recommended form. `%Y` reads one to four digits (and a sign), which is why a two-digit year shows up as year 24, and `202` for a year with a digit dropped as year 202, rather than as no reading; checking the year turns that into FR-006a's message.
- **Dropped, as the owner asked, because `chrono` can't read it through a pattern**: `Sept` (its abbreviations are only the three-letter ones; `Sep` works). Nothing else recommended was dropped.
- **Left out by the owner's choice** (no pattern added): a weekday in front, a date with a time, ordinals.
- **Checked**: `2024-02-30`, `31 April 2024`, `Marchember 1, 2024`, `March 2024`, `45352`, `20240301` give no reading.
- **Alternatives considered**: a regular expression and our own month table (refused by the owner); `dateparser`-style crates (a new dependency, and they guess).

_Amended 2026-12-02 (#197): the patterns are `jiff` 1.x strftime patterns read with `Date::strptime`, 23 of them: `jiff`'s `%B` reads only a full month name, so each pattern with `%B` is followed by a `%b` twin for the three-letter one, and a written date reads as it did under `chrono` (`WRITTEN_DATE_PATTERNS` in `services/spreadsheet.rs`). Any Unicode whitespace is made a plain space before a pattern is tried (`review_dates::spaced`), as `chrono` took it. `%Y` still reads one to four digits and a sign, but no longer reads a signed year past 9999 (owner's decision). `Sept` is still not read._

## §4 Ambiguous written dates

Only the day-and-month-as-numbers patterns can read one text two ways, as day first and month first. When both give real, different dates the row fails (owner, 2026-11-28), naming both readings in the two orders people write them, and the `YYYY-MM-DD` form of each: "acquisition_date: 03/04/2024 could be 3 April 2024 or March 4, 2024. Write it as 2024-04-03 or 2024-03-04." When both give the same date (`04/04/2024`), or only one gives a real date (`13/04/2024`), there is no ambiguity and no message.

The reading order comes from the pattern order: day-first patterns come before month-first ones, so the first distinct date is the day-first reading.

## §5 Years of fewer than four digits

A collection can hold firearms from more than one century (owner, 2026-11-28), so a two-digit year fails its row: "disposition_date: 3/1/24 has a two-digit year. Write the year in full, as in 2024-03-01." The same reason covers a year with a digit dropped (owner, 2026-11-28, at review): `13/04/202` would otherwise import as the year 202, so a year of one or three digits fails the same way, the message counting the digits of the year as written: the last run of digits, or the first when only a year-first form reads it ("has a three-digit year"; `13/04/2` "has a one-digit year"). A date cell shown as `1-Mar-24` is not affected: it holds its full year (§1).

## §6 Sheets that aren't tables

- **Decision**: `TableReader` keeps today's two outcomes for a header it can't use apart: **not a table** (neither `firearm_type` nor `kind`, or both: `NotATable::NeitherColumn`, `NotATable::BothColumns`) and **a table it can't use** (a column named twice), which still stops (FR-014). After a file is read, `Sheets::tables` passes each workbook sheet that is not a table on as a `ReadTable` whose rows are `TableRows::Skipped(reason)`, named by its sheet; a CSV's goes to `finish`, which stops as today (FR-015). A workbook with no firearm or accessory table among its sheets stops with `VALIDATION_ERROR` "{file}: no sheet is a HoploDex firearm or accessory table. A table's header needs a firearm_type or a kind column." (FR-013), per file, so a two-file import stops on either. `collect_tables` collects the skipped sheets into `ImportResult::skipped_sheets`.
- **Rationale**: `read_files` and `import_collection_stoppable` keep their signatures (over 40 call sites in tests), so the skipped sheets travel with the tables they were read beside. A skipped sheet's rows are never kept: `TableReader` already drops a non-table's rows as they arrive.
- **Empty sheets and chart sheets**: a sheet with no cell (a chart sheet, which `calamine` reports as no worksheet) is no header, as today, and is dropped without a notice (FR-010).
- **Hidden sheets**: read as today.
- **The policy table (#54)**: when it adds a third `TableKind`, `recognize` knows its header and it is never skipped; the skip covers whatever `recognize` refuses.

## §7 Performance

Trying all 16 patterns costs 0.56 to 0.98 µs a value in a release build on the Linux development machine (measured with `chrono` 0.4.45: 50,000 values each of `2024-03-01`, `Mar 1, 2024`, `03/04/2024` and a non-date). Ten thousand rows with five dates is 50,000 values, about 50 ms, inside the 1 s action budget with the rest of the import. The helper's conversion is a few arithmetic steps a cell. Nothing is read twice. `import_largest_test` reruns in release.

_Amended 2026-12-02 (#197): this figure was measured on `chrono` 0.4.45 with 16 patterns; the app now tries 23 `jiff` patterns (§3), not re-measured here._

## §8 Security and the attack surface

- The helper still does all file parsing; the app reads a cell's text with `chrono` as it already reads amounts and dates from cell text. A `chrono` pattern can't fail other than by returning an error, and each value is at most `MAX_CELL_CHARS` characters.
- A skipped sheet's name and a written date reach the page only in the import result, rendered as text (React escapes it; no HTML sink). They are not logged (013 FR-016); no new log line is added.
- No command, capability, path, helper mode or limit changes. `docs/attack-surface.md` is unchanged: its `import-export` questions (parsing only in the helper, limits, bounded dates) still hold as asked.
- Threat model: a crafted spreadsheet is out of scope; a malformed one still fails cleanly: a date cell with a value that isn't a number is sent as its text and fails the row, and one past 9999-12-31 converts to that day, which the row's rules refuse as a future date.

_Amended 2026-12-02 (#197): the app reads a cell's text with `jiff` (§1, §3) instead of `chrono`; the reasoning is unchanged._
