# Research: Import Limits at the Supported Scale

## §1 The largest export at the supported scale

`import_largest_test`'s collection (10,000 firearms, 10,000 accessories and 100 policies, every text field at its maximum, ASCII, nothing attached), exported by the app and counted in the files, Linux dev container, 2026-11-30:

| File | Bytes | Rows with header | Columns | Cells | Text bytes |
|---|---|---|---|---|---|
| Firearm CSV | 110,700,710 | 10,001 | 43 | 430,043 | 109,410,581 |
| Accessory CSV | 53,510,353 | 10,001 | 22 | 220,022 | 52,850,287 |
| Policy CSV | 529,400 | 101 | 12 | 1,212 | 525,764 |
| All three | | | | 651,277 | 162,786,632 |

The workbook is 77,358,023 bytes in 12 parts, 170,673,771 unpacked, with 182,197 shared strings (the test's values repeat; if every cell differed there would be at most one a cell). The workbook leaves most empty cells unwritten, and the reader counts a row up to its last cell, so it counts no more than the CSV files do.

008 research.md §9 estimated about 170 MB as two CSV files, 210 MB unpacked, 42 columns and 630,000 cells.

**Not in the measurement**: the export-only `photo_filenames` and `document_filenames` cells, which the reader counts although import ignores them. A record may hold 50 of each, so they add to the text and file size, not to the cells.

**Columns to come**: the pull requests open on 2026-11-30 for #55, #261 and #243/#244 add 3 columns to each of the three tables (46, 25 and 15), which would make the largest export about 711,600 cells.

## §2 What the slowest refusal costs

`cells-16-sheets` is refused only once the cell count passes the limit. Its time is in proportion to the cells read first. The same shape of file (16 sheets, passing in the 13th) under prototype limits, `e2e` profile, Linux dev container, three runs each:

| Cell limit | Time |
|---|---|
| 5,000,000 | 3.09, 3.10, 3.12 s |
| 2,000,000 | 1.37, 1.31, 1.28 s |
| 1,500,000 | 0.97, 0.95, 0.96 s |
| 1,000,000 | 0.68, 0.66, 0.66 s |

**CI before this change** (E2E jobs since #305, each job's own log):

| Runner | Range | Jobs over 5 s in all three tries |
|---|---|---|
| Windows | 3.19 to 5.86 s | 5 of 13 |
| Linux | 2.67 to 5.26 s | 1 of 11 |
| macOS | 3.56 to 4.96 s | 0 of 7 |

The next slowest case on any runner was `total-text`, 1.01 s.

## §3 The row and cell limits

- **Decision** (owner, 2026-11-30): 2,000,000 cells and 25,000 data rows a table.
- **Rationale**: 3.1 times the largest export's cells, and the slowest refusal falls to about 40% of its time, which puts the slowest CI time seen at about 2.5 s. 25,000 rows is 2.5 times the supported scale, and 25,000 firearms and 25,000 accessories with every column filled are 1.63 million cells (1.78 million with §1's columns to come), so the two limits agree. At 100,000 rows the row limit could no longer be reached by a full export table.
- **Alternatives**: 1,500,000 cells (2.3x, about 1.8 s) and 1,000,000 (1.5x, about 1.2 s) leave less room for a collection and for new columns; 20,000 rows is 2x; keeping 5,000,000 leaves the budget failing.
- **Accepted**: HoploDex doesn't cap a collection, so one past a limit exports a file that doesn't import in one go. Export is unchanged (owner).
- **With very long text** the total-text limit comes first: at every field's maximum, it holds about 1.65 times the 10,000 collection. The row and cell limits' room for 25,000 of each is for ordinary text.

## §4 Refusing sooner

- **Decision** (owner, 2026-11-30): the lower limits only. The reader already refuses at the first cell past a limit, as it streams.
- **Rejected: a sheet's declared `<dimension>`.** It can reach over blank cells that only have formatting, so a small sheet with a formatted column can declare about a million rows, and refusing it would refuse a good file. The element is optional and can say anything, so every streaming check would stay, and 008 FR-007 doesn't trust declared sizes.
- **Rejected: a counting pass before parsing.** Every good import would pay for it, and a plain count of cell elements doesn't match the reader's count, which pads rows and ignores blank styled cells.

## §5 Sheets and the other limits

- **Decision** (owner, 2026-11-30): the sheet limit stays 16, counting every sheet. It is checked from the workbook part before any cell is read.
- **Rejected: counting recognized sheets only.** At most one table of each kind is allowed (018 FR-014), so such a limit would be no limit on sheets; a skipped sheet is only known once its header is read.
- **Rejected: not reading a skipped sheet past its header.** It would move table recognition into the helper, and refuses less rather than sooner.
- Every other limit stays, with the margins in spec.md FR-002. The total-text margin, 1.65x, is the smallest, which is why neither it nor the file size is lowered.

## §6 The test set

- `cells-16-sheets` keeps its shape: 16 sheets, the limit passed in the 13th, every other limit kept. Each sheet is a header and 19,999 rows of 8 short cells (160,035 cells), 2.56 million in all.
- The row cases take 25,001 data rows, and are named for what they pass (`rows-over-csv`, `rows-over-xlsx`), not for a number.
- `two-files-cells-together` takes two files of 5,000 rows of 250 cells: each under the limit, 2.5 million together.
- `cells-sparse` (rows padded to 256 cells) and `commas` still pass the cell limit first and are unchanged.
- The tests that stop or close a reading partway need a file that takes a while: the large valid CSV keeps about 70 MB with 25,000 rows by widening its cells to 64 characters. The E2E journey's large file keeps about 180 MB the same way.
- FR-003 gets a test of its own that multiplies out the export's column lists, so a feature that adds columns past the room fails.

## §7 Performance, security and data

- Import reading does no more work than before for any file it accepts. A file it refuses is read less far.
- The parent's memory bound shrinks: 5,000,000 cells cost about 160 MB beside the text (008 research.md §9); 2,000,000 cost about 64 MB.
- No new input, command, dependency, schema step or log line. The limits are the same checks in the same two places (the helper and the parent), so `docs/attack-surface.md` is unchanged: its `import-export` entry names `limits.rs`'s maximums, not their values.

## §8 Measured after the change

Linux dev container, 2026-11-30.

- **Hostile corpus**, `e2e` profile, three runs, 49 tests pass in each. The slowest refusal is `cells-16-sheets`: 1.27, 1.28 and 1.30 s (3.09 to 3.12 s before, §2). Next are `total-text`, 0.35 s, and `two-files-cells-together`, 0.18 s. The largest memory rise is `total-text`'s, 256 MB against 512 MB (SC-003). Stopping and closing partway through the 25,000-row file return within 106 ms.
- **Debug build** (`cargo test`): `cells-16-sheets` takes 5.2 to 5.4 s, so it stays among the cases allowed longer there.
- **Largest export** (`import_largest_test`, release): every row imports. As a workbook, reading took 1.3 s and importing 179.6 s, with the parent's memory rising 35 MB; as three CSV files, 0.82 s, 178.9 s and under 1 MB.
- **macOS VM**, the same corpus three times: `cells-16-sheets` 1.23, 1.23 and 1.32 s; all 49 pass. The largest export imports every row (workbook: read 1.4 s, import 210 s; CSV: 0.63 s, 207 s).
- **Windows VM**, the same corpus three times: `cells-16-sheets` 2.26 (the first, just after the build), 1.67 and 1.66 s; all 49 pass. The largest export imports every row (workbook: read 1.7 s, import 199 s; CSV: 0.95 s, 198 s).

The CI runners' times are named in the pull request (SC-001).
