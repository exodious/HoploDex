# Data model: linked copies

The bytes of a changes file and what each table holds, in a collection and in a
file, are set out in [spec.md](./spec.md#changes-file-layout). This file records
what was settled while building that the spec leaves open.

## Migration `0015_linked_copies.sql`

Seven tables, all empty until a collection is linked: `link_change` (`WITHOUT
ROWID`, one row per changed thing and field group), `link_applied`, `link_copy`,
`link_notice`, `link_fingerprint`, `link_self`, `link_file`. The schema has no
trigger that writes them. Recording uses temporary triggers that
`services/link/record.rs` creates each time a linked collection is opened.

## Choices made in building

- **`link_file` holds two things beside waiting files' keys.** Its row
  `(writer = this copy, number = 0)` keeps the receiving key just replaced, until
  every copy has applied a file that carried the new one. Its rows with another
  copy as `writer` are files applied here and not yet confirmed to their writer.
- **A main photo travels as `link_change.ref`.** `thumbnail_photo_id` is a row
  number, so a file carries it as `NULL`.
- **Files of different writers that don't wait for one another** are applied in
  order of the files' modification times.
- **A notice is passed on once**, and not at all when another copy's waiting file
  already carries it. `link_notice.answer` ends in ` sent:<number>` once passed
  on.
- **The last file of a leaving copy carries no records** (FR-025), so what it had
  not yet written is not sent. A screen that wants it sent writes first, then
  unlinks.
- **A signature is checked with the keys the writer has now.** A key a move
  replaced is taken only for a file beside a later one that carries that move and
  is signed with the new keys, and for the notices in the writer's own file. A
  new copy writes nothing with its first keys, so they are never taken once
  replaced.
- **A waiting file's key is kept until the file is deleted**, whatever folder a
  write is given.
- **Every write finishes a removal's re-issue** that an unavailable folder or a
  full disk stopped.
- **A pointer is never emptied without a choice.** A change that would point
  at a new thing not taken is not taken either: what is here stays and is sent
  back. Something new that pointed there arrives without it. A location, mount
  host or
  policy that the waiting files point at and that is not here, or that they also
  delete, is listed as a conflict. Left deleted, the pointing field group is
  marked here, so the others get the empty value. A file holds a mounted item's
  whole chain of hosts, so one brought back keeps its own mount. A main photo
  that isn't here and isn't taken leaves the one here, which is sent back.
- **A disposal never takes a mount off unasked.** It is a conflict when a mount
  made here on the disposed record, or of it, is one its writer hasn't seen.
- **Choosing to delete a policy over newly scheduled records unschedules them.**
  Choosing to keep a deleted thing also sends what points at it again; a copy
  that chose nothing sends only what belongs to it.
- **Applying saves in an order the save rules allow.** Deleted policies go
  first; a location name, nickname or serial number being given up is set aside
  before any save; a refused save is tried again while any other goes through; records
  being remounted all come off before any goes on.
- **A copy's own mark is kept while a waiting file hasn't seen it**, whether
  that file's writer is linked or has left, so the change is listed as a
  conflict (041 FR-017, FR-026). Otherwise it goes once every other linked copy
  has confirmed it.
- **A copy is made only when nothing waits to be applied** (041 FR-003): no
  ready file with changes, and no held file past what is applied of its writer.
  A verified file in a newer database layout counts, with a message to update
  the app; a refused file doesn't, so a planted one can't stop copies being made.
  A new copy gets none of its maker's marks, so it couldn't tell such a change
  from one over its own values.
- **A copy with no other linked copy drops its unsent marks when it makes one.**
  The new copy starts with those values.
- **A new copy keeps the moves its maker accepted**, so what was signed before
  one still verifies.
- **Moves accepted out of order** never take a copy's keys back: the listed keys
  only follow accepted moves forward.
- **A new copy or an unlinking that fails is taken back.** A new copy the others
  were already told of is removed instead.
- **Working databases** are built beside the collection as
  `.link-<database id>-<16 hex>.hoplodex` and securely deleted after use. The
  next write or unlinking deletes any a stopped process left.
- **Waiting files' databases are opened as needed** and at most 16 are held
  open at once, however many files wait.
- **A failure on this computer is not damage.** A full or unwritable disk stops
  the read with an error, so no file is applied without the others. A database
  layout from a newer HoploDex is refused as newer; damaged means a hash that
  doesn't match or content that can't be read.
- **A trial run keeps what is here for a conflict with no choice**, so it can run
  before every conflict is answered.
  _Amended 2026-12-23: it runs after a refused apply, not before every apply ([issue #448](https://github.com/exodious/HoploDex/issues/448))._

## Limit

A file's header is read before its signature can be checked, so one over
**16 MiB** is refused as damaged without being read (the owner's decision,
2026-12-13). A header is a few kilobytes with ten copies; only a key supplement
naming about 139,000 waiting files would reach it.

_Amended 2026-12-17: a header also carries at most **64** key replacements (the owner's decision). More is refused as damaged before any signature is checked, so a planted header can't make a reader verify thousands of them; each distinct replacement is verified once in a read. The writer refuses (`LINK_TOO_MANY_KEY_CHANGES`, no number taken) rather than write a file the cap would make unreadable. A copy reaches 64 only by moving or opening that many times before every other copy has confirmed._

## Numbering check

`Problem::Numbering` (FR-023) is raised for a file that repeats an applied number
under another id, or skips past one. A copy put back from an old backup moves
its next number past what the others' waiting files say they applied, so it is
reported and what it saves still arrives. When no such file is in the folder, an
older number is not told apart from a file already applied; the fingerprint check
(FR-022) then reports the mismatch, and the whole-copy compare (FR-024) recovers.

## Errors

| Code | When |
|---|---|
| `DATABASE_LINKED_ELSEWHERE` | opening a linked copy of another installation |
| `LINK_RESTORE_REFUSED` | a whole-database restore over a linked collection, or of a linked backup (before anything is replaced) |
| `LINK_NOT_LINKED` | the collection has no linked copies |
| `LINK_NOTICE_UNANSWERED` | a report waits for an answer |
| `LINK_CHOICE_NEEDED` | a conflict has no choice |
| `LINK_TAMPERING` | accepting keys that were replaced twice |
| `LINK_CHANGES_WAITING` | making a copy while another copy's changes wait to be applied, or a verified file waits for an update of the app |
| `LINK_TOO_MANY_KEY_CHANGES` | writing while more than 64 of this copy's key replacements wait to be confirmed by the others |
| `LINK_COPY_EXISTS` | a file is already where the new copy would go |
| `LINK_COPY_UNREADABLE` | the other copy's file can't be opened |
| `LINK_FOLDER_UNAVAILABLE` | the exchange folder can't be read or written |
| `LINK_DAMAGED` | something the link holds can't be read |

## Performance at 10,000 items

Measured in the Linux dev container, release build
(`exchanging_stays_within_the_budgets_at_10k_records`):

| Step | Time |
|---|---|
| Bulk edit of 5,000 records while linked | 0.58 s |
| Writing 100 changed records | 0.20 s |
| Comparing | 0.09 s |
| Applying (trial run) | 0.38 s |
| Fingerprinting | 0.20 s |

Applying 10,000 changed records at once takes about 19 s, about 6 s of it
recording; it is long-running work like an import, so a screen shows progress. A
bulk edit of all 10,000 records takes about 1.0 s on this data with or without
linking.

_Amended 2026-12-19: there is no progress screen yet; [issue #448](https://github.com/exodious/HoploDex/issues/448) tracks that and the speed._

_Amended 2026-12-23: the desktop's whole exchange for 10,000 changed records (one field each) now takes about 10 s (from about 56 s), and for 1,000 about 2 s (release build, Linux test VM; [issue #448](https://github.com/exodious/HoploDex/issues/448)). There is still no progress screen._
