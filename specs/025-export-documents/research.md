# Research: Export Attached Documents

## 1. What export does today

`commands::import_export::ops::export_collection_stoppable` reserves `{base}.{ext}`, the CSV siblings and `{base}_photos/` as new, then `export_rows` writes each record's photos one at a time (`write_photos`, `photo_file_name`, `write_new_file`) and the tables last. A stop or failure removes all of it. Documents are read nowhere; `an_export_writes_nothing_of_a_policys_document` (019 US4-2) asserts it for policies and is replaced.

## 2. Layout and naming

- **Decision** (owner, 2026-11-29): a `{base}_documents/` folder made like the photos folder; names `{n}_`, `a{n}_`, `p{n}_` then `safe_basename(stored, "document")`; a `document_filenames` column.
- **Rationale**: one set of rules and code for both kinds of attachment, short paths, no record detail in a file name.
- **Alternatives**: a folder per record, or the record's name in each file name; both need record text made safe and unique as a path.
- `;` becomes `_` in every written name: a stored name may hold one, and the cell is `;`-separated. `safe_basename` itself is unchanged, since stored names keep it.
- A workbook cell holds 32,767 characters: 50 names of at most 120 characters plus prefixes and separators fit.

## 3. The from-elsewhere mark

- **Decision** (owner, 2026-11-29): each exported document gets `documents::mark_untrusted`, the mark the copy opened in another app gets (007 research.md §18); a failure to mark is ignored.
- **Rationale**: a legacy DOC or XLS can hold macros, and the mark keeps the other program's defences. A drive that can't hold it (FAT on Windows, some shares and portals) must still take the export, unlike the copy HoploDex itself opens.
- The file is created new by HoploDex just before it is marked, and macOS marks with `XATTR_NOFOLLOW`.

## 4. Size, memory, stopping and progress

- `get_document` reads one document at a time (at most 30 MiB when attached). A row longer than a connection reads fails as `ATTACHMENT_TOO_LARGE`; the export rewords it with the record's name, as for a photo.
- A record may hold 1 GiB of documents, so a stop (lock, sleep, 003 FR-037) is checked before each document, not only before each record.
- Progress counts rows. Policy rows now step it one by one, since they can carry documents.
- No free-space check: a full disk fails with the folder named and removes what was written (issue #74).
