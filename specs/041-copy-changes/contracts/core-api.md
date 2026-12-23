# Contract: the core's linked-copies API

041 added **no Tauri commands** (spec: "no screens and no Tauri commands"). What it added to the core crate is the `services::link` module, which a desktop half calls ([042's contracts](../../042-linked-copies-desktop/contracts/tauri-commands.md) are the commands built over it), and changes to three existing places. This records the shape of each; what each does is stated in [spec.md](../spec.md), cited by requirement, and is not repeated here. Error codes and when each is raised are in [data-model.md](../data-model.md#errors).

Every function takes the open collection's `&Connection`. `folder` is the exchange folder. Every one returns `Result<_, CommandError>`.

## `services::link` (`src-tauri/core/src/services/link/mod.rs`)

| Function | Does | Spec |
|---|---|---|
| `make_copy(conn, machine, passphrase, destination, folder, this_name, new_name) -> copy id` | Makes a linked copy at `destination`, turning the link on if it is off | FR-002, FR-003 |
| `move_here(path, passphrase, machine)` | Takes a linked copy to this installation with its unsent changes; no connection, the file is not open | FR-007 |
| `write(conn, folder) -> Vec<PathBuf>` | Writes this copy's next changes file and the key supplements due, and deletes what every copy has had; returns the new files | FR-012 to FR-015, FR-040 |
| `compare(conn, folder) -> Comparison` | Lists what the waiting files say against what is here, and keeps what they tell of the copies | FR-016 to FR-019 |
| `trial(conn, folder, choices)` | Applies the choices and rolls everything back, to report what the save rules would refuse | FR-020 |
| `apply(conn, folder, choices)` | Applies every ready file in one transaction through the app's save rules; a refusal saves nothing and leaves the files | FR-021 |
| `give_up(conn, copy_id, number)` | Gives up on a file that is gone for good, so what follows it can apply | FR-023 |
| `answer(conn, folder, notice_id, answer)` | Answers a notice (`Answer::Accept`, `Answer::Remove` or `Answer::RemoveWithMaker`) | FR-030, FR-036, FR-039 |
| `remove_copy(conn, folder, copy_id)` | Removes a copy that is lost or no longer trusted | FR-029 to FR-031 |
| `unlink(conn, folder)` | Stops this copy's linking; its waiting files stay for the others, with a last one saying it has left | FR-025, FR-026 |
| `compare_copy(conn, other_path, passphrase)` and `apply_copy(conn, other_path, passphrase, choices)` | Whole-copy fallback: compare with, and take from, another copy's collection file | FR-024 |
| `own_copy(conn) -> Option<String>` | This copy's identifier, or `None` when the collection isn't linked | |
| `copies(conn)`, `notices(conn)` | The linked copies, and what other copies did with whether each waits for an answer | FR-035, FR-036 |
| `finished_names(folder)`, `parse_file_name(name)` | The finished changes files in a folder, and the copy and number a finished name says | FR-012 |

_Amended 2026-12-23: the desktop calls `trial` only after `apply` is refused, and in `settle_conflicts` when the list is out of date ([issue #448](https://github.com/exodious/HoploDex/issues/448))._

The types a caller meets: `Status` (`Change` or `Conflict`), `Choice` (`Mine` or `Theirs`), `Change`, `Comparison { changes, held, refused, problems }`, `WaitReason`, `RefusalReason` (`Damaged`, `Signature`, `OtherLink`, `Newer`), `Problem`, `Notice`, `NoticeKind`, `Answer`, `CopyState`, `LinkedCopy`. A `choices` map is keyed by a change's `key`; a conflict with no choice in `apply` or `trial` is `LINK_CHOICE_NEEDED` or, in a trial, keeps what is here (FR-020).

## What 041 changed in existing places

| Place | Change | Spec |
|---|---|---|
| Migration `0015_linked_copies.sql` | Seven link tables, empty until a collection is linked; recording is by temporary triggers created each time a linked collection is opened (`link/record.rs`) | FR-001, FR-009; [data-model.md](../data-model.md#migration-0015_linked_copiessql) |
| Opening a database (`db/mod.rs`, `session/lifecycle.rs`) | A linked copy opens only on its own installation: otherwise `DATABASE_LINKED_ELSEWHERE`, with no "take over"; other failures of a linked copy's part of opening are `OpenError::LinkedCopy`, a damaged link `OpenError::Damaged` | FR-006, FR-027 |
| Whole-database restore (`commands/backups.rs`) | A linked collection is not replaced by a backup, nor is a linked backup restored whole: `LINK_RESTORE_REFUSED` before anything is replaced; records still restore from it | FR-041 |
| Upgrade (`db/upgrade.rs`, `session/upgrade.rs`) | A linked backup opened directly is unlinked in the upgrade's transaction, and recording starts after an upgrade as after an open | FR-006, FR-009 |

_Amended 2026-12-19 by [spec 003](../../003-database-protection-management/spec.md), which carries the matching notes for opening and restoring ("Amended by spec 041"); those notes stay._

## What later specs added to this API

_Amended by [spec 042](../../042-linked-copies-desktop/spec.md): four small, additive changes, each approved by the owner._

- `Change` gains a record `label` and, for a conflict, both values as text (`mine`, `theirs`); a refused save's `CommandError.details` gains `{ key }` (042 FR-008, FR-009).
- `compare_open(conn, other)` and `apply_open(conn, other, choices)`: `compare_copy` and `apply_copy` over a collection already open on `other`, so a caller can keep it between listing the differences and applying the choices (042 FR-025).
- `link::watching`, `Watch` and `Seen`: a caller's cycle runs its scans watched, so they stop when asked, read a bounded number of files, open no file of a writer they don't know, and read no file twice while the app runs (042 FR-027). Outside a watch every scan behaves as before. Every scan, watched or not, reads at most 1,000 files or 64 MiB of headers and lists at most 100,000 names; `Problem::TooMany` says the folder holds more than that, `LINK_TOO_MANY_FILES` is what `write` (and so make, unlink and answer) returns rather than tidy, re-key or prune from a listing cut short, and `LINK_CANCELED` is what a stopped scan returns.

_Amended by [spec 042](../../042-linked-copies-desktop/spec.md): `apply` returns the keys it held back; `apply_unless` also asks a veto just before the commit; every refused save names a key; removing a copy, unlinking (`write_before_unlink`) and accepting a removal go ahead over the scan limit by names only; exchange-folder I/O is given up on when the folder doesn't answer; `move_unconfirmed` says whether a linked copy has yet to confirm this copy's move (042 FR-007, FR-009, FR-011, FR-027, US5-3)._

_Amended 2026-12-19: what a watched scan has read is kept while the collection stays open, not while the app runs; a lock or a close starts empty (042 FR-027)._
