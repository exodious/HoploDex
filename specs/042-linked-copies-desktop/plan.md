# Implementation Plan: Linked Copies on the Desktop

**Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

## Summary

The core of [041](../041-copy-changes/spec.md) is used as merged. This adds one exchange cycle (read, compare, apply or ask, summarise, write) run as a tracked operation at the moments the owner decided, a per-computer exchange-folder setting, new commands over the core's functions, and the screens: a status strip, *Linked copies*, *Settle conflicts*, *What changed*, the notices dialog, make-copy, unlink, *Move this copy here* and a five-step *Compare with another copy* (way B of Clarification 7). No migration. The owner's answers are recorded in the spec's Clarifications (the two small core changes of 1 and 2 are in scope).

## Technical Context

**Language/Version**: Rust (core crate and app), TypeScript and React 18 (page)

**Primary Dependencies**: none new. The 041 cryptography crates are already in. A file watcher is not used (research §3).

**Storage**: one optional field on a `machine.json` recent entry (`exchangeFolder`); nothing in the database ([data-model.md](data-model.md))

**Testing**: `cargo nextest` on real encrypted databases and temporary folders with the core's `linked_copies_support`; Vitest; WebdriverIO E2E

**Target Platform**: Linux (packages and Flatpak), macOS, Windows

**Performance Goals**: constitution's actions ≤ 1 s and no blocking of the page; measured at 10,000 firearms and 10,000 accessories (research §12)

**Constraints**: nothing that needs no decision is shown as a dialog; the summary and conflict lists in memory only; no new user-facing limit except the 60-second listing interval the owner approved (Clarification 3); the core unchanged except for the small changes the owner approved: Clarifications 1 and 2, the bounded scan (FR-027) and those of the review of 2026-12-19 (tasks Phase 11)

**Scale/Scope**: one new command area, one session module, one setting, about eight screens

## Constitution Check

- **Code quality**: one `exchange` function and one session module; the screens reuse `Dialog`, `Button`, `Badge`, `ConfirmDialog`, the restore comparison's table and the shell's banner. No crate new to the build. Pass.
- **Testing**: tests are written first and fail ([Test Levels](#test-levels)); real persistence, no mocked database. Pass.
- **UX consistency**: every dialog is a `<form>` with one submit button (the one Enter rule, #44); passphrases only in the native dialog; destructive confirmations focus *Cancel*; the new screens join the screenshot walk (`CLAUDE.md`'s consistency list). Pass.
- **Performance**: the cycle runs as a background operation; the one new recurring cost is a folder listing of names every *P* seconds; measured against the budgets (research §12). Pass, subject to that measurement.
- **Privacy and data handling**: the summary of record labels is memory only; the exchange folder is a setting of the computer, not of the collection; the desktop deletes no changes file (the core's secure delete does); log lines hold only fixed text and codes. Pass.

**Attack surface** (`docs/attack-surface.md`): `linked-copies` changes (the desktop half: triggers, folder listing, the setting, names shown as text, the in-memory summary); `ipc-commands` changes (the new scoped commands and `move_linked_copy_here`); `paths` (the folder is a grant-token pick); `plaintext-lifetime` and `logging` (what is held in memory and what is logged). The reasoning stays in [research.md](research.md) §13.

## Test Levels

| Story | E2E journey | Other E2E (real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|--------------------------------|------------------------------------|
| US1 make a copy | `linked-copies.e2e.ts`, `describe("042 US1 - …")`: make a copy from the seeded collection, see both listed | the screenshot walk gains *Linked copies* (linked and unlinked) | US1-2, US1-3, US1-4: Rust (`linked_copies_desktop_test.rs`); the make-copy form: Vitest |
| US2 changes flow | the US1 file: two apps over one folder, each edited and closed in turn, both end identical, the summary lists each | a lock or close with the folder gone finishes (locking is real-app behavior) | US2-1 to 6: Rust (timers with a fake clock, close and lock hooks, form-open deferral, memory-only summary); the summary dialog: Vitest |
| US3 conflicts | the US1 file: change one field differently on each, settle on either, both match | the screenshot walk gains the strip states and *Settle conflicts* | US3-1 to 5: Rust; the dialog's rules: Vitest |
| US4 notices | the US1 file, `describe("042 US4 - …")`: a new copy's report holds the exchange until accepted; a copy is removed after being told what that can't take back; the other copy accepts the removal and is offered a passphrase change | none | US4-1 to 3: Rust and Vitest |
| US5 move | the US1 file, `describe("042 US5 - …")`: a third configuration directory is refused the copy, moves it and opens it; the other copy accepts the move | none | US5-1 to 3: Rust and Vitest; the journey also sees the moved copy's strip say it is waiting until the accept (US5-3) |
| US6 unlink and problems | the US1 file, `describe("042 US6 - …")`: unlink refused without the folder; unlink sending first, then the last copy's unlink leaving no file | none | US6-1 to 3: Rust and Vitest |
| US7 compare with another copy | in the US1 file: two copies made to differ, compared, chosen, applied, a new linked copy made | the screenshot walk gains the five steps; the scratch copy is gone after the dialog closes | US7-1 to 6: Rust (the core's `compare_copy`, `apply_copy`, the passphrase, the own file refused, the scratch copy) and Vitest (the steps, the text length) |

One E2E file, `linked-copies.e2e.ts`, whose setup (the seeded folder and two configuration directories) is its own; a second installation is a second launch with its own configuration directory, since the harness runs one app at a time (research §14). Security properties (no changes file outlives its use, the summary never on disk or in the log, the folder never named by the page) are tested where they are enforced, in Rust.

## Project Structure

### Documentation (this feature)

```text
specs/042-linked-copies-desktop/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md  tasks.md
├── contracts/tauri-commands.md
└── checklists/requirements.md
```

### Source Code (repository root)

```text
src-tauri/
├── core/src/commands/linked_copies.rs   # new: ops: state, the cycle, settle, answer, remove, unlink, move
├── core/src/session/exchange.rs         # new: the quiet clock, the folder listing, the in-memory state
├── core/src/session/lifecycle.rs        # the write before a close and a lock
├── core/src/session/mod.rs              # Session::write notes a save
├── core/src/session/operations.rs, core/src/models/database.rs   # OperationKind::Exchange, ChooserNotice::ChangesNotSent
├── core/src/services/machine_settings.rs # RecentEntry.exchange_folder
├── src/commands/linked_copies.rs, src/commands_list.rs, src/main.rs, permissions/ (generated)
├── examples/human_seed.rs, examples/support/linked_collection.rs # the recent entry with its folder, an elsewhere copy
└── tests/linked_copies_desktop_test.rs, log_contents_test.rs

src/
├── features/linked-copies/              # new: StatusStrip, LinkedCopiesDialog (with Unlink), SettleConflictsDialog,
│                                        #   ChangesSummaryDialog, NoticesDialog, MakeLinkedCopyForm,
│                                        #   MoveHereDialog, CompareOtherCopyDialog, linkedCopiesService.ts
├── features/app/AppShell.tsx            # the strip under the header; the form-open hook
├── features/databases/                  # DatabaseMenu (Linked copies…), DatabaseChooser (Move this copy here…)
└── features/*/                          # the form-open hook in each dialog that saves records
e2e/specs/linked-copies.e2e.ts, e2e/screenshots/screens.e2e.ts
docs/attack-surface.md, docs/architecture/*.md, docs/development/human-testing.md
```

**Structure Decision**: the logic is in the core crate's `ops` and a session module, like every other command area; the app crate holds only the thin commands. The screens are a new feature folder, with the strip mounted once in the shell.

## Close-out (at pull request time)

- **#442**: the PR closes it. Check it is still open first.
- **#432**: closed by #441; do not comment on it. The core changes of Clarifications 1 and 2 are approved; the amendment notes go beside 041's FR-017 and FR-021, and no comment is posted on #432.
- Update the issue's comment with the final spec's decisions when the PR opens.

## Complexity Tracking

No violation to justify.
