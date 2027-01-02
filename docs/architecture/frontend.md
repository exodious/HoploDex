# Frontend

_Part of the [architecture docs](../architecture.md)._

**Frontend** (`src/`): `features/<area>/` each has a `*Service.ts` (typed
wrappers over `invoke`, one per command), `types.ts` mirroring the Rust models,
and the components and CSS.

`features/app/` holds the shell, navigation, theme, and
`CollectionProvider`/`collectionStore` (shared collection state: policies, value
summary).

`AboutDialog` (010) is About HoploDex, rendered once by `SessionProvider` and
opened by `session.showAbout()` from the chooser's top bar, the database menu
and `app:about-requested`; it closes on any phase change except the window's
start, reads the build's `/notices.json` (the app's own origin, so no command
and no database access), and shows the program block from the
`__HOPLODEX_PROGRAM__` constants the Vite plugin defines. Two parts call
commands: its `TroubleshootingLogSection` (013, `troubleshootingLog.ts`) gets
the log's state and path, never its contents, and its `ProjectLink`s (#256)
call `open_project_page` with a page's name, never an address.

`features/session/sessionScope.ts`'s `SessionScope` is what one open owns: its
`id`, `invoke` (sends the `HoploDex-Session` header; after `end()` it rejects
with `DATABASE_CLOSED` without sending and drops a late response), the thumbnail
cache, the resumed draft until its form opens, and `onEnd` clean-ups.

Every `*Service.ts` function that reaches the open database takes the scope
first, and a component captures the scope it renders under, so work begun in one
session can't land in the next; only the unscoped commands use `tauriClient`'s
`invoke` directly.

`SessionProvider` creates a scope per open, ends it synchronously on
`session:closing`/`session:closed` for that `sessionId`, a lock, the next open
or the chooser, and holds `ToastProvider` (keyed by the open) so toasts end with
the session.

`features/app/browserControls.ts` cancels the page's reload, history, print,
save, find, view-source and developer-tools keys and its own context menu
outside editable text and selections, in production builds only (`main.tsx`);
`features/app/zoomKeys.ts` turns Ctrl/⌘ with +, =, - and 0, and Ctrl (⌘ on
macOS) with the wheel (a step for each 20 CSS px; on Windows only after a real
Ctrl keydown, since Chromium sends a pinch as a Ctrl wheel), into the `zoom`
command's `in`, `out` and `reset`, in every build (033 FR-002, FR-012);
`src/lib/textLimits.ts` and `TextArea`'s `limit` show the free-text maximums
with the backend as the authority; `src/lib/formFocus.ts` moves focus to the
first field a failed save refused (the form's own check or the backend's
`fieldErrors`), for every form.

Every form that edits something saved says which fields differ from what is
saved, and Save waits for one (014): `components/fieldChanges.ts`'s
`changedFields`/`formChanges` compare what a save would store for each field
(each form's `stored`), and that one `isDirty` feeds the form's Save, its
`useDirtyForm` (the quit question and the pending changes kept at a lock) and
the close question. A field component takes `change` (`FieldFrame` renders
`ChangedMark`, the "Changed" tag and its revert, the tag's id first in the
control's `aria-describedby`); `Button`'s `unavailable` is a Save that looks
disabled but stays focusable, its reason as tooltip and description; and
`Dialog`'s close guard (`components/closeGuard.ts`, `useCloseGuard`) asks
"Discard changes?" before Escape, the close button or the form's Cancel drops
unsaved input (`ConfirmDialog`'s `unsavedChanges` for Restore). Mount changes
to an existing record are made only in the firearm and accessory edit forms'
Mounted list (`features/mounts/MountedEditor.tsx`, `mountedChanges.ts`), sent
as `update_*`'s `mountChanges` and saved with the record; the record page's
Mounted section is read-only apart from Mount → New accessory…. A resumed
draft names other records as they were when it was kept, so the forms take
their names and hosts from the collection as it is now
(`features/mounts/currentRecords.ts`) and drop what no longer applies
(`resumeMountedChanges`; 014 FR-020). The storage location dialog registers
its own draft when a page opens it; opened on top of a record or policy form
(`kept`), its text is part of that form's draft (`holdsText`), and it counts
only for the close question, when nothing beneath has changes (`onTop`).

`features/session/SessionProvider` shows the database chooser whenever nothing
is open and renders the collection's providers only while a database is, keyed
by that open, so a close or switch drops all collection state; it also handles
the unsaved-changes question, pending changes after a lock, Ctrl/⌘+L and idle
activity, which the chooser also reports while an upgrade waits for an answer
or a backup folder.

`features/databases/` holds the chooser, create dialog, database menu and its
dialogs (settings, change passphrase, restore, the guide); its `plate/` is the
chooser's animated catalog plate, whose timing lives in `plate/timing.ts` and
is tuned with `npm run tuner` (`tools/plate-tuner/`, see
`docs/development/plate-and-icon.md`).

The program icon is generated from `tools/icons/AppIcon.tsx` with `npm run
icons`.

The frontend reads the firearm types (and which fields each has) and the
registration classes from the backend, with no hard-coded list;
`IdentificationGuide` is the "How do I record this?" guide (it was
`OriginGuide`).

Shared primitives, built on Radix, live in `src/components/` and are exported
from `index.ts` (`Menu.tsx` also has radio items, used by the collection's
grouping menu); `Combobox.tsx` is the shared suggestion list.

A dialog is centered, so one that reads data after it opens grows and moves
(#116, #400). Content that is still reading renders `DialogLoading`, which
holds the shared dialog unseen (its entrance paused, in `components.css`) until
the data is in, or for 400 ms. The photo viewer, already on screen, instead
holds its frame's height from Next or Previous until that original is drawn. A
dialog that reads before it can render its content opens through
`useShownOnceLoaded` instead (its result is the dialog's `open`), as
`ExportDialog`, `PolicyDeleteDialog`, `DeleteLocationDialog` and
`RestoreBackupDialog` do. A dialog whose steps read in place passes `tall`
instead, for one height with long content scrolling inside: the Restore records
window (`hd-dialog__content--tall`), and, with `tall="window"`, the full window
height for Import while its source is another database.

`features/accessories/` holds the Accessories page, `AccessoryForm` and
`AccessoryRecordPage`; `features/mounts/` is shared by both record pages and
both dispose and delete dialogs: `RecordName` (a record's name, as a link or
text), `MountChooser` (the "Mounted on" combobox),
`MountedList`/`MountedSection` (the flat depth-first Mounted list and its Mount
menu), `MountedOnChain` and `DeleteMountedNote`.

`features/bulkEdit/` (035) holds `BulkEditDialog`, the selection bar's Edit…: one
row per field (a checkbox, then the edit form's own control, with Caliber and
Cartridge sharing `caliberDerivation`), a count line from `preview_bulk_edit`
that the Apply button waits on, `words.ts` (the labels, which fields a kind has,
the count line and the bar's result, in one place) and the service. The dialog
registers its input and record ids as a draft (`draft.ts`); after a lock,
`SelectionBar` selects those records again and reopens it (#496).

`features/locations/` (029) holds the Storage locations page (the Locations tab),
the add, edit, delete, "Add firearms and accessories…" and "Move to location…"
dialogs, `LocationSelect` (one location, or none, with "New storage location…") and
the service; the collection store holds the locations beside the policies, so a
form, a filter and the policy form read them without another call. A form shows
a mounted record's host's location, disabled (`useHostLocation`). The policy
form's "Locations" is the shared `components/MultiSelect`, a dropdown of checkable
rows on Radix's dropdown menu that stays open while rows toggle; coverage
reads the unscheduled policy covering a record's location with `blanketAt`.

`features/media/` holds photos and documents: `DocumentList` (a firearm's,
an accessory's or, on `PolicyPage` beside the policy card, a policy's
documents, 019), `DocumentPreview` (the viewer, a dialog over the record), `PreviewSurface` (the page area the
backend lays the PDF's child web view over, reporting its bounds in CSS
pixels with the page's `devicePixelRatio`),
`mediaService.ts` and, for the per-computer "Open documents" setting,
`documentOpening.ts`.

`features/slideshow/` is the photo slideshow (030), opened by the Collection
page's button. `AppShell` shows it in place of the top bar and the page (both
`hidden`, and the shell's own Escape and Ctrl/⌘+N are off), and keeps its
`SlideshowSession` (`session.ts`: the order, the photos shown, paused, caption)
so the back trail returns to it from a record; opening the `slideshow` route
starts a new one, and going back doesn't. `order.ts` is the random order and
its gap rule (030 research.md §1), pure, with the random source passed in.
`useSlides.ts` reads originals through `get_photo_original`, one ahead (asked
for once the current one is in), shows
the current photo's thumbnail while its original takes over 0.1 s, and
revokes the blob URLs it no longer needs; `captionInk.ts` picks the caption's
text color from what lies under it; `useFullScreen.ts` ends, when the
slideshow goes (a lock included), only a full screen it started.

The record header, the photo viewer and the slideshow ask for originals
through `features/media/onePhotoAtATime.ts`: one request a screen at a time,
and none for a photo moved past, since turning a rotated PNG takes a while.

`features/audit/` is the audit mode (036), opened by the Audit button of the
Collection and Accessories pages. `AuditProvider` (`auditContext.ts` has the
context) holds one `AuditRun` for each list in the shell, so a lock or a closed
database lets go of them; `auditRun.ts` is the run as plain data and the pure
functions that change it (the steps, the outcome of each, passing over what was
verified with its host, the one Undo). The `audit` route shows `AuditPage`: the
record's own page under the sticky `AuditBar`, or `AuditSummary` at the end. The
bar reports its height in `--hd-audit-offset`, which the record page's pinned
strip (`RunningHead`) adds to its top. `AuditStepContext` is provided only by
`AuditPage`, so the record pages tell the run what the one-click actions marked
and a record page outside an audit touches no run.

`features/browse/` is shared by the collection and Accessories pages:
`GroupByMenu`, `SortMenu` and `sortLine.ts` (022: the Sort by menu, and the
line a row and a tile show for the value they are sorted by; each page passes
its own `SortOption`s), `FilterMenu` (the Filter menu's disposed, photo,
documents and date choices, `PolicyFilterMenu`, the Insurance page's
documents-only version, and `ResetAllButton`, which clears the search and the
filters; 021, 023, 034), `searchHooks.ts` (the search debounce and the "/" shortcut, which the
Insurance page's search uses too, 024),
`MountLines` and `GroupedTable` (#51), the one list layout: a single table for
every group, so the columns line up, whose heading row and current group's title
row stick under the top bar; a column the narrow window drops is named
(`narrowHidden`, below 56.25em, and `narrowestHidden`, below 50em, where the
list keeps the name and the value, 033 FR-008), not counted. Its rows are memoized, so a page keeps its
`columns` and `onRowClick` stable (`useMemo`/`useCallback`) and its `groups`
and row objects the same between renders; otherwise every row drawn renders
again, and the flow below is built again.

Only the rows near the viewport are drawn (#109, `useRowWindow.ts`), in the list
and in the tiles (`TileGroups.tsx`, rows of tiles, as many tiles to a row as the
grid has columns), so a 10,000-item collection holds a few dozen rows in the
page, not hundreds of thousands of elements, and its memory stays flat while it
is scrolled. There is no limit on what a person can reach: the page is as tall
as the whole list, since a spacer (`hd-spacer`, `hd-tiles__spacer`) as tall as the
rows it stands for takes the place of each stretch of a group not drawn, and a
group's title or heading is always drawn, so the sticky titles work throughout.
The pieces:
- `windowFlow.ts` is the pure geometry, tested without a layout engine
  (`windowFlow.test.ts`): `buildFlow` places every slot (a row, or a row of
  tiles) from the heights it has, `slotAt` and `windowFor` find the slots a band
  of the page meets, rounded out to steps so a short scroll draws nothing new,
  and `segmentsOf` and `rangesIn` say which stretches of a group to draw and
  which to leave to a spacer.
- `useRowWindow.ts` holds the window (the page's scroll and resize, one frame
  at a time, a viewport of overscan either side), measures what the commit
  drew, and caches each slot's height by key, so a slot seen keeps its height
  once unmounted and the rest take the mean of those measured. A height that
  moves what lies above the viewport moves the scroll position by as much, so
  what is being read stays put; when the rows change (a refresh adds, removes or
  moves rows above the view, or the tiles take a different number of columns),
  the slot that was at the top of the view goes back to its place, unless it is
  gone. A different width, or column count, drops the cache. `useFocusPin` keeps the slot that has the keyboard focus drawn, with a
  few neighbors (so Tab and Shift+Tab have somewhere to go), since an
  unmounted element loses the focus. It follows the focused row or tile by its
  key, so the pin moves with it when rows change or the tiles take a different
  number of columns, and holds while the window is in the background.
- The rows say where they are (`aria-rowindex`, with the table's
  `aria-rowcount`; a tile's `aria-posinset` and `aria-setsize`), and each group
  stays a named `<tbody>`. The browser's own find sees only what is drawn, as
  before (the app's search covers the whole collection).
- Scroll restoration (#270, `AppShell`) keeps, beside the scroll position it holds
  in memory for the session, the row (or the first tile of a row of tiles) at the
  top of the view (or, when a group's title is there, the group's first row)
  and its offset from the top of it (`scrollAnchor.ts`, offered
  by `useRowWindow`; nothing is written to disk). The page is only as tall as
  the heights known say, and those are lost when the list unmounts, so a pixel
  position can land rows away from where the list was. Going back, `AppShell`
  asks the list to scroll to the row by its key; the hook waits until the
  heights and chrome it measures have settled, then scrolls to the row's place in
  the flow, and the anchoring above keeps it there as more is measured. The
  list is usually not mounted yet (the page loads it first), so the anchor waits
  in `scrollAnchor.ts` and is applied as soon as a list registers, until the
  person scrolls or the page changes. A row the list no longer has leaves the
  pixel position as it was.
The pages hand over every row, so there is nothing to ask for more of: the
progressive rendering (`renderLimit.ts`, a sentinel and an `IntersectionObserver`)
is gone. `e2e/perf/collection-10k.e2e.ts` (`npm run perf:ui`) measures it at 10,000
items and asserts nothing about time ([testing](../development/testing.md)).

The row selection (023 FR-007, 023 research.md §7) is general, for every bulk
action: `selection.ts`'s `useSelection` holds the page's selected records as
`kind:id` keys and drops those the list stops holding, and it lives in the page,
so leaving the page clears it. `GroupedTable` takes a `selection` (its
`isSelected`, and a `toggle` and `label` kept stable apart from it, so a tick
renders only its own row) and draws a first column of
`Checkbox`es (`hideLabel`: the row names each box); the tiles draw the same box
in a corner. `SelectionBar` sits between the toolbar and the list while anything
is selected and holds the bulk actions, Mark verified today, behind a
`ConfirmDialog` (a bulk edit, constitution III), Move to location… and Edit…, each
with Undo. A later bulk action is a button there. Marking, moving or editing
clears the selection, which unmounts the button that opened the dialog, so the bar
passes `Dialog`, `ConfirmDialog`, `MoveToLocationDialog` and `BulkEditDialog` a
`returnFocusTo` that sends focus to Undo on close
(otherwise it goes back to the opener), and after Undo focus moves to the
bar's status text (#315). `reviewWords.ts` words 023's dates and periods for the
record pages, the lists, the bar and the Insurance page alike, and
`features/review/` holds the record pages' Still current and Mark verified
(`useReviewActions.tsx`, with the Changed tag and revert each leaves while the
page shows, 036), the forms' Value updated rule (`valueDate.ts`) and the four
commands' wrappers.

The Filter menu's two date groups (023 FR-014) are part of `Filters` in
`browse/types.ts`, beside 021's, so `filtersOn`, `narrows`, `NO_FILTERS` and
Reset all count and clear them with the rest; their choices are worded from the
database's periods (`reviewPeriods`, which `list_firearms` returns). While a
date filter is on, or the list is sorted by a date (022's Sort by gains both),
`reviewLinesFor` names the lines the lists and tiles add under each record,
after 022's sort line (`ReviewLines.tsx`, 023 FR-012). A line whose date is
past its period gets a clock and a teal ground, judged by the summary's
`valueOverdue` and `verificationDue` (039 FR-009).

The Collection page opens with `CoverageSummary.tsx` (039), one bar of the
active firearms' and accessories' valued records by coverage state, with a
legend and the lapsing policies' notices; it reads the collection store's
summaries, so a search or a filter doesn't change it. Its bar and legend swatches
are drawn by `components/coverageBar.css`, shared with the Insurance page's
overview so the two cannot drift (039 FR-016).

Design tokens are in `src/styles/tokens.css` (the Niter palette, 039), and
`tokens.test.ts` measures each text and control pair in light and dark. The top
bar redefines the ink tokens for what it holds, so its tabs, tools and focus
ring take the bar's text color. Money values are **whole dollars**
(integers), not cents; see `src/lib/money.ts`.

## File drops

**File drops** arrive as filesystem paths through Tauri's native drag-drop event
(`listenForFileDrops`). They go to the `add_*_from_path` commands, which read
only a path the main web view's `DragDrop` event recorded in Rust for the open
session (`session::grants`, from `drops::register`'s `on_webview_event`; the
main web view is a child of its window, so the window's own `DragDrop` never
fires): at most two minutes after the drop, and once. Any other path the page sends is refused with
a fixed `VALIDATION_ERROR` before the file is looked at, so the page can't
name a file the user didn't drop. A drag that starts in the app itself (out of
the page, or out of the PDF surface) is not a drop of the user's files, and
`drops::refuse_app_drags` keeps it from reaching the recorder with a path:
on Linux by the drag's source widget being in the process, on macOS by its
`draggingSource`, on Windows by Chromium's mark on a page's drag data (only a
data object that answers `S_OK` has it: File Explorer's answers `S_FALSE` for
a format it lacks, #207). The
[drop check](../development/surface-checks.md#drop-check) drags a file from another app and links out
of the page with real input, in a build without the `e2e` feature, and on
Windows (from File Explorer) and macOS drops a photo and a PDF onto the app's
own record page. `read_attachment_file` judges the opened file's size
before reading any of it, its type before the rest (a document's from its name
and first bytes, `document_types::classify_header`; a photo's from its first
bytes alone, `photo::photo_type`), and reads no more than the size it admitted.

A file from the picker is read in the web view, so the panel refuses one over
its limit from `File.size` before reading it, and the backend checks the bytes
it receives again.

**The import's files, the export's folder (and the blank import spreadsheet's,
015), a new database's folder, the backup location and the upgrade's backup
folder** are picked in a chooser the backend opens (`choose_import_files`, `choose_export_folder`,
`choose_database_folder`, `choose_backup_folder`, `choose_upgrade_backup_folder`,
`services::chooser`), never typed: the page gets a token for each answer and
shows its path (`ChosenPathField` in the import, export, blank spreadsheet and
create dialogs),
and the commands take the tokens. One that finishes uses them up; one that
fails leaves them, so the dialog can try again (the upgrade picks again). The
settings dialog sends `current` for the saved location. **Open another database
file…** and **Locate…** use `choose_database_file` and send the picked path
(`open_database`, `locate_database`). Don't add a path field back, or a command
that takes a file or folder the page names. An E2E build answers the chooser
from a queue (`answerChooser` in `e2e/support/ui.ts`) and hands the
`tauri://drag-drop` events the specs send to `drops::record`, the recorder a
real drop goes through.

WebKitGTK gives HTML5 drops no `File`, so leave `dragDropEnabled` at its default
and don't switch to HTML5 file drops.

`features/restore/` (031) is the restore dialog: `RestoreFromBackupDialog` (choose
a backup, then the list of deleted records or one record's comparison),
`Comparison` (the Field, Now, In the backup table, photos, documents, mounts and
the insurance question) and `restoreService.ts`. A record's or policy's page opens
it for that record; the Database menu opens it for what was deleted. It keeps its
choices in component state only, so closing it, a lock or a switch loses them. The
window is 520px tall in every view (less in a shorter window), so it doesn't move or
resize as they change; a longer one scrolls inside (#400).

`features/import-export/` also holds 032's import from another database, in the same
Import dialog: `ImportDialog` opens with "Import from" (Spreadsheet files or Another
HoploDex database), `ImportDatabaseList` lists this computer's databases and opens
one, `ImportSelection` is the search checklist (at most 200 rows drawn, "Records
already here" Show or Hide, Select all shown, the answer for a ticked record already
here), `ImportPolicies` asks the insurance questions, and `importDatabaseService.ts`
wraps the five commands. Its ticks live in component state, so closing the dialog, a
lock or a switch loses them.

`ExportDialog` (037) opens with "Export to" (Spreadsheet files or A new HoploDex
database), in the same pattern. For a new database it drops the format and the
"not encrypted" warning, keeps "What to include", and asks for a name and a folder
(`choose_export_database_folder`); the passphrase is chosen in the native dialog the
export opens, never in the page. It shows progress from `export_database:progress`, then
what was copied, where the file is and any item that arrived unmounted. Its state lives in
the dialog, so closing it starts over.

## Linked copies (042)

`src/features/linked-copies/` holds the screens of linked copies. `LinkedCopies.tsx`
is mounted by `AppShell` under the header: it reads `get_link_state`, refreshes on the
`link:status` event and the collection on `collection:changed`, closes the comparison
on `compare:ended` (a screen lock or a sleep dropped it), and shows the
`StatusStrip` (the most urgent state first) with the dialogs it opens: *Settle conflicts*
(`SettleConflictsDialog`, no default choice), *What changed* (`ChangesSummaryDialog`),
the reports (`NoticesDialog`), *Linked copies* (`LinkedCopiesDialog`, with
`MakeLinkedCopyForm`) and the five-step *Compare with another copy*
(`CompareOtherCopyDialog`). *Settle* and *Compare* list the rows again when they changed
since they were shown, keeping the choice of each unchanged row (`choosing.ts`). *What
changed* and *Settle*'s list of other changes share `SummaryGroups`. The chooser's `MoveHereDialog` takes a linked copy of
another computer. A record form, and each dialog that saves records (the disposal, coverage,
storage-location, delete-location, delete-policy, move-to-location, add-to-location, bulk-edit, import,
restore-from-backup and restore-a-disposed-record dialogs, and the confirmations that write records:
mark verified, record delete, photo delete and document delete), reports that it is open through
`useRecordFormOpen`, so incoming changes wait for it. Passphrases are never typed in these pages: the backend asks in its native dialog.
