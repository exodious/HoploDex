# Research: Audit Mode, and Undo for Mark Verified and Still Current

Each section is a decision, its reason and the alternatives left. The product choices were the owner's (spec.md, Clarifications); this file settles only how to build them.

## §1 Where a run lives

**Decision**: in the app shell, as the slideshow's session is (`useState` in `AuditProvider`, one run for each kind), offered through an `AuditContext`. The route `{ page: "audit", kind }` shows it. Opening it with `open()` puts the list page on the trail, so **Close**, Esc and the record page's back link all use `back` and return to the list with its scroll position (030 research.md §7; the shell's `restore`).

**Why**: the spec asks for the slideshow's lifetime (until the database closes or locks, resume after opening a record). The shell is remounted per open database (`SessionProvider`), so a lock or close drops the runs with no extra code, which is FR-004's "forgotten". A record opened from a step pushes the audit route on the trail, so going back lands on the same step, as the slideshow does.

**Alternatives**: React state in the list pages (lost on leaving the page, which FR-004 forbids); a module-level store (survives a lock, which FR-004 forbids); saving in the database (a table and migration for nothing the owner wanted: decision 8).

## §2 The steps

**Decision**: the list page passes its rows to the shell as `AuditCandidate[]` (record, active, `verifiedOn`) when **Audit** is pressed, in the list's order and holding every record the list does, drawn or not (023 FR-007), and `startRun` makes the run from them. A step is an active record; `passedAtStart` is those whose `verifiedOn` is today (`todayIso()`, the local day the backend's `today()` also uses). A held run keeps its own copy of the steps and does not follow the list afterwards (spec Edge Cases).

**Why**: the list page already holds the rows it draws and selects from; `verifiedOn` is on every summary. Nothing is fetched to start, which is how the 1 second budget holds at 10,000 records. No flag is read (`verificationDue` stays #314's).

**Alternatives**: asking the backend for the list's record ids (a new command and a second place that applies the search, filters and sort); reading `verificationDue` (#314, and it can't express "today").

## §3 Marking, passing over and Undo

**Decision**: `auditRun.ts` holds pure functions on an `AuditRun` ([data-model.md](data-model.md)): `startRun`, `next`, `previous`, `markedWith`, `unmark`, `counts`, `skippedRecords`. Marking calls `markVerified(scope, [record])` and applies its output: the record is **marked**; each other record in `changes` (mounted below it) is **passed** unless already marked. `unmark(run, record, changes)` sets the record to none and each other changed record back to none unless it was in `passedAtStart` or another mark covers it. **Undo** calls `restoreVerified(scope, changes)` then `unmark` and moves to that record's step. The page's own Mark verified and its revert reach the same two functions through a second, nested context (`AuditStepContext`: `noteMarked`, `noteUndone`) that only `AuditPage` provides around the record page it shows. A record page opened from a list, or from a step by a link, has none, so its marks never touch a held run (spec Edge Cases: a record verified outside the audit is shown with its new date when reached).

**Why**: one rule for both paths means the page's markers and the bar's Undo can't disagree (FR-015). Records mounted below are exactly `changes` minus the record, so no mount graph is rebuilt in the page; the bar's "will be verified with it" text reads the summary's `mountedCounts` (every active record below, at any depth, by kind: 006).

**Alternatives**: re-reading each record's date after every mark to decide what was passed (a fetch per mark; the output already says).

## §4 Moving between steps

**Decision**: `next` and `previous` scan from the position for the nearest step that is not passed and whose record is still active in the collection store (`firearmsById`/`accessoriesById` after `refresh`); a deleted or disposed record is passed over silently and is not counted as skipped. With none left, `next` finishes (`finished = true`) and `previous` is unavailable. A step after Undo is shown again at once.

**Why**: the store is already refreshed after every change, so it is the current truth about status and existence; a record deleted from a step (the page's Delete) is gone from it, and the run moves on.

## §5 The page under the bar, focus and keys

**Decision**: `AuditPage` renders the bar and then `FirearmRecordPage` or `AccessoryRecordPage` with `key={id}`, as the shell does for a record, so each step loads and unmounts like opening one. The record pages are unchanged apart from §6; the bar is `position: sticky` under the top bar. A wrapper with `tabIndex={-1}` takes focus after each move (`placeFocus`), and a polite live region says "Step 12 of 49" and the results. `useAuditKeys` handles ← and → on `window` with the shell's own guards for Escape (modifiers, a dialog or popover open, a text field) plus the photo viewer, whose element is checked by role; Esc is already the shell's `back.go()`, which for the audit route is the list. Enter needs no code: **Mark verified & next** is a normal button.

**Why**: the guards exist, reused as written; the photo viewer is a dialog in this app, so the same `[role="dialog"]` check covers it (confirmed when building; the plan's task checks it).

## §6 Undo on a record page

**Decision**: `useReviewActions({ record, name, onChanged, valueUpdatedOn, estimatedValue, active })` in `useReviewActions.tsx` returns the two actions' buttons (null while their marker shows or the record is disposed) and the two markers (`ChangedMark`, `change.saved` as the saved day or "Never" / "Date not recorded"). `TitleCell` gains a `mark` prop rendered in its `dt`. The marker lives in the hook's state, so it goes when the page unmounts (leaving), and the pages call its `clear()` when **Edit** opens and when the record is disposed or restored from a backup (spec FR-014). It also shows only while what its action set still stands ([data-model.md](data-model.md), Review marker). Reverting Last verified calls `restoreVerified` with the changes `markVerified` returned; reverting Value updated calls the new `restoreValueDate`.

**Why a new command**: `confirm_value` changes one column and `restore_verified` puts back a different column, so there is nothing to reuse for the value date, and going through `update_firearm` would re-run every save rule and could change what a save changes (023 research.md §3: these actions deliberately change one column and nothing else). It takes the record and the previous day (or none), checks as `restore_verified` does, and refuses a day for a record with no estimated value (the amount-less record has no date, 023 data-model.md).

**Alternatives**: a toast with Undo (it goes after about 4 seconds; the issue asks for as long as the page shows, decision 13); keeping the old `confirm_value` output and adding `previous` to it (a contract change for a value the page already has).

## §7 Cost of a step

Opening a record is a few `invoke` calls (the record, its photos' refs, its mounts, its documents). A step costs the same, so 1 second holds. Starting costs a pass over the list's rows (10,000) in the page. There is no extra command and no `performance_test.rs` line for the audit itself: its budget is a Vitest timing check of `startRun` and `next` at 10,000 steps and an E2E check at the large collection's size (`large-collection.e2e.ts`). The one for `restore_value_date` is a single-row `UPDATE` and is added for completeness.

## §8 Starting the accessory run from the summary

**Decision**: the summary's **Audit accessories** can't read the Accessories list, because that page isn't mounted while the audit shows. `AuditContext` holds a `pendingStart: RecordKind | null`. The button calls `requestStart("accessory")`, which sets it and `navigate`s to the Accessories page; that page, once its first listing has loaded, sees the request, clears it, starts the run from the list it holds as **Audit** does, unless it holds an unfinished run, which stays as it was left (only **Start over** replaces one), and `open`s the audit route (so **Close** returns to the Accessories page). The firearm run is left held or finished as it was.

**Why**: the list, its filters and its order are the page's (spec FR-001, FR-002), so the page must build the steps, and the Accessories page keeps its own search, filters and sort in the shell already, so the walk is of that list "as it is". **Audit the skipped** needs no list: its steps are the skipped records.

**Alternatives**: a second copy of the list query in the shell (two places that apply the filters); starting from an unfiltered list (not what FR-002 says).

## §9 Words

The texts are in `auditWords.ts` and `reviewWords.ts` (existing: `markedOneText`). "Audit" is the owner's word; the verified date keeps "Last verified" and **Mark verified**.
