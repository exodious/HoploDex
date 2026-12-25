//! The import's reader against the real import helper (008 T050, research.md
//! §8, §9, §11): `import_reader::read_files` starts
//! `CARGO_BIN_EXE_hoplodex --import-helper` for each file and returns the
//! tables it read, or refuses the whole import.
//!
//! - Each file of 008 T049's hostile corpus (`support/hostile_spreadsheets.rs`) is
//!   refused within 5 s, with `IMPORT_LIMIT_EXCEEDED` naming the limit, the
//!   file and a workbook's sheet, or with `VALIDATION_ERROR` "<file>: could not
//!   read the file."; this process's resident memory rises by no more than
//!   512 MB while it is read, and the helper is gone afterwards. The helper may
//!   die on a crafted file; the app does not.
//! - A stop by the user ends the reading within 1 s at several points in a
//!   large valid file (`OPERATION_STOPPED`); a lock, a sleep or a quit, seen as
//!   the session no longer being the current one, ends it within 1 s too, with
//!   `DATABASE_CLOSED` whether or not the user also stopped it (008 research.md
//!   §11). Nothing is returned, so nothing is imported.
//! - What the app's own export writes (a workbook, and two CSV files) reads
//!   back as the tables `read_table` expects.
//!
//! The memory is this process's own, so every test here takes one lock: under
//! `cargo test` they run one at a time (nextest gives each its own process).

#[path = "support/preview_support.rs"]
mod preview_support;
mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::import_export::ops as import_export_ops;
use hoplodex_lib::commands::import_export::{ImportFile, ImportSessionStore, RowError};
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::services::import_reader::limits::{ImportLimit, MAX_ROWS};
use hoplodex_lib::services::import_reader::read_files;
use hoplodex_lib::services::preview::{HelperHandle, HelperLimits};
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::{ReadTable, SpreadsheetFormat, TableRows};
use serde_json::{Value, json};
use support::TestDb;
use support::hostile_spreadsheets::{
    self as hostile, Expect, large_valid_csv, large_valid_workbook, valid_export_csv,
    valid_export_workbook,
};
use tempfile::TempDir;

const HELPER: &str = env!("CARGO_BIN_EXE_hoplodex");
const IMPORT_HELPER: &str = "--import-helper";

/// The most a file may cost this process while it is read (008 SC-002).
const MEMORY_BUDGET: u64 = 512 * 1024 * 1024;
/// How long a refusal may take (008 SC-002).
const REFUSAL_BUDGET: Duration = Duration::from_secs(5);
/// The corpus cases a debug build is slow at, since part of their reading is
/// unoptimized there (HoploDex's own code, and generic code compiled with it).
/// The zip bomb takes about 2 s in the Linux dev container and over 5 s on a Linux
/// runner, against 0.15 s in release. A workbook of sixteen sheets past the cell
/// limit in its thirteenth (`calamine`'s and `quick-xml`'s generic parsing, two
/// million cells) takes about 5 s there against 1.3 s. 008 SC-002's 5 s is a
/// release budget (008 research.md §19), enforced only by `release.mjs checks`
/// (`HOPLODEX_BUDGETS=1`) on the `e2e` profile; a release's CI E2E jobs run the
/// file there too and only log the times (docs/development/testing.md). A debug
/// build's budget is `DEBUG_FACTOR` times as long, so without the switch only a
/// refusal far too slow is noted.
const SLOW_IN_DEBUG: &[&str] = &["zip-bomb", "cells-16-sheets"];
const DEBUG_FACTOR: u32 = 12;
/// How long a stop, a lock or a sleep may take to end the reading (008 SC-004).
const STOP_BUDGET: Duration = Duration::from_secs(1);

fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn import_file(path: &Path) -> ImportFile {
    let format = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx")) {
        SpreadsheetFormat::Xlsx
    } else {
        SpreadsheetFormat::Csv
    };
    ImportFile { file_path: path.to_path_buf(), format }
}

fn files(paths: &[PathBuf]) -> Vec<ImportFile> {
    paths.iter().map(|p| import_file(p)).collect()
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

// ------------------------------------------------------------------ memory

/// This process's resident memory, in bytes. (On macOS `libc` marks its Mach
/// calls deprecated in favor of a crate this project doesn't use.)
#[allow(deprecated)]
fn resident_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").expect("/proc/self/status");
        let kb = status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:"))
            .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
            .expect("VmRSS");
        kb * 1024
    }
    #[cfg(target_os = "macos")]
    {
        let mut info: libc::mach_task_basic_info = unsafe { std::mem::zeroed() };
        let mut count = libc::MACH_TASK_BASIC_INFO_COUNT;
        // SAFETY: `info` is the structure `MACH_TASK_BASIC_INFO` fills, and
        // `count` is its size in words.
        let result = unsafe {
            libc::task_info(
                libc::mach_task_self(),
                libc::MACH_TASK_BASIC_INFO,
                &mut info as *mut _ as libc::task_info_t,
                &mut count,
            )
        };
        assert_eq!(result, 0, "task_info");
        info.resident_size
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        // SAFETY: the structure is zeroed and sized, and the handle is the
        // process's own pseudo handle.
        unsafe {
            let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            assert_ne!(K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb), 0);
            counters.WorkingSetSize as u64
        }
    }
}

/// Samples this process's resident memory while a file is read.
struct PeakMemory {
    stop: Arc<AtomicBool>,
    peak: Arc<AtomicU64>,
    sampler: Option<thread::JoinHandle<()>>,
    before: u64,
}

impl PeakMemory {
    fn start() -> Self {
        let before = resident_bytes();
        let stop = Arc::new(AtomicBool::new(false));
        let peak = Arc::new(AtomicU64::new(before));
        let sampler = {
            let (stop, peak) = (Arc::clone(&stop), Arc::clone(&peak));
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    peak.fetch_max(resident_bytes(), Ordering::Relaxed);
                    thread::sleep(Duration::from_millis(2));
                }
            })
        };
        Self { stop, peak, sampler: Some(sampler), before }
    }

    /// How far above where it began the memory rose.
    fn finish(mut self) -> u64 {
        self.stop.store(true, Ordering::Relaxed);
        self.sampler.take().unwrap().join().unwrap();
        self.peak.load(Ordering::Relaxed).saturating_sub(self.before)
    }
}

// ----------------------------------------------------------------- reading

fn read(files: &[ImportFile]) -> Result<Vec<ReadTable>, CommandError> {
    read_files(Path::new(HELPER), files, &|| false, &|| true, &mut |_, _, _| {})
}

fn no_helper_runs() -> bool {
    preview_support::wait_for(Duration::from_secs(3), || {
        preview_support::helper_children_of(IMPORT_HELPER).is_empty()
    })
}

fn limit_of(error: &CommandError) -> (String, Option<String>, ImportLimit) {
    assert_eq!(error.code, "IMPORT_LIMIT_EXCEEDED", "{error:?}");
    let details = error.details.as_deref().expect("details");
    let file = details["file"].as_str().expect("details.file").to_owned();
    let sheet = details.get("sheet").map(|s| s.as_str().expect("details.sheet").to_owned());
    let limit: ImportLimit = serde_json::from_value(details["limit"].clone()).expect("limit");
    (file, sheet, limit)
}

fn run_case(name: &str) {
    let _serial = serial();
    let case = hostile::corpus().into_iter().find(|c| c.name == name).expect("a corpus case");
    let dir = TempDir::new().unwrap();
    let paths = case.build(dir.path());
    let files = files(&paths);
    let budget = if cfg!(debug_assertions) && SLOW_IN_DEBUG.contains(&name) {
        REFUSAL_BUDGET * DEBUG_FACTOR
    } else {
        REFUSAL_BUDGET
    };

    support::assert_budget(name, budget, || {
        let memory = PeakMemory::start();
        let began = Instant::now();
        let outcome = read(&files);
        let took = began.elapsed();
        let rise = memory.finish();
        println!("{name}: refused in {took:?}, memory rose {} MB", rise / (1024 * 1024));

        let error = outcome.expect_err("the file is refused");
        match case.expect {
            Expect::Refused { file, .. } => {
                let (named, sheet, limit) = limit_of(&error);
                assert_eq!(named, file_name(&paths[file]), "{error:?}");
                assert!(
                    case.expect.accepts_refusal(file, limit, sheet.as_deref()),
                    "{name}: refused for {limit:?} in {sheet:?}, expected {:?}: {error:?}",
                    case.expect
                );
                assert_eq!(error.message, limit.message(&named, sheet.as_deref()));
            }
            Expect::Unreadable => {
                assert_eq!(error.code, "VALIDATION_ERROR", "{error:?}");
                assert_eq!(
                    error.message,
                    format!("{}: could not read the file.", file_name(&paths[0])),
                    "no parser detail is shown"
                );
            }
        }
        assert!(rise <= MEMORY_BUDGET, "{name}: memory rose {} MB", rise / (1024 * 1024));
        assert!(no_helper_runs(), "{name}: the helper is still running");
        took
    });
}

macro_rules! corpus_cases {
    ($($test:ident => $case:literal),* $(,)?) => {
        $(
            #[test]
            fn $test() {
                run_case($case);
            }
        )*
        const CASES: &[&str] = &[$($case),*];
    };
}

corpus_cases! {
    shared_strings_declared_as_u64_max => "shared-u64-max",
    shared_strings_declared_one_over_the_limit => "shared-2000001",
    two_cells_in_the_far_corners => "corner-cells",
    a_zip_bomb => "zip-bomb",
    a_thousand_and_one_parts => "zip-entries",
    seventeen_sheets => "sheets-17",
    a_workbook_of_25001_rows => "rows-over-xlsx",
    a_workbook_row_of_257_cells => "columns-xlsx",
    sixteen_sheets_past_the_cell_limit => "cells-16-sheets",
    sparse_rows_padded_past_the_cell_limit => "cells-sparse",
    a_workbook_cell_of_32768_characters => "cell-text-xlsx",
    a_workbook_past_the_text_limit => "total-text",
    a_csv_of_25001_rows => "rows-over-csv",
    a_csv_row_of_257_cells => "columns-csv",
    a_csv_cell_of_32768_characters => "cell-text-csv",
    a_csv_field_of_200_mb => "field-200mb",
    a_csv_field_of_300_mb => "field-300mb",
    a_csv_of_empty_cells_past_the_cell_limit => "commas",
    a_csv_one_byte_over_256_mib => "csv-over-256mib",
    a_workbook_cut_in_half => "truncated",
    a_workbook_without_its_directory_end => "truncated-directory",
    a_workbook_with_flipped_bits => "bit-flipped",
    a_workbook_with_flipped_bits_in_its_parts => "bit-flipped-data",
    a_workbook_with_a_flipped_directory_signature => "bit-flipped-directory",
    an_archive_that_is_not_a_spreadsheet => "not-a-spreadsheet",
    a_second_file_past_the_row_limit => "two-files-second-rows",
    two_files_past_the_cell_limit_together => "two-files-cells-together",
}

#[test]
fn every_case_of_the_corpus_is_run() {
    let mut corpus: Vec<&str> = hostile::corpus().iter().map(|c| c.name).collect();
    let mut run = CASES.to_vec();
    corpus.sort_unstable();
    run.sort_unstable();
    assert_eq!(corpus, run);
}

// ----------------------------------------------------- what is accepted

fn makes(table: &ReadTable) -> Vec<String> {
    match &table.rows {
        TableRows::Firearms(rows) => rows.iter().map(|r| r.make.clone().unwrap()).collect(),
        TableRows::Accessories(rows) => rows.iter().map(|r| r.make.clone().unwrap()).collect(),
        TableRows::Policies(rows) => rows.iter().map(|r| r.name.clone().unwrap()).collect(),
        TableRows::StorageLocations(rows) => rows.iter().map(|r| r.name.clone().unwrap()).collect(),
        TableRows::Skipped(_) => Vec::new(),
    }
}

#[test]
fn a_valid_workbook_and_a_valid_csv_read_as_firearm_tables() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let workbook = valid_export_workbook(&dir.path().join("valid.xlsx"));
    let csv = valid_export_csv(&dir.path().join("valid.csv"));

    for path in [&workbook, &csv] {
        let tables = read(&[import_file(path)]).unwrap();
        assert_eq!(tables.len(), 1, "{}", path.display());
        assert_eq!(tables[0].source(), file_name(path));
        assert_eq!(makes(&tables[0]), ["Springfield"; 3], "{}", path.display());
    }
    assert!(no_helper_runs());
}

/// RUSTSEC-2026-0436: a workbook behind a crafted Compound File Binary
/// header. `calamine` parses the header to look for an encrypted workbook
/// before it opens the archive, and before 0.38 it panicked on a short
/// directory entry and grew without bound on a DIFAT chain that loops, so the
/// helper died and the file was "could not read the file". The archive is
/// found from the file's end, so it passes the reader's own checks, and the
/// workbook reads, quickly and with the helper gone afterwards.
#[test]
fn a_workbook_behind_a_crafted_compound_file_header_reads() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    for path in [hostile::cfb_short_directory(dir.path()), hostile::cfb_difat_loop(dir.path())] {
        support::assert_budget(&file_name(&path), REFUSAL_BUDGET, || {
            let memory = PeakMemory::start();
            let began = Instant::now();
            let tables =
                read(&[import_file(&path)]).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
            let took = began.elapsed();
            let rise = memory.finish();
            assert_eq!(makes(&tables[0]), ["Springfield"; 3], "{}", path.display());
            assert!(rise <= MEMORY_BUDGET, "{}: memory rose {} MB", path.display(), rise >> 20);
            assert!(no_helper_runs(), "{}: the helper is still running", path.display());
            took
        });
    }
}

/// A workbook at Excel's own style limits, 255 characters in a number
/// format's code and a font's name and 65,490 cell formats, still reads
/// within the import helper's memory limit.
#[test]
fn a_workbook_whose_styles_are_at_excels_limits_reads() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    for formats in [10, 65_490] {
        let path = hostile::styles_at_excels_limits(dir.path(), formats);
        let tables =
            read(&[import_file(&path)]).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
        assert_eq!(makes(&tables[0]), ["Springfield"; 3], "{}", path.display());
        assert!(no_helper_runs(), "{}: the helper is still running", path.display());
    }
}

#[test]
fn progress_counts_the_bytes_of_the_files_up_to_their_total() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let first = large_valid_csv(&dir.path().join("a.csv"), 3_000);
    let second = valid_export_workbook(&dir.path().join("b.xlsx"));
    let total =
        std::fs::metadata(&first).unwrap().len() + std::fs::metadata(&second).unwrap().len();

    let mut seen: Vec<(u64, u64)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    read_files(
        Path::new(HELPER),
        &[import_file(&first), import_file(&second)],
        &|| false,
        &|| true,
        &mut |file, done, of| {
            seen.push((done, of));
            if names.last().map(String::as_str) != Some(file) {
                names.push(file.to_owned());
            }
        },
    )
    .unwrap();

    // Each report names the file being read (008 contracts/ui.md §2): a.csv
    // first, then b.xlsx.
    assert_eq!(names, ["a.csv", "b.xlsx"]);

    assert!(seen.iter().all(|(_, of)| *of == total), "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0), "never goes back: {seen:?}");
    assert_eq!(seen.last(), Some(&(total, total)));
}

/// A workbook reports how far its reading has got while it arrives, while the
/// archive is checked and while the sheets are parsed (008 research.md §11), not
/// only at its end.
#[test]
fn a_workbook_reports_progress_between_nothing_and_everything() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = large_valid_workbook(&dir.path().join("large.xlsx"), 4_000);
    let total = std::fs::metadata(&path).unwrap().len();

    let mut seen: Vec<u64> = Vec::new();
    read_files(
        Path::new(HELPER),
        &[import_file(&path)],
        &|| false,
        &|| true,
        &mut |_, done, of| {
            assert_eq!(of, total);
            seen.push(done);
        },
    )
    .unwrap();

    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "never goes back: {seen:?}");
    assert_eq!(seen.last(), Some(&total));
    let between: Vec<u64> = seen.iter().copied().filter(|d| *d > 0 && *d < total).collect();
    assert!(
        between.len() >= 10,
        "values between nothing and everything while it is read: {seen:?}"
    );
    // Not one jump from the arrival to the end: the sheets' parsing is
    // reported in steps of its own, past the half-way mark.
    assert!(
        between.iter().filter(|d| **d > total / 2).count() >= 3,
        "the parsing is reported as it goes: {seen:?}"
    );
}

fn seeded_collection() -> TestDb {
    let db = TestDb::new();
    for (make, model, serial) in
        [("Glock", "19", "A1"), ("Sig Sauer", "P226", "B2"), ("Colt", "Python", "C3")]
    {
        firearm_ops::create_firearm(&db.conn, &support::firearm(make, model, serial), false, None)
            .unwrap();
    }
    let optic: AccessoryInput = serde_json::from_value(
        json!({ "accessoryKindId": 1, "make": "Leupold", "model": "VX-5HD", "status": "active" }),
    )
    .unwrap();
    accessory_ops::create_accessory(&db.conn, &optic, None).unwrap();
    db
}

fn export(db: &TestDb, dir: &Path, format: SpreadsheetFormat) -> (PathBuf, Option<PathBuf>) {
    let records = import_export_ops::export_records(&db.conn, "all", None).unwrap();
    let result = import_export_ops::export_collection(
        &db.conn,
        dir,
        "export",
        format,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();
    (result.spreadsheet_path, result.accessory_spreadsheet_path)
}

#[test]
fn an_export_as_a_workbook_reads_back_as_its_two_tables() {
    let _serial = serial();
    let db = seeded_collection();
    let dir = TempDir::new().unwrap();
    let (workbook, none) = export(&db, dir.path(), SpreadsheetFormat::Xlsx);
    assert!(none.is_none());

    let tables = read(&[import_file(&workbook)]).unwrap();

    assert_eq!(tables.len(), 2);
    let name = file_name(&workbook);
    assert_eq!(tables[0].source(), format!("{name}, sheet \"Firearms\""));
    assert_eq!(tables[1].source(), format!("{name}, sheet \"Accessories\""));
    // The file and the sheet are kept apart (008 contracts/tauri-commands.md).
    assert_eq!(
        (tables[0].file.as_str(), tables[0].sheet.as_deref()),
        (name.as_str(), Some("Firearms"))
    );
    let mut firearms = makes(&tables[0]);
    firearms.sort();
    assert_eq!(firearms, ["Colt", "Glock", "Sig Sauer"]);
    assert_eq!(makes(&tables[1]), ["Leupold"]);
    assert!(matches!(tables[0].rows, TableRows::Firearms(_)));
    assert!(matches!(tables[1].rows, TableRows::Accessories(_)));
}

#[test]
fn an_export_as_two_csv_files_reads_back_as_one_table_each() {
    let _serial = serial();
    let db = seeded_collection();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = export(&db, dir.path(), SpreadsheetFormat::Csv);
    let accessories = accessories.expect("a second file");

    let tables = read(&[import_file(&firearms), import_file(&accessories)]).unwrap();

    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0].source(), file_name(&firearms));
    assert_eq!(tables[1].source(), file_name(&accessories));
    assert_eq!(tables[0].sheet, None);
    assert_eq!(makes(&tables[0]).len(), 3);
    assert_eq!(makes(&tables[1]), ["Leupold"]);
}

#[test]
fn a_cell_protected_against_formulas_in_a_csv_is_unprotected_and_a_header_is_not() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("protected.csv");
    std::fs::write(
        &path,
        "firearm_type,make,model\nrifle,\"'=SUM(A1)\",\"'-x\"\nrifle,\"'plain\",m\n",
    )
    .unwrap();

    let tables = read(&[import_file(&path)]).unwrap();

    assert_eq!(makes(&tables[0]), ["=SUM(A1)", "'plain"]);
}

// -------------------------------------------------------- the limits' edges

/// How many rows a firearm table holds.
fn firearm_rows(table: &ReadTable) -> usize {
    match &table.rows {
        TableRows::Firearms(rows) => rows.len(),
        other => panic!("not a firearm table: {other:?}"),
    }
}

/// 028 US1-2: 25,000 data rows are within the row limit, in either format.
#[test]
fn a_table_of_25000_rows_is_read() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let csv = large_valid_csv(&dir.path().join("rows.csv"), 25_000);
    let workbook = hostile::rows_xlsx(&dir.path().join("rows.xlsx"), 25_000);
    for path in [&csv, &workbook] {
        let tables = read(&[import_file(path)]).unwrap();
        assert_eq!(firearm_rows(&tables[0]), 25_000, "{}", path.display());
    }
}

/// 028 US1-3: 2,000,000 cells are within the cell limit, and one more isn't.
#[test]
fn two_million_cells_are_read_and_one_more_is_refused() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();

    let at = hostile::csv_of_cells(&dir.path().join("at.csv"), 2_000_000);
    assert_eq!(firearm_rows(&read(&[import_file(&at)]).unwrap()[0]), 19_999);

    let over = hostile::csv_of_cells(&dir.path().join("over.csv"), 2_000_001);
    let error = read(&[import_file(&over)]).unwrap_err();
    assert_eq!(limit_of(&error), ("over.csv".to_owned(), None, ImportLimit::Cells));
    assert_eq!(
        error.message,
        "over.csv: more than 2,000,000 cells. HoploDex imports at most 2,000,000 cells per \
         import, empty ones included."
    );
}

/// 028 US1-6, FR-005: a sheet is judged by the cells it holds, not by the
/// size it declares.
#[test]
fn a_sheet_that_declares_more_than_it_holds_is_read() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = hostile::overdeclared_dimension_xlsx(dir.path());
    assert_eq!(firearm_rows(&read(&[import_file(&path)]).unwrap()[0]), 1);
}

/// 028 FR-004: the cells of a sheet import would skip count toward the limit.
#[test]
fn a_skipped_sheets_cells_count_toward_the_cell_limit() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = hostile::skipped_sheet_past_the_cell_limit(dir.path());
    let error = read(&[import_file(&path)]).unwrap_err();
    assert_eq!(
        limit_of(&error),
        ("skipped-sheet-cells.xlsx".to_owned(), Some("Sheet2".to_owned()), ImportLimit::Cells)
    );
}

// ------------------------------------------------- stops, locks, deaths

/// A read of a large valid file that something ends once `trigger` of its bytes
/// have been parsed: the time from then until the reading returns.
fn ended_after(
    percent: u64,
    cancel_after: bool,
    current_until: bool,
) -> (Result<Vec<ReadTable>, CommandError>, Duration) {
    let dir = TempDir::new().unwrap();
    let path = large_valid_csv(&dir.path().join("large.csv"), MAX_ROWS);
    let triggered: Mutex<Option<Instant>> = Mutex::new(None);
    let read_to_the_end = AtomicBool::new(false);
    let canceled = AtomicBool::new(false);
    let current = AtomicBool::new(true);

    let outcome = read_files(
        Path::new(HELPER),
        &[import_file(&path)],
        &|| canceled.load(Ordering::SeqCst),
        &|| current.load(Ordering::SeqCst),
        &mut |_, done, total| {
            read_to_the_end.fetch_or(done >= total, Ordering::SeqCst);
            if done * 100 >= total * percent {
                let mut at = triggered.lock().unwrap();
                if at.is_none() {
                    *at = Some(Instant::now());
                    if cancel_after {
                        canceled.store(true, Ordering::SeqCst);
                    }
                    if !current_until {
                        current.store(false, Ordering::SeqCst);
                    }
                }
            }
        },
    );
    let returned = Instant::now();
    let at = triggered.lock().unwrap().expect("the trigger point was reached while reading");
    assert!(!read_to_the_end.load(Ordering::SeqCst), "the file was read to its end");
    (outcome, returned.duration_since(at))
}

#[test]
fn canceling_stops_the_reading_within_a_second_wherever_it_is() {
    let _serial = serial();
    for percent in [1, 25, 60] {
        support::assert_budget(&format!("stopped at {percent}%"), STOP_BUDGET, || {
            let (outcome, took) = ended_after(percent, true, true);
            let error = outcome.expect_err("stopped");
            assert_eq!(error.code, "OPERATION_STOPPED", "at {percent}%: {error:?}");
            assert_eq!(error.details.as_deref().unwrap()["importedCount"], json!(0));
            println!("stopped at {percent}%: {took:?}");
            assert!(no_helper_runs(), "the helper is gone after a stop at {percent}%");
            took
        });
    }
}

#[test]
fn a_session_that_ends_goes_ahead_at_once_and_the_reading_ends_within_a_second() {
    let _serial = serial();
    for percent in [1, 25, 60] {
        support::assert_budget(&format!("closed at {percent}%"), STOP_BUDGET, || {
            let (outcome, took) = ended_after(percent, false, false);
            let error = outcome.expect_err("closed");
            assert_eq!(error.code, "DATABASE_CLOSED", "at {percent}%: {error:?}");
            println!("closed at {percent}%: {took:?}");
            assert!(no_helper_runs(), "the helper is gone after a close at {percent}%");
            took
        });
    }
}

#[test]
fn a_stop_made_by_the_session_ending_is_never_the_users_stop() {
    let _serial = serial();
    // A sleep stops the operation and begins the close: both are seen, and
    // the answer is the session's.
    support::assert_budget("closed at 10% with a stop", STOP_BUDGET, || {
        let (outcome, took) = ended_after(10, true, false);
        let error = outcome.expect_err("closed");
        assert_eq!(error.code, "DATABASE_CLOSED", "{error:?}");
        took
    });
}

#[test]
fn an_import_already_stopped_starts_no_helper() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = valid_export_csv(&dir.path().join("valid.csv"));

    let stopped =
        read_files(Path::new(HELPER), &[import_file(&path)], &|| true, &|| true, &mut |_, _, _| {})
            .unwrap_err();
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    let closed = read_files(
        Path::new(HELPER),
        &[import_file(&path)],
        &|| true,
        &|| false,
        &mut |_, _, _| {},
    )
    .unwrap_err();
    assert_eq!(closed.code, "DATABASE_CLOSED");
}

#[cfg(unix)]
#[test]
fn a_helper_that_dies_or_says_nonsense_makes_the_file_unreadable() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = valid_export_csv(&dir.path().join("valid.csv"));

    // `true` ends at once; `echo` writes a line, which isn't a frame. (macOS
    // keeps `true` in /usr/bin, not /bin.)
    let true_program = if cfg!(target_os = "macos") { "/usr/bin/true" } else { "/bin/true" };
    for program in [true_program, "/bin/echo"] {
        let error = read_files(
            Path::new(program),
            &[import_file(&path)],
            &|| false,
            &|| true,
            &mut |_, _, _| {},
        )
        .unwrap_err();
        assert_eq!(error.code, "VALIDATION_ERROR", "{program}: {error:?}");
        assert_eq!(error.message, "valid.csv: could not read the file.");
    }
}

/// The job object's memory limit on Windows (008 research.md §8: the job's
/// `JobMemoryLimit` is `RLIMIT_DATA` there): a helper that holds more than its
/// job allows dies, without an answer, and nothing else does. The helper is
/// lied to, as a crafted file would: it is told the workbook is empty, then
/// sent 100 MiB of it, which it keeps. The control is the same traffic into the
/// app's own 512 MiB job, which the helper survives and answers `Unreadable`
/// (the bytes aren't an archive). A real read in another job, in flight while
/// the first helper dies, is the bystander.
#[cfg(windows)]
#[test]
fn a_helper_over_its_jobs_memory_limit_dies_and_only_it_does() {
    use hoplodex_lib::services::helper::job;
    use hoplodex_lib::services::import_reader::frames::{
        Format, FromHelper, ToHelper, read_from_helper, write_chunk, write_to_helper,
    };
    use hoplodex_lib::services::import_reader::limits::HELPER_MEMORY_BYTES;

    const SMALL_JOB: usize = 64 * 1024 * 1024;
    const SENT: usize = 100;

    /// Sends the lying workbook; what the helper answered (`None` when its
    /// output ended with no frame) and its exit code.
    fn lie_to_a_helper(memory_limit: usize) -> (Option<FromHelper>, u32, usize) {
        let (mut child, mut stdin, mut stdout) =
            job::spawn(Path::new(HELPER), IMPORT_HELPER, memory_limit, &[]).unwrap();
        let begin = ToHelper::Begin {
            format: Format::Xlsx,
            file_size: 0,
            file_name: "liar.xlsx".to_owned(),
        };
        let mut accepted = 0;
        if write_to_helper(&mut stdin, &begin).is_ok() {
            let megabyte = vec![0u8; 1024 * 1024];
            while accepted < SENT && write_chunk(&mut stdin, &megabyte).is_ok() {
                accepted += 1;
            }
            let _ = write_to_helper(&mut stdin, &ToHelper::End);
        }
        let mut answer = None;
        while let Ok(Some(frame)) = read_from_helper(&mut stdout) {
            // A progress frame is not an answer: the helper reports how far
            // it has read while it reads, before the limit kills it.
            if !matches!(frame, FromHelper::Progress { .. }) {
                answer = Some(frame);
            }
        }
        let code = child.wait().unwrap();
        (answer, code, accepted)
    }

    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = large_valid_csv(&dir.path().join("bystander.csv"), MAX_ROWS);
    let reading = AtomicBool::new(false);
    thread::scope(|scope| {
        let bystander = scope.spawn(|| {
            read_files(
                Path::new(HELPER),
                &[import_file(&path)],
                &|| false,
                &|| true,
                &mut |_, done, _| {
                    if done > 0 {
                        reading.store(true, Ordering::SeqCst);
                    }
                },
            )
        });
        let deadline = Instant::now() + Duration::from_secs(30);
        while !reading.load(Ordering::SeqCst) && !bystander.is_finished() {
            assert!(Instant::now() < deadline, "the bystander never got going");
            thread::sleep(Duration::from_millis(1));
        }

        let (answer, code, accepted) = lie_to_a_helper(SMALL_JOB);
        println!("64 MiB job: answer {answer:?}, exit code {code:#x}, {accepted} MiB accepted");
        assert!(answer.is_none(), "a helper over its job's limit answered: {answer:?}");
        assert_ne!(code, 0, "a helper over its job's limit ended cleanly");
        assert!(accepted < SENT, "the helper took all {SENT} MiB inside a 64 MiB job");

        let (answer, code, accepted) = lie_to_a_helper(HELPER_MEMORY_BYTES);
        println!("512 MiB job: answer {answer:?}, exit code {code:#x}, {accepted} MiB accepted");
        assert_eq!(answer, Some(FromHelper::Unreadable));
        assert_eq!(code, 0);
        assert_eq!(accepted, SENT);

        let tables = bystander.join().unwrap().expect("a read in another job carries on");
        assert_eq!(tables.len(), 1);
    });
    assert!(no_helper_runs());
}

#[test]
fn a_file_that_is_not_there_is_unreadable_and_names_the_file() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let error = read(&[import_file(&dir.path().join("missing.csv"))]).unwrap_err();
    assert_eq!(error.code, "VALIDATION_ERROR");
    assert_eq!(error.message, "missing.csv: could not read the file.");
}

#[test]
fn the_error_of_a_refusal_has_the_contracts_shape() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = hostile::rows_over_csv(dir.path());

    let error = read(&[import_file(&path)]).unwrap_err();

    let value: Value = serde_json::to_value(&error).unwrap();
    assert_eq!(value["code"], "IMPORT_LIMIT_EXCEEDED");
    assert_eq!(value["details"], json!({ "file": "rows-over.csv", "limit": "rows" }));
    assert_eq!(
        value["message"],
        "rows-over.csv: more than 25,000 rows. HoploDex imports at most 25,000 rows per table."
    );
}

// ------------------------------------------------------------- failed starts

/// Set in the child process to a program that isn't there. The logger is the
/// process's, so the lines are read from a process of their own.
const MISSING_HELPER_ENV: &str = "HOPLODEX_TEST_MISSING_HELPER";

/// Not a test of its own: in the child process, with the app's logger, it
/// fails to start the render helper, then the import helper.
#[test]
fn child_failing_to_start_helpers() {
    let Some(missing) = std::env::var_os(MISSING_HELPER_ENV) else { return };
    let missing = Path::new(&missing);
    hoplodex_lib::logging::init();

    assert!(HelperHandle::spawn(missing, HelperLimits::default()).is_err());

    let dir = TempDir::new().unwrap();
    let sheet = dir.path().join("sheet.csv");
    std::fs::write(&sheet, "a,b\n").unwrap();
    let outcome =
        read_files(missing, &[import_file(&sheet)], &|| false, &|| true, &mut |_, _, _| {});
    assert_eq!(outcome.unwrap_err().code, "INTERNAL_ERROR");
}

/// With no fallback to run a helper unconfined, a start that fails has to say
/// why in the log, whichever caller asked; the commands that catch it show only
/// "couldn't be started". So: one line for each start, naming the helper and
/// the cause, whether the caller logs nothing of its own or used to log twice.
#[test]
fn each_helper_that_fails_to_start_is_logged_once_with_its_cause() {
    let dir = TempDir::new().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_failing_to_start_helpers", "--nocapture", "--test-threads=1"])
        .env(MISSING_HELPER_ENV, dir.path().join("no-such-helper"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "the child failed: {stderr}");

    let failures: Vec<(&str, &str)> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("[ERROR] could not start "))
        .map(|rest| rest.split_once(": ").unwrap_or((rest, "")))
        .collect();
    let helpers: Vec<&str> = failures.iter().map(|(helper, _)| *helper).collect();
    assert_eq!(helpers, ["--render-helper", IMPORT_HELPER], "{stderr}");
    assert!(failures.iter().all(|(_, cause)| !cause.is_empty()), "{stderr}");
}

// ------------------------------------------------------ the rows' numbers

/// Each table's header, and a row that fails to import under it.
const FAILING: [(&str, &str, &str); 4] = [
    ("firearms", "firearm_type", "Nonsense"),
    ("accessories", "kind", "Nonsense"),
    ("policies", "policy_number,insurance_company", ",Acme"),
    ("storagelocations", "storage_location_name,storage_location_notes", ",Hall"),
];

/// The rows the import reports problems in, by table, in the order reported.
fn rows_with_problems(tables: Vec<ReadTable>) -> Vec<(String, usize)> {
    let db = TestDb::new();
    let result = import_export_ops::import_collection(
        &db.conn,
        tables,
        &ImportSessionStore::new(),
        &mut |_, _| {},
    )
    .unwrap();
    let table = |e: &RowError| serde_json::to_value(e.table).unwrap().as_str().unwrap().to_owned();
    result.row_errors.iter().map(|e| (table(e), e.row)).collect()
}

/// Issue #360: a problem names the row the spreadsheet tool shows it in,
/// the header's row counted, in a workbook whose header is not its first row
/// and that has an empty row between its rows.
#[test]
fn a_workbooks_problem_is_reported_at_the_row_its_sheet_shows() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("rows.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for (name, header, failing) in FAILING {
        let sheet = workbook.add_worksheet().set_name(name).unwrap();
        // Rows 1 and 2 are empty; the header is row 3 (index 2).
        for (row, line) in [(2, header), (3, failing), (5, failing)] {
            for (column, cell) in line.split(',').enumerate() {
                if !cell.is_empty() {
                    sheet.write_string(row, column as u16, cell).unwrap();
                }
            }
        }
    }
    workbook.save(&path).unwrap();

    let found = rows_with_problems(read(&[import_file(&path)]).unwrap());

    let mut expected = Vec::new();
    for table in ["storagelocations", "policies", "firearms", "accessories"] {
        // Row 5 is empty, and a row with nothing in it is a problem too.
        expected.extend([4, 5, 6].map(|row| (table.to_owned(), row)));
    }
    assert_eq!(found, expected);
}

/// Issue #360: as in a workbook, in a CSV file whose blank lines a
/// spreadsheet tool shows as rows, and whose cell holds a line break, with
/// either line ending.
#[test]
fn a_csv_files_problem_is_reported_at_the_row_its_sheet_shows() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    for (name, header, failing) in FAILING {
        // The last cell of the second failing row breaks across two lines.
        let (before, last) = failing.rsplit_once(',').map_or(("", failing), |(b, l)| (b, l));
        let comma = if failing.contains(',') { "," } else { "" };
        let broken = format!("{before}{comma}\"{}\n{}\"", &last[..1], &last[1..]);
        for end in ["\n", "\r\n"] {
            let path = dir.path().join(format!("{name}.csv"));
            let lines = ["", header, failing, "", "", &broken, failing];
            std::fs::write(&path, lines.join(end) + end).unwrap();

            let found = rows_with_problems(read(&[import_file(&path)]).unwrap());

            let expected: Vec<_> = [3, 6, 7].map(|row| (name.to_owned(), row)).into();
            assert_eq!(found, expected, "{name}, {end:?}");
        }
    }
}
