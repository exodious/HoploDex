# Contract: Tauri IPC Commands

HoploDex has no network-facing API; the frontend/backend boundary is
Tauri's IPC command layer (`invoke("command_name", args)` from React,
`#[tauri::command] async fn command_name(...)` in Rust). This document is
the contract between `src` and `src-tauri` — the frontend MUST only reach
the database, filesystem, or keyring through these commands.

_Amended by [spec 003](../../003-database-protection-management/contracts/tauri-commands.md): every collection command below fails with `DATABASE_CLOSED` while no database is open, and 003 adds the commands that create, open, close, lock and back up databases._

All commands are `async` and run on Tauri's async runtime, never on the
UI thread (constitution Principle IV). Long-running commands (`import_*`,
`export_*`) additionally emit progress events over a Tauri event channel
named `"{command}:progress"` with a `{ processed: number, total: number }`
payload, so the frontend can render a shared progress-bar component.

Every monetary number in a command's input or output (`estimatedValue`,
`acquisitionPrice`, `dispositionPrice`, `price`, `scheduledCoverageAmount`,
`scheduledAmount`, `blanketCoverageLimit`, `limit`, `total`, `collectionTotal`)
is a non-negative integer number of whole U.S. dollars (FR-037). The backend
rejects a negative value with `VALIDATION_ERROR` and a `fieldErrors` entry, and
a fractional number never decodes into the integer argument at all (Tauri
refuses the call before the command runs); it never rounds. Thousands separators are a display
concern of the frontend only and never cross this boundary.

_Amended 2026-10-09 (#67): every amount is also capped at $99,999,999 (`MAX_AMOUNT_DOLLARS` in `src-tauri/src/models/rules.rs`, `MAX_DOLLARS` in `src/lib/money.ts`; the two must agree). A larger one is refused with a field error ("Estimated value can't be more than $99,999,999."); on import it is a row error naming the column. Totals (`total`, `collectionTotal`, the subtotals) are summed overflow-safe and saturate at 2^53 - 1 rather than fail, since a row from before the cap may be larger._

All error returns use a common shape:

```ts
type CommandError = {
  code: string;        // e.g. "VALIDATION_ERROR", "NOT_FOUND", "POLICY_HAS_FIREARMS"
  message: string;      // human-readable, safe to show the user
  fieldErrors?: Record<string, string>; // for per-field validation failures
};
```

_Amended by [spec 003](../../003-database-protection-management/contracts/tauri-commands.md): the shape gains an optional `details` object for the codes that carry data, such as `DATABASE_OPEN_ELSEWHERE`'s `machineName` and `since`._

## Firearm records (User Story 1)

### `create_firearm`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#firearms-amended): `FirearmInput` gains `mountedOn`, and the returned `Firearm` carries it._

_Amended by [spec 023](../../023-value-and-audit-dates/contracts/tauri-commands.md): `FirearmInput` and `Firearm` gain `valueUpdatedOn` and `verifiedOn`, and the list summaries the two days and whether each is out of date; `confirm_value`, `mark_verified`, `restore_verified` and `update_review_settings` are new._

- **Input**: `FirearmInput` — all `Firearm` fields from data-model.md
  except `id`, `created_at`, `updated_at`, `thumbnail_photo_id`. This includes
  the FR-039 physical details, which cross the boundary as the stored scaled
  integers `barrelLengthHundredths`, `overallLengthHundredths` (inches × 100),
  `weightTenthsOz` (ounces × 10), `capacity`, `finish` and `condition`
  (`"new_in_box" | "like_new" | "excellent" | "good" | "fair" | "poor"`), all
  nullable; the frontend converts to and from decimals for display.
  `FirearmSummary` (list results) does not carry them.
- **Output**: `Firearm` (full record as persisted).
- **Errors**: `VALIDATION_ERROR` (e.g. missing serial number without
  attestation, or a serial number together with the attestation —
  FR-029; disposition fields inconsistent with status;
  duplicate nickname among active firearms — FR-031; duplicate
  make/model/serial among active firearms — FR-032; the message names
  the conflicting record; acquisition or disposition date in the future, or
  disposition before acquisition — FR-003/FR-004; a physical detail out of
  range — a length or weight `<= 0`, a capacity `< 1`, or an unknown
  `condition` — FR-039, with a `fieldErrors` entry naming the field).

_Amended by [spec 002](../../002-firearm-identification/contracts/tauri-commands.md):
`FirearmInput` gains the seven identification fields; a
`confirmedWarnings?: boolean` argument and the `ORIGINAL_MARKS_MATCH` error
code are added; the make/model/serial clash is accepted, not blocked, when
both records have a year of manufacture and the years differ._

_Amended by [spec 004](../../004-cartridges-action-types/contracts/tauri-commands.md): `FirearmInput` gains `cartridge` and
`actionTypeId`, checked against the entry rules and the type's allowed
actions._

### `update_firearm`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#firearms-amended): `FirearmInput` gains `mountedOn`; a host the mount rules do not allow is a `VALIDATION_ERROR` on `mountedOn`._

- **Input**: `id: number`, `FirearmInput` (partial or full; validation
  rules from data-model.md apply to the resulting record).
- **Output**: `Firearm` (as `create_firearm`).
- **Errors**: `VALIDATION_ERROR` (same uniqueness rules, excluding the
  record itself), `NOT_FOUND`.

_Amended by [spec 002](../../002-firearm-identification/contracts/tauri-commands.md):
as `create_firearm`._

_Amended by [spec 004](../../004-cartridges-action-types/contracts/tauri-commands.md): as `create_firearm`._

### `dispose_firearm`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#firearms-amended): the input gains `withMounted`, the records mounted on the firearm that are disposed with it; the firearm is unmounted, and `dispositionPrice` is no longer required by `validate_firearm_input`._

- **Input**: `id: number`, `{ dispositionType, recipient, date, price }`.
- **Output**: `Firearm` (status now `disposed`).
- **Errors**: `VALIDATION_ERROR` (including a future `date`, or a `date`
  earlier than the firearm's acquisition date — FR-004), `NOT_FOUND`.

### `reverse_disposition`

- **Input**: `id: number`, `{ history: "keep" | "discard", nickname?: string | null }`.
  `history` is required: the frontend asks the user (via the shared
  `ConfirmDialog` pattern, constitution III) and never defaults it
  silently. The optional `nickname` lets the user resolve a FR-031 nickname
  clash in the same step by renaming.
- **Output**: `Firearm` (status now `active`, disposition fields null).
- **Errors**: `VALIDATION_ERROR` (record is not disposed; `history`
  missing; nickname or make/model/serial clash with a currently active
  firearm per FR-031/FR-032 — message names the conflicting record;
  nothing is changed), `NOT_FOUND`.
- **Side effects**: with `keep`, inserts a `DispositionHistory` row;
  status change, history insert, and column clear happen in one
  transaction. Frontend re-invokes `get_value_summary` afterwards (the
  firearm re-enters the value summary, FR-015/FR-025).

_Amended by [spec 002](../../002-firearm-identification/contracts/tauri-commands.md):
input gains `confirmedWarnings?: boolean`; errors also include the
FR-007/FR-008 year exception and `ORIGINAL_MARKS_MATCH`, both inside the
same transaction as the status change and history insert._

### `delete_firearm`

- **Input**: `id: number`, `confirmed: true` (frontend enforces the
  confirmation dialog before ever sending `confirmed: true`).
- **Output**: `{ deleted: true }`.
- **Errors**: `NOT_FOUND`.
- **Side effects**: cascades to delete associated Photos and
  DocumentAttachments (spec Assumption).

### `get_firearm`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#firearms-amended): `FirearmDetail` gains `mount`._

- **Input**: `id: number`.
- **Output**: `FirearmDetail`: the `Firearm` plus `dispositionHistory`, its
  retained `DispositionHistory` rows (newest first, FR-033). Photos and
  documents come from `list_photos` / `list_documents`; the policy and the
  computed insurance-status flags come from `list_insurance_policies` and
  `list_firearms`, so nothing is fetched twice.
- **Errors**: `NOT_FOUND`.

## Browse, search, group (User Story 2)

### `list_firearms`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#firearms-amended): `FirearmSummary` gains `mountedOn` and `mountedCounts`; search and `groupBy` are unchanged._
_Amended by [spec 021](../../021-photo-filter/contracts/tauri-commands.md): the input gains `photos` (`"any" | "with" | "without"`, the firearm's own photos) and the output `shownValue` (the listed active firearms and the active records mounted on them, each once)._
_Amended by [spec 007](../../007-document-preview/contracts/tauri-commands.md#search-content-only): the search term also matches the names of the firearm's documents._
_Amended by [spec 022](../../022-collection-sort/contracts/tauri-commands.md#list_firearms): the input gains `sort` (`{ by, direction }`, make and model A to Z when absent), and `FirearmSummary` gains `sortValue`._

- **Input**:
  ```ts
  {
    query?: string;                 // free-text, run against firearms_fts
    groupBy?: "type" | "caliber" | "make";
    includeDisposed?: boolean;      // default false, FR-025
    view?: "list" | "tile";         // informational; both return the same data shape
  }
  ```
- **Output**: `{ groups: { key: string; firearms: FirearmSummary[] }[] }`
  where `FirearmSummary` includes id, make, model, nickname (FR-031),
  serial number (so firearms sharing a make and model stay
  distinguishable in lists),
  caliber, type, status, thumbnail reference (`thumbnailPhotoId` or
  generic type key), estimated value, scheduled coverage
  (`insurancePolicyId`, `scheduledCoverageAmount`; both null when the
  firearm is unscheduled), and computed insurance-warning
  flags (for SC-004's "always visibly flagged" requirement).
  _Amended by [spec 005](../../005-regulated-item-types/spec.md): the summary also carries `registeredAs`; see 005's command contract._
- **Search semantics**: `query` matches as a phrase whose last word may be
  partial (`"cracked han"` finds "cracked handle"), so results can update
  as the user types.
- **Performance contract**: MUST return within 500ms at 10,000-record
  scale (Principle IV) — implemented via the FTS5 index and indexed
  columns on `firearm_type_id`/`caliber`/`make`.

_Amended by [spec 002](../../002-firearm-identification/contracts/tauri-commands.md):
`groupBy` gains `"origin"`; `query` also matches origin, year, country,
importer and original marks._

_Amended by [spec 004](../../004-cartridges-action-types/contracts/tauri-commands.md): `groupBy` gains `"cartridge"` and
`"action_type"`; `FirearmSummary` carries `cartridge` and `actionType`; `query`
also matches both._

## Insurance & valuation (User Story 3)

### `list_insurance_policies`

_Amended by [spec 024](../../024-insurance-search/contracts/tauri-commands.md): the input gains an optional `query`, which lists only the policies it matches._

_Amended by [spec 034](../../034-documents-filter/contracts/tauri-commands.md): the input also gains an optional `documents` (`"any" | "with" | "without"`), keeping the policies with or without a document attached._

- **Input**: `{}`.
- **Output**: `InsurancePolicy[]`, ordered by name, each with its derived
  status as of today: `isInForce`, `isExpired`, `isExpiringSoon` (facts about
  its dates) and `expiringWarning`, `expiredWarning` (what to warn about,
  after FR-028's suppression for a renewed or replaced blanket policy).
  `create_insurance_policy` and `update_insurance_policy` return the same
  shape. Populates the
  coverage-assignment policy picker (not itself an acceptance-scenario
  requirement, but necessary plumbing `assign_firearm_coverage` depends on
  the frontend already knowing).

### `create_insurance_policy` / `update_insurance_policy`

- **Input**: `InsurancePolicyInput` (all InsurancePolicy fields except id, including the optional `notes`; a blank value is stored as null, FR-027).
- **Output**: `InsurancePolicy`.
- **Errors**: `VALIDATION_ERROR` (e.g. end date before start date; blanket
  policy dates overlapping another blanket policy by more than a shared
  boundary day — FR-036, the message names the other policy).

### `get_policy_deletion_impact`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#insurance-amended): `scheduledFirearms` becomes `scheduledRecords`, and the counts cover firearms and accessories together._

_Amended by [spec 019](../../019-policy-documents/contracts/tauri-commands.md#get_policy_deletion_impact-id---policydeletionimpact-amended): the output also has `documentCount`, the policy's documents deleted with it._

- **Input**: `id: number`.
- **Output**: `{ isExpired: boolean, isBlanketInForce: boolean, scheduledFirearmCount: number, scheduledFirearms: { id: number; make: string; model: string; nickname: string | null }[], blanketFirearmCount: number, unscheduleOutcome: "blanket" | "uninsured", otherPolicies: { id: number; name: string; isExpired: boolean }[] }`.
- **Errors**: `NOT_FOUND`.
- Read-only. `blanketFirearmCount` is the number of active unscheduled
  firearms that lose blanket coverage because this is the blanket policy
  currently in force (0 otherwise). `unscheduleOutcome` says what happens to
  firearms left unscheduled: they fall under another blanket policy that is
  in force after the deletion (`"blanket"`) or are uninsured
  (`"uninsured"`). Lets the frontend build the FR-034 dialog before anything
  changes.

### `delete_insurance_policy`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#insurance-amended): moving or unscheduling covers the policy's accessories as well as its firearms._

_Amended by [spec 019](../../019-policy-documents/contracts/tauri-commands.md#delete_insurance_policy-id-confirmed-scheduledfirearms---deletepolicyresult-amended-behavior): the policy's documents are deleted with it, in the same transaction._

- **Input**: `id: number`, `confirmed: true`, and, when the policy has
  scheduled firearms, `scheduledFirearms`:
  `{ action: "move", targetPolicyId: number } | { action: "unschedule", confirmUnschedule?: true }`.
- **Output**: `{ deleted: true, movedCount: number, unscheduledCount: number }`.
- **Behavior** (FR-034): one transaction. `move` reassigns every scheduled
  firearm to the target policy, keeping `scheduledCoverageAmount`.
  `unschedule` clears the policy and scheduled amount. Then the policy is
  deleted. Unscheduled (blanket) firearms need no handling: their coverage is
  computed. Frontend re-invokes `get_value_summary` afterwards.
- **Errors**: `POLICY_HAS_FIREARMS` (scheduled firearms exist and
  `scheduledFirearms` omitted; nothing changed), `VALIDATION_ERROR` (target
  missing, equal to the deleted policy, or nonexistent; `unschedule` on a
  non-expired policy without `confirmUnschedule`), `NOT_FOUND`.

### `assign_firearm_coverage`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#insurance-amended): unchanged for firearms; an accessory is scheduled through the added `assign_accessory_coverage`._

- **Input**: `firearmId: number`, `{ policyId: number | null, scheduledCoverageAmount?: number }`.
  A non-null `policyId` schedules the firearm under that policy and requires
  `scheduledCoverageAmount`; `policyId: null` makes it unscheduled, i.e.
  covered by the blanket policy in force (FR-036). There is no per-firearm
  blanket assignment.
- **Output**: `Firearm`.
- **Errors**: `VALIDATION_ERROR`.

### `get_value_summary`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#insurance-amended): `ValueSummary` gains the firearms and accessories subtotals, `blanket.accessoryCount`, and `RecordRef`s in place of `firearmId`._

- **Input**: `{}` (always reflects current active, non-disposed firearms per FR-025).
- **Output**:
  ```ts
  {
    collectionTotal: number;               // whole dollars, all active firearms
    blanket: {                             // blanket policy in force today; null if none
      policyId: number;
      policyName: string;
      limit: number;
      total: number;                       // sum of values of active unscheduled firearms
      firearmCount: number;
      underInsured: boolean;
    } | null;
    byPolicy: {                            // policies that have scheduled firearms
      policyId: number;
      policyName: string;
      isExpired: boolean;
      isExpiringSoon: boolean;
      individuallyScheduled: {
        firearmId: number;
        estimatedValue: number;
        scheduledAmount: number;
        underInsured: boolean;
      }[];
    }[];
    uninsured: { firearmId: number; estimatedValue: number }[]; // unscheduled firearms when no blanket policy is in force
  }
  ```
- **Recompute contract**: the frontend re-invokes this after every
  mutating command (`create_firearm`, `update_firearm`, `dispose_firearm`,
  `delete_firearm`, `assign_firearm_coverage`, policy CRUD) so the
  displayed summary is never stale (FR-015, SC-003) — no separate
  "refresh" action exists.

## Photos & documents (User Story 4)

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#photos-and-documents-amended): the commands that take a `firearmId` take an `owner: RecordRef`, a firearm or an accessory._

### `list_photos` / `list_documents`

_Amended by [spec 007](../../007-document-preview/contracts/tauri-commands.md#list_documents): `list_documents` also reports how each document can be shown (`previewKind`, `previewAvailable`, `openable`)._

- **Input**: `firearmId: number`.
- **Output**: `PhotoSummary[]` / `DocumentSummary[]` — omit `originalBytes`/
  `fileBytes` (a document's bytes are read back only by `open_document`,
  and never at all for photos, which only ever need their pre-generated
  `thumbnailBytes` in the UI) to keep these list payloads small. Not in the original contract
  list, but necessary plumbing for `PhotoGallery`/`DocumentList` display.

_Amended 2026-11-23: a photo whose stored thumbnail is over 1 MiB, or isn't a BLOB, has an empty `thumbnailBytes` (see `get_photo_thumbnail`)._

### `add_photo`

_Amended 2026-10-11: `ATTACHMENT_LIMIT_REACHED` when the owner already has 50 photos ([spec FR-007](../spec.md)). The message names the owner's kind ("This firearm has 50 photos, the most it can have."), `details` is `{ limit: 50 }`, and nothing is stored. It is checked after the mime type and the owner, before the photo is decoded._

_Amended 2026-11-04: `ATTACHMENT_TOO_LARGE` when the photo is over 15 MiB ("A photo can be at most 15 MiB.") or would take the owner's photos and documents past 1 GiB together ("This firearm's photos and documents can total at most 1 GiB."), checked after the count; `details` is `{ limit }` in bytes, the message names no file, and nothing is stored ([spec FR-007](../spec.md)). The type is the one the first bytes show, JPEG or PNG, whatever the name says, and `mimeType` is no longer taken; `VALIDATION_ERROR` when they show neither ("photo.jpg isn't a JPEG or PNG photo."), judged before the photo is decoded._

_Amended 2026-11-23 (code scanning alert untrusted-images/cwe-789/src-tauri/src/models/photo.rs#generate_thumbnail): `VALIDATION_ERROR` naming the photo ("photo.jpg has more pixels than HoploDex reads.") for a photo over 16,384 pixels on a side, a JPEG over 64 megapixels (67,108,864 pixels) unless it is a baseline one with a single first scan of every component and headers HoploDex reads exactly (a progressive or multi-scan one never is), or any photo whose decoded pixels would pass the `image` crate's 512 MiB budget; nothing is stored ([spec FR-007](../spec.md)). The same applies to `add_photo_from_path`._

_Amended 2026-12-09: `VALIDATION_ERROR` ("Could not decode the image file.") for a JPEG of more than 100 scans; nothing is stored. The same applies to `add_photo_from_path`._

_Amended by [spec 040](../../040-photo-storage/contracts/tauri-commands.md): `PHOTO_STORAGE_UNDECIDED` while the database hasn't chosen how it stores photos, and what is stored follows those answers. The same applies to `add_photo_from_path`._

- **Input**: `firearmId: number`, `fileBytes: Uint8Array`, `originalFilename: string`, `mimeType: string`.
- **Output**: `Photo` (with generated `thumbnailBytes`). First photo added
  to a firearm automatically becomes `thumbnail_photo_id` (FR-008).
- **Errors**: `VALIDATION_ERROR` (unsupported mime type), `NOT_FOUND`.

### `add_photo_from_path` / `add_document_from_path`

_Amended 2026-10-11: `ATTACHMENT_LIMIT_REACHED`, as `add_photo` and `add_document`._

_Amended 2026-11-04: `ATTACHMENT_TOO_LARGE`, as `add_photo` and `add_document`, judged from the opened file's size before any of it is read; then the type from the first 1,024 bytes (a document's from its name too) before the rest is read; and a file that grows past that size while it is read is refused (`VALIDATION_ERROR`)._

_Amended 2026-11-19 (code scanning alert 89): the input is unchanged, but the backend reads only a `path` the main window's native drop recorded for the open session (`session::grants`), at most two minutes before, and once. Any other path, whether or not the file exists, is `VALIDATION_ERROR` ("That file wasn't dropped onto HoploDex. Drop it again, or choose it with the button.") before reach or the file is looked at._

- **Input**: `firearmId: number`, `path: string`.
- **Output**: as `add_photo` / `add_document`. The backend reads the
  file itself and takes the original filename from the path and the mime
  type from its extension (`services::attachments`).
- **Why**: files dragged onto the window from the desktop reach the
  frontend as paths, never as `File` objects (WebKitGTK exposes none, and
  Tauri's own drag-drop handling must stay enabled so the webview doesn't
  navigate to a dropped file). The file pickers keep using
  `add_photo`/`add_document` with bytes.
- **Errors**: `VALIDATION_ERROR` (a folder, or — for photos — anything
  but JPEG/PNG), `NOT_FOUND` (path missing or unreadable).

### `get_photo_thumbnail`

- **Input**: `photoId: number`.
- **Output**: raw thumbnail bytes for one photo. Not in the original
  contract list, but lets browse views render a firearm's thumbnail
  without fetching its full photo list.

_Amended 2026-11-21: it reads the thumbnail without the original, as `list_photos` does, so a photo too large to open ([spec FR-007](../spec.md)) still shows one._

_Amended 2026-11-23 (code scanning alert untrusted-images/cwe-770/src-tauri/src/commands/photos.rs#get_photo_thumbnail): the bytes come as a raw binary IPC response (an `ArrayBuffer`), not a JSON number array. A stored thumbnail over 1 MiB, or one that isn't a BLOB, which no HoploDex makes, isn't read: `ATTACHMENT_TOO_LARGE` ("This photo's thumbnail is too large to show. HoploDex shows one of at most 1 MiB.", `details` `{ limit }`), and the browse view shows the type's drawing. `list_photos` gives that photo an empty `thumbnailBytes`._

### `get_photo_original`

- **Input**: `photoId: number`.
- **Output**: the photo's full-resolution original bytes as a raw binary
  IPC response (an `ArrayBuffer` in the frontend, not a JSON number
  array, so multi-megabyte photos transfer quickly). Used by the record
  view's photo viewer and plate, where condition details must be legible.
- **Errors**: `NOT_FOUND`.

_Amended 2026-12-21 ([#449](https://github.com/exodious/HoploDex/issues/449)): for a still PNG with a rotation tag the bytes are a turned copy, not the stored ones ([showing a photo](../../../docs/architecture/commands-and-session.md))._

_Amended 2026-11-21: also `ATTACHMENT_TOO_LARGE` for a photo over 31 MiB stored before the limits ("This photo is too large to open. HoploDex opens one of at most 31 MiB."; `details` is `{ limit }` in bytes, [spec FR-007](../spec.md)). `export_collection` fails with the same code when a record it exports holds one (below)._

_Amended 2026-12-01: also `ATTACHMENT_TOO_LARGE` for a photo whose header says it has more than 134,217,728 pixels (512 MiB at 4 bytes a pixel), or can't be read, read from the header before any of it leaves the backend ("This photo has too many pixels to show."; `details` is `{ limitPixels }`). The photo stays stored; the record page's plate keeps its thumbnail, and the photo viewer and the slideshow say so in place of the photo. `add_photo` and `add_photo_from_path` refuse a photo over that count as one over the other pixel limits ("photo.jpg has more pixels than HoploDex reads.", `VALIDATION_ERROR`). A JPEG's size is read from its own frame header, found by passing over each segment by the length it states; one whose frame can't be found that way, or whose frame the decoder reads differently, isn't added ("Could not decode the image file.") and isn't shown._

### `set_thumbnail_photo`

- **Input**: `firearmId: number`, `photoId: number`.
- **Output**: `Firearm`.
- **Errors**: `NOT_FOUND`.

### `delete_photo`

- **Input**: `photoId: number`, `confirmed: true`.
- **Output**: `{ deleted: true }`. If the deleted photo was the thumbnail,
  `thumbnail_photo_id` falls back to the next-oldest remaining photo, or
  `null` (generic thumbnail) if none remain.

### `add_document` / `delete_document`

_Amended by [spec 007](../../007-document-preview/contracts/tauri-commands.md#add_document): `add_document` accepts only document types, recognized by name and content, and stores the content's own type; deleting also removes the name from the search index._

_Amended 2026-10-11: `add_document` fails with `ATTACHMENT_LIMIT_REACHED` when the owner already has 50 documents ([spec FR-010](../spec.md)), as `add_photo` does for photos ("This firearm has 50 documents, the most it can have."). It is checked after the type and the owner._

_Amended 2026-11-04: `add_document` fails with `ATTACHMENT_TOO_LARGE` when the document is over 30 MiB ("A document can be at most 30 MiB."), checked first, or would take the owner's photos and documents past 1 GiB, checked after the count, as `add_photo` does ([spec FR-010](../spec.md))._

- Analogous to photo commands, without thumbnail generation. The stored
  `file_bytes` never cross the IPC boundary; `open_document` is the only
  way to reopen a document.

### `open_document`

_Amended by [spec 007](../../007-document-preview/contracts/tauri-commands.md#open_document-amended-native-consent): a confirmation comes before any copy is written, and the document is handed to another program only if it still passes the type check._

- **Input**: `id: number`.
- **Output**: nothing. Reopens the document from its record (FR-010) in
  the OS default app for its file type, by writing a temporary copy to
  `<app cache dir>/opened-documents/<id>/<original filename>` (reduced to
  a single, OS-safe path component) and handing that path to the OS. The
  webview can't display arbitrary files itself. **Lifecycle (FR-035):** the whole
  `opened-documents` folder is deleted when the app exits normally
  (window close, quit, or an OS shutdown where the platform lets the app
  run cleanup). The app cannot tell when an external viewer has closed the
  file, since many viewers hand off to an already-running process, so
  cleanup on exit is the guarantee. The folder is also swept at every
  startup as a backstop for crashes and forced kills, and anything that
  could not be deleted is retried then. Deletion uses secure deletion
  (overwrite before unlink) where the OS supports it. Decrypted copies
  therefore never outlive the session that created them.
- **Errors**: `NOT_FOUND`, `INTERNAL_ERROR` (copy couldn't be written or
  no app could open it).

_Amended 2026-11-21: also `ATTACHMENT_TOO_LARGE` for a document over 31 MiB stored before the limits ("This document is too large to open. HoploDex opens one of at most 31 MiB."; `details` is `{ limit }` in bytes, [spec FR-010](../spec.md)), before any copy is written._

### `get_generic_thumbnail`

- **Input**: `key: string` (a `FirearmType.generic_thumbnail_key`).
- **Output**: raw PNG bytes of the bundled generic-thumbnail asset
  (research.md §10). No longer used by the frontend, which draws each
  type's generic thumbnail as inline vector line art (FR-009) instead of
  fetching these placeholder images.

## Export / Import (User Story 5)

### `export_collection`

_Amended by [spec 025](../../025-export-documents/contracts/tauri-commands.md): `ExportResult` gains `documentsFolderPath` and `exportedDocumentCount`, and `ATTACHMENT_TOO_LARGE` also names a document too large to read._

_Amended by [spec 021](../../021-photo-filter/contracts/tauri-commands.md): the `filter` carries `list_firearms`'s `photos`, so "filtered" follows the collection page's photo filter too._

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#export-and-import-amended): the record set comes from the added `get_export_scope`, and `ExportResult` gains `accessorySpreadsheetPath` and `exportedAccessoryCount`._

_Amended 2026-10-09 (#74, #68): an export's names are reserved fresh and a photo's file name is a basename; see [spec 006's "Two tables"](../../006-accessory-links/contracts/spreadsheet-format.md#two-tables)._

_Amended by [spec 022](../../022-collection-sort/contracts/tauri-commands.md#get_export_scope-export_collection): the filter's `groupBy` and `sort` order a `"filtered"` export's firearms as the page shows them._

_Amended 2026-11-19 (code scanning alert 110): the input is `{ format, folderToken: string, scope, filter? }`, `destinationFolder` gone. `folderToken` is what the new scoped command `choose_export_folder` returned: no input, it opens the system's folder chooser from Rust and returns `{ token: string, path: string } | null` (`null` when canceled), holding the folder for the open session. A token that isn't a held answer is `VALIDATION_ERROR`; the folder must be absolute and exist (`VALIDATION_ERROR` "That folder isn't there any more…") and is never made; reach is checked as before. An export that finishes uses the token up; one that fails or is stopped leaves it for another try._

_Amended 2026-11-21 ([spec FR-007](../spec.md)): also `ATTACHMENT_TOO_LARGE` when a record it exports holds a photo over 31 MiB stored before the limits, naming the photo's file and the record as messages name one (006 FR-005): "old.png on Glock 19 is too large to export. HoploDex exports photos of at most 31 MiB."; `details` is `{ limit }` in bytes. The export fails as a whole and removes what it made; it succeeds once that photo is deleted._

_Amended 2026-11-21: when the picked folder may be on another computer (a `\\server\share` path or a drive letter mapped to one on Windows; an NFS, SMB, AFS, Ceph, Coda or 9P mount, or any FUSE mount, which is how gvfs, kio-fuse, sshfs and the Flatpak document portal reach a share, on Linux; a volume not marked local on macOS), the backend asks first in a native confirmation (`services::consent`), "Export to a folder that may be on another computer?", saying the folder may be on another computer, naming it and how many records the export holds, with **Export** and **Cancel**. Cancel writes nothing and is `OPERATION_STOPPED` ("Nothing was exported."), leaving the token for another try._

_Amended 2026-12-01: after that confirmation, the export doesn't list the records again. It writes the ones the confirmation counted, with their field values as they are at the write, so one added or newly matching meanwhile is left out, as is one deleted meanwhile, even if another record has taken its row id; `ExportResult`'s counts say what was written._

- **Input**: `{ format: "csv" | "xlsx", destinationFolder: string, scope: "all" | "filtered", filter?: ListFirearmsInput }`.
- **Output (progress events, then)**: `{ spreadsheetPath: string, photosFolderPath: string, exportedFirearmCount: number, exportedPhotoCount: number }`.
- **Behavior**: `scope` resolves the Edge Case "export while a filter is
  active" — the frontend must pass the currently-active `list_firearms`
  filter explicitly rather than the backend guessing; default is `"all"`.
  Produces one spreadsheet (all recorded fields per FR-018) plus a
  sibling folder of original-format photo files.

### `import_collection`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#export-and-import-amended): the input is one or two files; `ImportResult` and its row reports gain `table`, conflicts gain `existingRecord`, and mount warnings arrive in `warnings`._

_Amended by [spec 008](../../008-hardening-batch/contracts/tauri-commands.md): the file is read in a confined helper outside the session's lock, within limits, and one that passes a limit is refused as a whole with `IMPORT_LIMIT_EXCEEDED` before any row is saved. `cancel_import` stops the reading (`OPERATION_STOPPED`), and `import_collection:progress` gains `phase`._

_Amended 2026-11-19 (code scanning alert 89): the input is `{ fileTokens: string[] }`, one or two of what the new scoped command `choose_import_files` returned: no input, it opens the system's file chooser from Rust (`.csv` and `.xlsx`, several at once) and returns `{ token: string, path: string }[]` (empty when canceled), holding the files for the open session. A file's format is its extension's. A token that isn't a held answer is `VALIDATION_ERROR`, before any file is read. An import that finishes uses the tokens up; one that fails or is stopped leaves them for another try._

- **Input**: `{ filePath: string, format: "csv" | "xlsx" }`.
- **Output (progress events, then)**: `{ sessionId: string, importedCount: number, updatedCount: number, skippedCount: number, rowErrors: { row: number; message: string }[], conflicts: ImportConflict[] }`.
  Each `ImportConflict`
  carries `duplicateAllowed: boolean`, false where FR-032 would block the
  resulting record, so the frontend offers only skip and overwrite there.
- **Behavior**: Rows failing validation are reported per-row without
  discarding successful rows (FR-020). Rows matching an existing
  `(make, model, serial_number)` key produce an `ImportConflict` requiring
  resolution rather than being silently applied. FR-031/FR-032 apply per
  row: a duplicate nickname is a row error; a `duplicate` resolution is
  only valid where FR-032 would allow the resulting record.

_Amended by [spec 002](../../002-firearm-identification/contracts/tauri-commands.md):
output gains `warnings: { row: number; message: string }[]` for the FR-009
original-marks match (a row still imports); a row's main-marks match is not
a conflict at all when both it and the existing record have a year of
manufacture and the years differ._

_Amended by [spec 004](../../004-cartridges-action-types/contracts/tauri-commands.md): output gains `derivedCalibers` and
`snappedValues` for the report, and a row is matched after its make and model
are snapped._

### `resolve_import_conflicts`

_Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#export-and-import-amended): an `overwrite` or `duplicate` applies the row's mount, and its warnings arrive in `warnings`._

_Amended 2026-10-09 ([#64](https://github.com/exodious/HoploDex/issues/64)): an import's held conflicts belong to the open of the database that read them (`OpenDatabase::imports`), not to the app. A close, lock, idle lock, switch, restore, take-over, sleep or shutdown drops them, and reopening the same file starts with none, so `importSessionId` resolves only in the open that made it. Otherwise (resolved, never made, dropped for a newer one, or from another open) the command fails with `NOT_FOUND` and applies nothing. At most 3 imports are held, the oldest dropped first. An `overwrite` or `duplicate` applies only while the matched record still has the record identifier it had when the conflict was found; if it was deleted or replaced, the conflict is reported in `unresolved` (and is not kept: import the file again)._

- **Input**: `{ importSessionId: string, resolutions: { conflictId: string; action: "skip" | "overwrite" | "duplicate" }[], applyToRemaining?: "skip" | "overwrite" | "duplicate" }`.
- **Output**: `{ resolvedCount: number, unresolved: { row: number; message: string }[] }`.

  _Amended by [spec 038](../../038-import-links/contracts/tauri-commands.md): the output also names earlier warnings to drop, `replacedWarnings`._
- **Behavior**: Implements FR-026's per-row resolution plus "apply to all
  subsequent conflicting rows" option; `applyToRemaining` only affects
  conflicts not explicitly listed in `resolutions`. `duplicate` (explicit
  or via `applyToRemaining`) is rejected for a conflict FR-032 would
  block, and an `overwrite` that fails validation (for example a nickname
  clash, FR-031) is rejected likewise. Such conflicts are returned in
  `unresolved` and stay open in the session, so a different action can
  still be chosen for them; only infrastructure failures abort the call.
