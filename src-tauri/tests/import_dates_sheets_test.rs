//! Feature 018: how import reads dates (date cells, written dates) and the
//! sheets of a workbook that aren't tables. Every file is real and read
//! through the real import helper into a real database (`crate::sheets`).
//! Workbooks come from two writers: `rust_xlsxwriter`, and an archive
//! written here part by part for what it can't write (the 1904 date system,
//! an ISO date cell), as another spreadsheet program would
//! (018 research.md §2).

use std::io::Write;
use std::path::{Path, PathBuf};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::import_export::{ImportResult, ImportSessionStore, SkippedSheet};
use rust_xlsxwriter::{Chart, ChartType, ExcelDateTime, Format, Workbook, Worksheet};
use tempfile::TempDir;

use crate::sheets::{
    self, Table, accessory_cells, accessory_table, firearm_cells, firearm_table, messages_for,
    table_with,
};
use crate::support::TestDb;

// --- Helpers -------------------------------------------------------------------------------------

fn import(db: &TestDb, paths: &[&Path]) -> Result<ImportResult, CommandError> {
    sheets::import(&db.conn, &ImportSessionStore::new(), paths)
}

/// `acquisition_date`, `disposition_date` and `registration_approved` of the
/// firearm whose make is `make`.
fn firearm_dates(db: &TestDb, make: &str) -> [Option<String>; 3] {
    db.conn
        .query_row(
            "SELECT acquisition_date, disposition_date, registration_approved \
             FROM firearms WHERE make = ?1",
            [make],
            |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]),
        )
        .unwrap_or_else(|err| panic!("no firearm {make}: {err}"))
}

/// `acquisition_date` and `disposition_date` of the accessory whose make is
/// `make`.
fn accessory_dates(db: &TestDb, make: &str) -> [Option<String>; 2] {
    db.conn
        .query_row(
            "SELECT acquisition_date, disposition_date FROM accessories WHERE make = ?1",
            [make],
            |row| Ok([row.get(0)?, row.get(1)?]),
        )
        .unwrap_or_else(|err| panic!("no accessory {make}: {err}"))
}

fn count(db: &TestDb, table: &str) -> i64 {
    db.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0)).unwrap()
}

fn day(text: &str) -> Option<String> {
    Some(text.to_owned())
}

/// A disposed row's cells, its date given.
fn disposed(date: &str) -> Vec<(&'static str, String)> {
    vec![
        ("status", "disposed".into()),
        ("disposition_type", "sold".into()),
        ("disposition_recipient", "Sam".into()),
        ("disposition_date", date.into()),
    ]
}

fn cells<'a>(owned: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    owned.iter().map(|(name, value)| (*name, value.as_str())).collect()
}

/// The column's index in `table`'s header.
fn col(table: &Table, name: &str) -> u16 {
    sheets::column(table, name) as u16
}

/// Writes `table` as text cells into `sheet`, leaving `skip` (row, column)
/// cells for the caller to write as something else.
fn write_text(sheet: &mut Worksheet, table: &Table, skip: &[(u32, u16)]) {
    for (r, row) in table.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            if !value.is_empty() && !skip.contains(&(r as u32, c as u16)) {
                sheet.write_string(r as u32, c as u16, value).unwrap();
            }
        }
    }
}

/// A date cell of `y-m-d` shown with `format`.
fn write_date(sheet: &mut Worksheet, at: (u32, u16), ymd: (u16, u8, u8), format: &str) {
    let date = ExcelDateTime::from_ymd(ymd.0, ymd.1, ymd.2).unwrap();
    sheet
        .write_datetime_with_format(at.0, at.1, &date, &Format::new().set_num_format(format))
        .unwrap();
}

/// A workbook archive written part by part: `sheets` are `(name, sheet XML
/// body inside <sheetData>)`, `date1904` the workbook's date system. Style 1
/// is the built-in date format 14 (`m/d/yyyy`), as other programs write it.
fn write_parts_workbook(path: &Path, date1904: bool, sheets: &[(&str, String)]) {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut overrides = String::new();
    let mut sheet_list = String::new();
    let mut sheet_rels = String::new();
    for (index, (name, data)) in sheets.iter().enumerate() {
        let n = index + 1;
        overrides.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
        sheet_list.push_str(&format!("<sheet name=\"{name}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>"));
        sheet_rels.push_str(&format!(
            "<Relationship Id=\"rId{n}\" Type=\"{rel}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        ));
        parts.push((
            format!("xl/worksheets/sheet{n}.xml"),
            format!("<worksheet xmlns=\"{main}\"><sheetData>{data}</sheetData></worksheet>"),
        ));
    }
    let styles_id = sheets.len() + 1;
    parts.push((
        "[Content_Types].xml".into(),
        format!(
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
             <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
             <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
             {overrides}</Types>"
        ),
    ));
    parts.push((
        "_rels/.rels".into(),
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"{rel}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
        ),
    ));
    parts.push((
        "xl/workbook.xml".into(),
        format!(
            "<workbook xmlns=\"{main}\" xmlns:r=\"{rel}\"><workbookPr date1904=\"{}\"/>\
             <sheets>{sheet_list}</sheets></workbook>",
            if date1904 { "1" } else { "0" }
        ),
    ));
    parts.push((
        "xl/_rels/workbook.xml.rels".into(),
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             {sheet_rels}<Relationship Id=\"rId{styles_id}\" Type=\"{rel}/styles\" Target=\"styles.xml\"/></Relationships>"
        ),
    ));
    parts.push((
        "xl/styles.xml".into(),
        format!(
            "<styleSheet xmlns=\"{main}\"><fonts count=\"1\"><font/></fonts>\
             <fills count=\"1\"><fill/></fills><borders count=\"1\"><border/></borders>\
             <cellStyleXfs count=\"1\"><xf/></cellStyleXfs>\
             <cellXfs count=\"2\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\" applyNumberFormat=\"1\"/></cellXfs>\
             </styleSheet>"
        ),
    ));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, text) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// A row of inline-string cells and `extra` raw cells (`<c …>…</c>`).
fn parts_row(row: u32, texts: &[&str], extra: &str) -> String {
    let mut cells = String::new();
    for (index, text) in texts.iter().enumerate() {
        let column = char::from(b'A' + index as u8);
        cells.push_str(&format!(
            "<c r=\"{column}{row}\" t=\"inlineStr\"><is><t>{text}</t></is></c>"
        ));
    }
    format!("<row r=\"{row}\">{cells}{extra}</row>")
}

fn firearms_path(dir: &TempDir, name: &str) -> PathBuf {
    dir.path().join(name)
}

// --- 018 US1: date cells -------------------------------------------------------------------------

#[test]
fn date_cells_import_as_their_dates_in_every_date_column_of_both_tables() {
    // 018 US1-1, US1-2, US1-4, US1-5, FR-001, FR-002, FR-008, SC-001.
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let registered: Vec<(&str, String)> =
        vec![("registered_as", "Suppressor".into()), ("registration_form", "Form 4".into())];
    let mut one = disposed("");
    one.extend(registered.clone());
    let firearms = firearm_table(&[
        firearm_cells("Cell1", "A", "C1", &cells(&one)),
        firearm_cells("Cell2", "B", "C2", &cells(&registered)),
    ]);
    let accessories = accessory_table(&[accessory_cells("Optic", &[("make", "AccCell")])]);
    let (acq, disp, appr) = (
        col(&firearms, "acquisition_date"),
        col(&firearms, "disposition_date"),
        col(&firearms, "registration_approved"),
    );
    let (a_acq, a_disp) =
        (col(&accessories, "acquisition_date"), col(&accessories, "disposition_date"));

    let path = firearms_path(&dir, "dates.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet().set_name("Firearms").unwrap();
    write_text(sheet, &firearms, &[]);
    write_date(sheet, (1, acq), (2024, 3, 1), "m/d/yyyy");
    write_date(sheet, (1, disp), (2024, 6, 15), "d-mmm-yy");
    write_date(sheet, (1, appr), (2024, 5, 2), "dddd, mmmm d, yyyy");
    write_date(sheet, (2, acq), (2023, 12, 31), "yyyy-mm-dd");
    let with_time = ExcelDateTime::from_ymd(2024, 1, 9).unwrap().and_hms(14, 30, 0).unwrap();
    sheet
        .write_datetime_with_format(
            2,
            appr,
            &with_time,
            &Format::new().set_num_format("m/d/yyyy h:mm"),
        )
        .unwrap();
    let sheet = workbook.add_worksheet().set_name("Accessories").unwrap();
    // The accessory is disposed too, so its disposition date is read.
    let mut accessories = accessories;
    for (name, value) in disposed("") {
        let c = sheets::column(&accessories, name);
        accessories[1][c] = value;
    }
    write_text(sheet, &accessories, &[]);
    write_date(sheet, (1, a_acq), (2022, 2, 28), "d mmmm yyyy");
    write_date(sheet, (1, a_disp), (2024, 10, 1), "mm/dd/yyyy");
    workbook.save(&path).unwrap();

    let result = import(&db, &[&path]).unwrap();
    assert_eq!(result.imported_count, 3, "{:?}", result.row_errors);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(result.snapped_values.is_empty(), "{:?}", result.snapped_values);
    assert!(result.skipped_sheets.is_empty());
    assert_eq!(
        firearm_dates(&db, "Cell1"),
        [day("2024-03-01"), day("2024-06-15"), day("2024-05-02")]
    );
    assert_eq!(firearm_dates(&db, "Cell2"), [day("2023-12-31"), None, day("2024-01-09")]);
    assert_eq!(accessory_dates(&db, "AccCell"), [day("2022-02-28"), day("2024-10-01")]);
}

#[test]
fn a_1904_workbook_and_an_iso_date_cell_import_as_their_dates() {
    // 018 US1-3, FR-002: 43890 is 1 March 2024 counted from 1904; the
    // second row's cell is an ISO date (`t="d"`).
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let header = [
        "make",
        "model",
        "serial_number",
        "no_serial_attested",
        "caliber",
        "firearm_type",
        "acquisition_date",
    ];
    let data = [
        parts_row(1, &header, ""),
        parts_row(
            2,
            &["Mac1904", "A", "M1", "FALSE", "9mm", "Handgun"],
            "<c r=\"G2\" s=\"1\"><v>43890</v></c>",
        ),
        parts_row(
            3,
            &["IsoCell", "B", "M2", "FALSE", "9mm", "Handgun"],
            "<c r=\"G3\" t=\"d\"><v>2024-03-01T00:00:00</v></c>",
        ),
    ]
    .concat();
    let path = firearms_path(&dir, "mac.xlsx");
    write_parts_workbook(&path, true, &[("Firearms", data)]);

    let result = import(&db, &[&path]).unwrap();
    assert_eq!(result.imported_count, 2, "{:?}", result.row_errors);
    assert_eq!(firearm_dates(&db, "Mac1904")[0], day("2024-03-01"));
    assert_eq!(firearm_dates(&db, "IsoCell")[0], day("2024-03-01"));
}

#[test]
fn a_time_or_a_duration_is_no_date_and_a_date_cell_elsewhere_is_its_date_as_text() {
    // 018 US1-6, FR-003, FR-004; a future date cell is still refused (001 FR-003).
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let firearms = firearm_table(&[
        firearm_cells("Time", "A", "T1", &[]),
        firearm_cells("Duration", "A", "T2", &[]),
        firearm_cells("InNotes", "A", "T3", &[]),
        firearm_cells("InValue", "A", "T4", &[]),
        firearm_cells("Future", "A", "T5", &[]),
    ]);
    let (acq, notes, value) = (
        col(&firearms, "acquisition_date"),
        col(&firearms, "notes"),
        col(&firearms, "estimated_value"),
    );
    let path = firearms_path(&dir, "times.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    write_text(sheet, &firearms, &[(4, value)]);
    sheet.write_number_with_format(1, acq, 0.5, &Format::new().set_num_format("h:mm")).unwrap();
    sheet.write_number_with_format(2, acq, 1.5, &Format::new().set_num_format("[h]:mm")).unwrap();
    write_date(sheet, (3, notes), (2024, 3, 1), "m/d/yyyy");
    write_date(sheet, (4, value), (2024, 3, 1), "m/d/yyyy");
    write_date(sheet, (5, acq), (2099, 1, 1), "m/d/yyyy");
    workbook.save(&path).unwrap();

    let result = import(&db, &[&path]).unwrap();
    let not_a_date = "acquisition_date: Acquisition date must be a date in YYYY-MM-DD format.";
    assert_eq!(messages_for(&result.row_errors, "firearms", 2), [not_a_date]);
    assert_eq!(messages_for(&result.row_errors, "firearms", 3), [not_a_date]);
    assert_eq!(
        messages_for(&result.row_errors, "firearms", 5),
        ["estimated_value: \"2024-03-01\" is not a whole-dollar amount"]
    );
    assert_eq!(
        messages_for(&result.row_errors, "firearms", 6),
        ["acquisition_date: Acquisition date can't be in the future."]
    );
    assert_eq!(result.imported_count, 1, "{:?}", result.row_errors);
    let notes: String = db
        .conn
        .query_row("SELECT notes FROM firearms WHERE make = 'InNotes'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(notes, "2024-03-01");
}

// --- 018 US2: sheets that aren't tables ---------------------------------------------------------

fn notes_sheet() -> Table {
    table_with(
        &["Notes"],
        &[&["Bought at the spring show"], &["firearm_type and kind are columns"]],
    )
}

fn skipped(file: &str, sheet: &str, message: &str) -> SkippedSheet {
    SkippedSheet { file: file.into(), sheet: sheet.into(), message: message.into() }
}

const NEITHER: &str =
    "Its header has no firearm_type, kind, policy_number or storage_location_name column.";
const BOTH: &str = "Its header has both firearm_type and kind; a table has only one of them.";

#[test]
fn a_workbook_imports_its_tables_and_names_each_other_sheet_it_skipped() {
    // 018 US2-1 to US2-3, FR-009 to FR-012.
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = firearms_path(&dir, "inventory.xlsx");
    let firearms = firearm_table(&[firearm_cells("Kept", "A", "K1", &[])]);
    let accessories = accessory_table(&[accessory_cells("Optic", &[("make", "KeptOptic")])]);
    // Rows that would be valid records, on a sheet whose header is no table.
    let both = table_with(
        &["firearm_type", "kind", "make", "model"],
        &[&["Handgun", "Optic", "Odd", "1"]],
    );
    let mut workbook = Workbook::new();
    for (name, table) in [
        ("Firearms", &firearms),
        ("Notes", &notes_sheet()),
        ("Accessories", &accessories),
        ("Both", &both),
        ("Empty", &Vec::new()),
    ] {
        let sheet = workbook.add_worksheet().set_name(name).unwrap();
        write_text(sheet, table, &[]);
    }
    let mut chart = Chart::new(ChartType::Column);
    chart.add_series().set_values("Notes!$A$2:$A$3");
    workbook.add_chartsheet().set_name("Chart").unwrap().insert_chart(0, 0, &chart).unwrap();
    workbook.save(&path).unwrap();

    let result = import(&db, &[&path]).unwrap();
    assert_eq!(result.imported_count, 2, "{:?}", result.row_errors);
    assert_eq!(result.imported_accessory_count, 1);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(
        result.skipped_sheets,
        [skipped("inventory.xlsx", "Notes", NEITHER), skipped("inventory.xlsx", "Both", BOTH)]
    );
    assert_eq!(count(&db, "firearms"), 1);
    assert_eq!(count(&db, "accessories"), 1);
    // As the frontend receives it.
    let json = serde_json::to_value(&result).unwrap();
    assert_eq!(
        json["skippedSheets"][0],
        serde_json::json!({ "file": "inventory.xlsx", "sheet": "Notes", "message": NEITHER })
    );
}

#[test]
fn a_workbook_with_no_table_stops_the_import_and_saves_nothing() {
    // 018 US2-4, FR-013: a sheet that is no table, and sheets that are empty.
    let message = |file: &str| {
        format!(
            "{file}: no sheet is a HoploDex firearm, accessory, policy or storage location \
             table. A table's header needs a firearm_type, a kind, a policy_number or a \
             storage_location_name column."
        )
    };
    let dir = TempDir::new().unwrap();
    let notes_only = firearms_path(&dir, "notes.xlsx");
    sheets::write_workbook(&notes_only, &[("Notes", &notes_sheet())]);
    let empty = firearms_path(&dir, "empty.xlsx");
    sheets::write_workbook(&empty, &[("Sheet1", &Vec::new()), ("Sheet2", &Vec::new())]);
    for (path, name) in [(&notes_only, "notes.xlsx"), (&empty, "empty.xlsx")] {
        let db = TestDb::new();
        let err = import(&db, &[path]).unwrap_err();
        assert_eq!((err.code.as_str(), err.message), ("VALIDATION_ERROR", message(name)));
        assert_eq!(count(&db, "firearms"), 0);
    }

    // Each file of a two-file import: the CSV's firearm is not saved either.
    let db = TestDb::new();
    let csv = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Csv", "A", "X1", &[])]),
    );
    let err = import(&db, &[&csv, &notes_only]).unwrap_err();
    assert_eq!(err.message, message("notes.xlsx"));
    assert_eq!(count(&db, "firearms"), 0);
}

#[test]
fn a_csv_with_no_table_a_column_named_twice_and_two_firearm_sheets_stop_as_before() {
    // 018 US2-5, US2-6, FR-014, FR-015.
    let dir = TempDir::new().unwrap();
    let db = TestDb::new();
    let csv = sheets::csv_in(dir.path(), "notes.csv", &notes_sheet());
    let err = import(&db, &[&csv]).unwrap_err();
    assert_eq!(
        err.message,
        "notes.csv: this isn't a HoploDex firearm, accessory, policy or storage location \
         table. Its header needs a firearm_type, a kind, a policy_number or a \
         storage_location_name column."
    );

    let mut twice = firearm_table(&[firearm_cells("Twice", "A", "W1", &[])]);
    twice[0].push("make".into());
    twice[1].push("Again".into());
    let path = firearms_path(&dir, "twice.xlsx");
    sheets::write_workbook(&path, &[("Notes", &notes_sheet()), ("Firearms", &twice)]);
    let err = import(&db, &[&path]).unwrap_err();
    assert!(err.message.contains("two \"make\" columns"), "{}", err.message);

    let firearms = firearm_table(&[firearm_cells("Two", "A", "W2", &[])]);
    let path = firearms_path(&dir, "two.xlsx");
    sheets::write_workbook(
        &path,
        &[("Notes", &notes_sheet()), ("Mine", &firearms), ("Theirs", &firearms)],
    );
    let err = import(&db, &[&path]).unwrap_err();
    assert!(err.message.contains("both hold firearms"), "{}", err.message);
    assert_eq!(count(&db, "firearms"), 0);
}

// --- 018 US3, US4: written dates -----------------------------------------------------------------

/// Every accepted written form of 1 March 2024 (018 FR-005), and two that
/// only one order reads, as 13 April 2024.
const FORMS: [&str; 15] = [
    "2024-03-01",
    "2024/03/01",
    "2024.3.1",
    "2024-3-1",
    "1 March 2024",
    "1 Mar 2024",
    "1-Mar-2024",
    "1 Mar. 2024",
    "March 1, 2024",
    "Mar 1, 2024",
    "Mar 1 2024",
    "Mar. 1, 2024",
    " MARCH 1, 2024 ",
    "13/04/2024",
    "04/13/2024",
];

fn expected(form: &str) -> Option<String> {
    day(if form.contains("13") { "2024-04-13" } else { "2024-03-01" })
}

/// A firearm table and an accessory table with one row per form, the form in
/// every date column of the row.
fn written_tables() -> (Table, Table) {
    let mut firearm_rows = Vec::new();
    let mut accessory_rows = Vec::new();
    for (index, form) in FORMS.iter().enumerate() {
        let mut row = disposed(form);
        row.extend([
            ("acquisition_date", form.to_string()),
            ("registered_as", "Suppressor".into()),
            ("registration_approved", form.to_string()),
        ]);
        firearm_rows.push(firearm_cells(
            &format!("F{index}"),
            "W",
            &format!("W{index}"),
            &cells(&row),
        ));
        let mut row = disposed(form);
        row.extend([("acquisition_date", form.to_string()), ("make", format!("A{index}"))]);
        accessory_rows.push(accessory_cells("Optic", &cells(&row)));
    }
    (firearm_table(&firearm_rows), accessory_table(&accessory_rows))
}

fn assert_written_dates_imported(db: &TestDb, result: &ImportResult) {
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 2 * FORMS.len());
    // 018 FR-008: nothing about the dates is reported.
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(result.snapped_values.is_empty(), "{:?}", result.snapped_values);
    for (index, form) in FORMS.iter().enumerate() {
        let date = expected(form);
        assert_eq!(
            firearm_dates(db, &format!("F{index}")),
            [date.clone(), date.clone(), date.clone()],
            "{form:?}"
        );
        assert_eq!(accessory_dates(db, &format!("A{index}")), [date.clone(), date], "{form:?}");
    }
}

#[test]
fn every_written_form_imports_in_every_date_column_of_both_csv_tables() {
    // 018 US3-1, US3-2, FR-001, FR-005, FR-008.
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = written_tables();
    let f = sheets::csv_in(dir.path(), "firearms.csv", &firearms);
    let a = sheets::csv_in(dir.path(), "accessories.csv", &accessories);
    let result = import(&db, &[&f, &a]).unwrap();
    assert_written_dates_imported(&db, &result);
}

#[test]
fn every_written_form_imports_from_a_workbooks_text_cells() {
    // 018 US3-4.
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = written_tables();
    let path = firearms_path(&dir, "written.xlsx");
    sheets::write_workbook(&path, &[("Firearms", &firearms), ("Accessories", &accessories)]);
    let result = import(&db, &[&path]).unwrap();
    assert_written_dates_imported(&db, &result);
}

#[test]
fn an_ambiguous_date_or_a_short_year_fails_its_row_in_every_date_column() {
    // 018 US3-3, US3-5, US4-1 to US4-3, FR-006, FR-006a, FR-007.
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let ambiguous = "03/04/2024";
    let short = "3/1/24";
    let mut firearm_rows = Vec::new();
    let mut accessory_rows = Vec::new();
    // Rows 1 to 6: each firearm date column with each bad value.
    for (index, (column, value)) in [
        ("acquisition_date", ambiguous),
        ("disposition_date", ambiguous),
        ("registration_approved", ambiguous),
        ("acquisition_date", short),
        ("disposition_date", short),
        ("registration_approved", short),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = disposed("2024-06-01");
        row.extend([("registered_as", "Suppressor".into()), (column, value.into())]);
        firearm_rows.push(firearm_cells(
            &format!("Bad{index}"),
            "A",
            &format!("B{index}"),
            &cells(&row),
        ));
    }
    // Rows 7 to 9: the same date both ways, one only one way reads, and no date.
    for (index, value) in ["04/04/2024", "13/04/2024", "soon"].into_iter().enumerate() {
        firearm_rows.push(firearm_cells(
            &format!("Fine{index}"),
            "A",
            &format!("G{index}"),
            &[("acquisition_date", value)],
        ));
    }
    for (index, (column, value)) in [
        ("acquisition_date", ambiguous),
        ("disposition_date", ambiguous),
        ("acquisition_date", short),
        ("disposition_date", short),
        ("acquisition_date", "13/04/202"),
        ("disposition_date", "1 Mar 202"),
        ("acquisition_date", "Mar 1, 202"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = disposed("2024-06-01");
        row.extend([(column, value.into()), ("make", format!("Acc{index}"))]);
        accessory_rows.push(accessory_cells("Optic", &cells(&row)));
    }
    let f = sheets::csv_in(dir.path(), "firearms.csv", &firearm_table(&firearm_rows));
    let a = sheets::csv_in(dir.path(), "accessories.csv", &accessory_table(&accessory_rows));
    let result = import(&db, &[&f, &a]).unwrap();

    let could_be = |column: &str| {
        format!(
            "{column}: 03/04/2024 could be 3 April 2024 or March 4, 2024. \
             Write it as 2024-04-03 or 2024-03-04."
        )
    };
    let two_digit = |column: &str| {
        format!("{column}: 3/1/24 has a two-digit year. Write the year in full, as in 2024-03-01.")
    };
    let firearm_columns = ["acquisition_date", "disposition_date", "registration_approved"];
    for (index, column) in firearm_columns.iter().enumerate() {
        assert_eq!(
            messages_for(&result.row_errors, "firearms", index as u64 + 2),
            [could_be(column)]
        );
        assert_eq!(
            messages_for(&result.row_errors, "firearms", index as u64 + 5),
            [two_digit(column)]
        );
    }
    assert_eq!(
        messages_for(&result.row_errors, "firearms", 10),
        ["acquisition_date: Acquisition date must be a date in YYYY-MM-DD format."]
    );
    for (index, column) in ["acquisition_date", "disposition_date"].iter().enumerate() {
        assert_eq!(
            messages_for(&result.row_errors, "accessories", index as u64 + 2),
            [could_be(column)]
        );
        assert_eq!(
            messages_for(&result.row_errors, "accessories", index as u64 + 4),
            [two_digit(column)]
        );
    }
    for (row, (column, value)) in [
        ("acquisition_date", "13/04/202"),
        ("disposition_date", "1 Mar 202"),
        ("acquisition_date", "Mar 1, 202"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            messages_for(&result.row_errors, "accessories", row as u64 + 6),
            [format!(
                "{column}: {value} has a three-digit year. \
                 Write the year in full, as in 2024-03-01."
            )]
        );
    }
    assert_eq!(result.row_errors.len(), 14, "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 2);
    assert_eq!(firearm_dates(&db, "Fine0")[0], day("2024-04-04"));
    assert_eq!(firearm_dates(&db, "Fine1")[0], day("2024-04-13"));
    assert_eq!(count(&db, "accessories"), 0);
}
