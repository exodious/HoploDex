# Quickstart: Import Dates and Sheets

## Automated

Run through the dev container (`DEVELOPMENT.md`):

```bash
scripts/dev-container.sh bash -c 'cd src-tauri && cargo nextest run --lib read_written_date date_cell recognise && cargo nextest run --test integration import_dates_sheets import_reader'
scripts/dev-container.sh npx vitest run src/features/import-export
scripts/dev-container.sh bash -c 'npm run build && npm run test:e2e -- --spec e2e/specs/export-import.e2e.ts'
```

They cover: date cells in every date column of both tables, in several display formats and both date systems, a date and time, a time alone, a duration and 29 February 1900; every written form in every date column, from a CSV file and from a workbook's text cells; an ambiguous date, the same date both ways, a date only one way can read, a two-digit year and values that aren't dates; a workbook with an extra sheet, a sheet with both table columns, an empty sheet and a chart sheet; a workbook with no table, alone and in a two-file import; a CSV with no table's header, a column named twice and two firearm sheets, all stopping as before; the report's new section, its announcement, and the section kept while conflicts are decided.

## Manual (best effort, before a release)

**Setup**: run `scripts/human-testing.sh`. Open "Main collection" with the passphrase `human testing passphrase`. The import samples are in `.human-testing/import-samples/`.

**M1. Date cells and an extra sheet**
1. Press **Import** in the top bar, then **Choose a file…**, and pick `import-samples/import-dates-and-sheets.xlsx`.
2. Press **Import**. Expect: 4 added and 1 failed, the row "Dates Ambiguous", with the message "acquisition_date: 03/04/2024 could be 3 April 2024 or March 4, 2024. Write it as 2024-04-03 or 2024-03-04."
3. Expect: a section "Sheets that weren't imported" naming `import-dates-and-sheets.xlsx, sheet “Notes”` with "Its header has neither a firearm_type nor a kind column.", and no line for the empty sheet.
4. Press **Done**. Open the firearm "Dates Cell". Expect: acquired 2024-03-01, as the workbook showed it.

**M2. Written dates**
1. Press **Import**, **Choose a file…**, and pick `import-samples/import-written-dates.csv`.
2. Press **Import**. Expect: the written-form rows added, and two failed rows: one "could be 3 April 2024 or March 4, 2024", one "has a two-digit year".

**M3. A workbook with no table**
1. Press **Import**, **Choose a file…**, and pick `import-samples/import-no-table.xlsx`.
2. Press **Import**. Expect: the banner "import-no-table.xlsx: no sheet is a HoploDex firearm or accessory table. A table's header needs a firearm_type or a kind column.", and nothing added.

**M4. A workbook from your own spreadsheet program** (if one is installed)
1. In Excel, Numbers or LibreOffice Calc, create a new workbook.
2. On its first sheet, type the header row `make`, `model`, `serial_number`, `caliber`, `firearm_type`, `acquisition_date`.
3. On row 2, type `M4Make`, `M4`, `M4-1`, `9mm`, `Handgun`, then `3/1/2024` in the last cell (the program makes it a date cell).
4. Add a second sheet named "Notes" and type any text in it. Save the workbook as `.xlsx` in `.human-testing/`.
5. In HoploDex, import it. Expect: 1 added, 0 failed, and "Notes" listed under "Sheets that weren't imported".
6. Open "M4Make M4". Expect: acquired 2024-03-01, or 2024-01-03 if the program reads typed dates day first.
