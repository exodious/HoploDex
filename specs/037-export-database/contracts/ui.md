# UI: Export Records to a New HoploDex Database

The Export dialog (`ExportDialog`), as for Import (032 contracts/ui.md):

1. **Export to**: a `SegmentedControl`, "Spreadsheet files" (default) or "A new HoploDex database". Switching clears the chosen folder.
2. **For a new database**: no Format; "What to include" as it is (Entire collection / Current results with counts); **Name** (`TextField`, required, half width, "This is also the file name."); **Folder** (`ChosenPathField`, "Choose a folder…", hint "Saved as <path>"); a note, "The new database is encrypted with its own passphrase, which you choose next. Nobody can reset it. The records stay here too: this copies them and changes nothing in this database."; the primary button "Export". The description under the title says it copies the collection, with photos and documents, into a new database.
3. **Enter** in the name field submits (the One Enter rule, #44); the passphrase is never typed in the page.
4. **Progress**: a `ProgressBar` on `export_database:progress`.
5. **Done**: "Exported 3 firearms, 2 accessories … and 1 document to “Name”.", the file's path, a note that it opens only with the passphrase chosen, which HoploDex doesn't keep, and that it is in the list of databases; when items arrived unmounted, how many and one line each. "Done" closes.
6. **Errors**: an empty name or folder on its field before anything is asked; `DATABASE_EXISTS` and the folder's refusals on their fields; cancel in the passphrase dialog changes nothing and says nothing; anything else in the dialog's error banner.
