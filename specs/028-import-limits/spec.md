# Feature Specification: Import Limits at the Supported Scale

**Feature Branch**: `fm/hoplodex-sixteen-sheet-refusal-budget`

**Created**: 2026-11-30

**Status**: Final

**Input**: GitHub issue #310, "Import: re-examine 008's import limits and refuse over-limit files sooner": set the import's limits against the supported scale, each with a stated margin, so that the slowest refusal has clear headroom under 008 SC-002's 5 s.

## Source Request

From issue #310 (opened 2026-11-30), verbatim:

> ## Problem
>
> Spec 008 set the import's limits with a wide margin over the largest file HoploDex's own export writes (008 research.md §9):
>
> | Limit | Allowed | Largest own export (10,000 firearms + 10,000 accessories) |
> |---|---|---|
> | Sheets | 16 | 2 (3 with policies, spec 016) |
> | Rows in a table | 100,000 | 10,000 |
> | Columns in a row | 256 | 42 |
> | Cells in all | 5,000,000 | about 630,000 |
> | File size | 256 MiB | about 170 MB as CSV |
> | Text in all | 256 MiB | about 166 MB |
>
> The cell, row and sheet limits are 8 to 10 times the largest export, while the performance budgets are measured at 10,000 records.
>
> The slowest refusal in the hostile-file corpus, a workbook of 16 sheets past the cell limit, is refused only after about five million cells have been read. Its time against 008 SC-003's 5 s refusal budget was 2.0 to 3.0 s on the maintainer's machines in a release build, but 4.3 to 5.6 s on CI runners since the refusal budgets are checked there (#305). A modest user machine could take longer than 5 s.
>
> ## Wanted
>
> - Re-examine the import limits against the supported scale and set each one with a stated margin.
> - Refuse an over-limit workbook as early as possible, for example from the sizes its sheets declare, instead of after reading most of it.
> - Keep in mind:
>   - 10,000 records is the scale the budgets are measured at, not a cap: a collection's own export must still import.
>   - Import skips sheets it doesn't recognize (#283), so a sheet limit might count only recognized sheets.
>
> ## Done when
>
> - The spec records each limit with its reason and margin, and the slowest refusal in the corpus has clear headroom under 5 s on the CI runners.

Recorded decisions: the owner, 2026-11-30, after hearing that the 16-sheet refusal runs near its 5 s budget on CI: "Faster refusal is probably a good idea but the test was built around the maximum limits. However other tests max out around 10000 firearms so I'm now questioning these limits for this test and the 008 spec on it". Asked whether to open an issue to re-examine the limits, with faster refusal included, and queue it: "Yes, and try a rerun on CI if that hasn't been done already so as to not continue to block while waiting". Then: "As this app is primarily intended for personal collections, 10,000 is probably a much saner upper limit not realistically expected to be reached".

## Clarifications

### Session 2026-11-30

The questions were put to the owner with measurements ([research.md §1, §2](research.md)), and the owner answered "All recommended on import limits".

- Q: What is the most cells one import reads? → A: 2,000,000, down from 5,000,000 (FR-001).
- Q: What is the most data rows a table holds? → A: 25,000, down from 100,000 (FR-001).
- Q: Does the sheet limit count only the sheets import recognizes? → A: No. It stays at 16 and counts every sheet, and a skipped sheet's cells still count toward the cell limit (FR-004).
- Q: How is an over-limit file refused sooner? → A: By the lower limits only, with no new mechanism: a workbook's declared sizes aren't used to refuse it (FR-005).
- Q: Does anything change for a collection past the limits? → A: No: export is unchanged and gives no new warning (FR-007).
- Q: What happens to the other limits? → A: All stay, each recorded with its margin and reason (FR-002).
- Q: Is a smaller change delivered first to unblock CI? → A: No: one pull request holds this spec and the change.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An over-limit file is refused with time to spare (Priority: P1)

A collector picks the wrong file to import: a large workbook that has nothing to do with their collection, or one that has grown far past anything a collection holds. HoploDex reads it until it passes a limit, then says which one and imports nothing. With limits set for a personal collection, that answer comes well within 5 seconds even on a modest computer, because far less of the file is read first.

**Why this priority**: It is the problem the issue reports: the slowest refusal passes its 5 s budget on some CI runners.

**Independent Test**: Import a workbook of 16 sheets that passes the cell limit in its thirteenth. It is refused for its cells, naming the file and the sheet, well within 5 seconds.

**Acceptance Scenarios**:

1. **Given** a table of 25,001 data rows, as a CSV file or a workbook sheet, **When** it is imported, **Then** the whole import is refused, naming the file (and the sheet), with "more than 25,000 rows. HoploDex imports at most 25,000 rows per table.", and nothing is imported.
2. **Given** a table of exactly 25,000 data rows within every other limit, **When** it is imported, **Then** no limit refuses it.
3. **Given** a file, or two or three files together, holding more than 2,000,000 cells within every other limit, **When** they are imported, **Then** the whole import is refused with "more than 2,000,000 cells. HoploDex imports at most 2,000,000 cells per import, empty ones included.", naming the file (and sheet) where the count passed, and nothing is imported.
4. **Given** a workbook of 16 sheets that passes the cell limit in its thirteenth, **When** it is imported, **Then** it is refused within 5 seconds, with the headroom of SC-001 on the CI runners.
5. **Given** a workbook of 17 sheets, **When** it is imported, **Then** it is refused for its sheets, as before, whether or not import would recognize them.
6. **Given** a workbook whose sheets declare a larger size than they hold, **When** it is imported, **Then** it is judged by the cells it holds, not by what it declares.

---

### User Story 2 - A collection's own export still imports (Priority: P1)

A collector moves their collection by exporting it and importing it into a new database. However full their records are, a collection of the size HoploDex is built and measured for, 10,000 firearms and 10,000 accessories, imports without meeting a limit, and a collection well past that size still does when its records hold ordinary amounts of text.

**Why this priority**: Lowering limits must never cost a user their own data's round trip.

**Independent Test**: Export 10,000 firearms, 10,000 accessories and their policies with every text field at its longest, as a workbook and as CSV files, and import each: every row imports.

**Acceptance Scenarios**:

1. **Given** the largest export at the supported scale (10,000 firearms, 10,000 accessories and 100 policies, every text field at its longest), as one workbook or as three CSV files, **When** it is imported, **Then** no limit refuses it and every row imports.
2. **Given** the export's columns as they are now, **When** a firearm table and an accessory table of 25,000 rows each and a policy table of 100 rows are counted with every column filled, **Then** their cells fit within the cell limit.

### Edge Cases

- **A collection past the limits** (more than 25,000 firearms, or 25,000 accessories): it exports as before, and importing that export is refused by name and limit. As CSV, the user can split a table's file and import the parts one after another. Export says nothing about it (FR-007).
- **A collection well past 10,000 records with very long text**: the limit on text in all (unchanged) is reached before the row or cell limits. At every field's longest, ASCII, that is about 1.65 times the 10,000 collection.
- **A user's own workbook with large sheets that import skips** (a log of purchases or range visits beside the collection): the skipped sheets are still read, and their cells count toward the 2,000,000. Deleting or moving them lets the rest import.
- **A table that passes both the row limit and the cell limit**: whichever the reading reaches first is named.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Import MUST refuse a table of more than **25,000** data rows, and an import that reads more than **2,000,000** cells in all (empty ones included, a row counting up to its last cell, across every file of the import). These replace 008's 100,000 rows and 5,000,000 cells. A refusal, its message and what it leaves unchanged are as 008 FR-006 defines them; only the numbers differ.
- **FR-002**: The import's limits MUST be those below. The margin is over the largest export at the supported scale: 10,000 firearms, 10,000 accessories and 100 policies, every text field at its longest, in ASCII, with no photos or documents attached ([research.md §1](research.md)).

  | Limit | Value | Largest export | Margin | Reason |
  |---|---|---|---|---|
  | Rows in a table | 25,000 | 10,000 | 2.5x | Well past the realistic size of a personal collection |
  | Cells in all, per import | 2,000,000 | 651,277 | 3.1x | Holds 25,000 firearms and 25,000 accessories with every column filled (1.63 million), with room for new columns; bounds the time to refuse a file (SC-001) |
  | Sheets in a workbook | 16 | 3 | 5.3x | Checked before any cell is read, so it costs no time; leaves room for a user's own sheets |
  | Columns in a row | 256 | 43 | 6x | The cell limit bounds the cost; a lower value would only refuse more of users' own spreadsheets |
  | File size, per file | 256 MiB | 105.6 MiB (the firearm CSV); 73.8 MiB (the workbook) | 2.4x; 3.5x | Attached photos' and documents' file names add to the export |
  | Text in all, per import | 256 MiB | 155 MiB | 1.65x | The smallest margin, so not lowered: attached file names add text |
  | Workbook once unpacked | 1 GiB | 163 MiB | 6.3x | Stops a file that unpacks without bound; doesn't follow the collection's size |
  | Parts in a workbook | 1,000 | 12 | 83x | As above |
  | Text in a cell | 32,767 characters | 4,000 (a note) | 8x | Excel's own cell limit, and room for a list of attached file names |
  | Shared strings | 2,000,000 | at most one a cell, so 651,277 | 3.1x | Equal to the cell limit |
  | Mounted records listed in an import's conflicts | 100,000 | at most 20,000 | 5x | Unchanged from 008; met only when rows are replaced |

- **FR-003**: The cell limit MUST hold, with every column filled, a firearm table and an accessory table of 25,000 rows each and a policy table of 100 rows, for the export's columns as they are. A later feature that adds columns until they no longer fit MUST revisit the limit, and a test MUST fail then.
- **FR-004**: The sheet limit MUST count every sheet of a workbook, recognized or not, and the cells of a sheet import skips MUST count toward the cell limit (018 FR-009 is otherwise unchanged).
- **FR-005**: Whether a file passes the row or cell limit MUST be judged by the cells it holds, as it is read. A size a sheet declares MUST NOT refuse a file (008 FR-007): a sheet may declare far more than it holds, for example a range reaching over blank cells that only have formatting.
- **FR-006**: The largest export at the supported scale MUST import without meeting any limit, as a workbook and as CSV files (008 SC-003, unchanged).
- **FR-007**: Export, the blank import spreadsheet, the refusal messages' wording, the import dialog and everything about how rows within the limits are imported MUST be unchanged.

### Key Entities

- **Import limits**: the fixed bounds on a file read for import (008 FR-006). Not a user setting. This spec sets their values.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every file of the hostile and over-limit test set is refused within 5 seconds (008 SC-002), and on the CI runners the slowest takes **at most 3.5 seconds**, 70% of that budget. Today the slowest takes up to 5.9 seconds there.
- **SC-002**: The largest export at the supported scale imports with every row, as a workbook and as CSV files.
- **SC-003**: Reading any one file of the test set raises the application's main process memory by no more than 512 MB (008 SC-002, unchanged).

## Assumptions

- 10,000 records is the scale the performance budgets are measured at (constitution IV) and the realistic upper size of a personal collection (the owner, 2026-11-30). It is not a cap on a collection.
- The CI runners stand in for a modest user computer. A much slower computer can still take longer than 5 seconds; the limits give about twice the headroom they gave before.
- The columns that open pull requests would add (3 to each table as of 2026-11-30) fit FR-003: 25,000 rows of each table would then hold about 1.78 million cells.

## Amendments to earlier specs

- **008**: the row and cell limits' values (research.md §9, data-model.md "Import limits", contracts/spreadsheet-format.md, the examples in contracts/tauri-commands.md and contracts/ui.md, and the test set T049 describes). Each gets a one-line note.
