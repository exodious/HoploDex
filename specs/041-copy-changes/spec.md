# Feature Specification: Keep two linked copies of a collection in step (core)

**Created**: 2026-12-12

**Status**: Approved on 2026-12-12

**Input**: GitHub issue #432. The issue is reproduced under [Source Request](#source-request) and the owner's decisions under [Decisions](#decisions), so this spec stands on its own.

## What changes

A collection can then be used on more than one computer in two ways:

- **As today** (unlinked): one database file, with the open marker and the choice to open it anyway. Unchanged.
- **Linked:** each installation has its own copy, and they exchange changes files. Nobody opens the database over the network or a slow connection; only the changes travel.

This is the core (`src-tauri/core`) half, with no screens and no Tauri commands:

1. **A migration** adding the link and change tables.
2. **Linking:** make a linked copy, move one to a new installation, unlink, remove a copy that is lost or no longer trusted. Opening refuses a linked copy that belongs elsewhere.
3. **Exchanging:** write this copy's next changes file, compare the waiting files of the other copies with this one, apply them, and report when copies no longer match.

## Why

Someone works on their collection in two places, for example on two computers. Today they either share one file, which every computer has to reach and only one can use at a time, or copy it about and lose whatever the other copy changed. Linked copies can each be edited at any time, pass their changes to each other, and ask only about real conflicts.

## Linking and the first round

- **FR-001** A new migration step (`0015`) adds the link tables listed under Changes file layout. **Every collection gets them** when upgraded (a database with a different set of tables is refused), and they stay empty unless it is linked. The schema holds no triggers that write to them.
- **FR-002** **First round, from an existing collection:** making a linked copy gives the collection an identity and keys, then writes a copy of the whole collection with an identity of its own and the same passphrase. Both start identical, so nothing from before the link needs tracking. You move the new copy where you want it, and each copy exchanges files through a folder both can reach (a removable drive, a shared folder); the caller gives the core that folder each time.
- **FR-003** **Any number of copies.** Any linked copy can make another. Making one first writes a changes file naming it, so every other copy is told of the new one (FR-035) and knows to wait for it too. **A copy is made only once the waiting changes are applied here:** while a changes file from another copy, linked or left, has changes not yet applied, or is held because it can't be read yet, making one refuses with `LINK_CHANGES_WAITING`, before anything is changed or written, since the new copy would take those changes without asking about the edits it got from here. A file given up on (FR-023), one with nothing to apply and one that is refused (bad signature, damaged) don't stand in the way. A file whose signature verifies but whose database a newer HoploDex laid out does, and the message says to update the app; one in a newer file format can't be verified, so it doesn't.
- **FR-004** Only the core's linking makes a linked copy. A file duplicated in a file manager, or a backup file copied over a linked copy, repeats an identity: another installation is refused it (FR-006), and the number check (FR-023) catches it. HoploDex's own restore refuses to do it (FR-041).

## One copy, one installation

- **FR-005** Each linked copy **belongs to one installation**, known by the random identifier HoploDex already keeps in its settings for each computer account (the open marker uses it too). The link stores that identifier and **no computer name**; changes files and new copies carry no computer name either. The copy that turns linking on belongs to that installation. A new copy belongs to the first installation that opens it and holds no other copy of the link, so never the one that made it.
- **FR-006** **Opening a linked copy from any other installation is refused**, before anything is written and with no "open anyway". The message says to make a linked copy for that computer instead. So linked installations never share one database file, even on storage both can reach. Unlinked collections open as they do today.
- **FR-007** A reinstall usually keeps the identifier. A new or wiped computer has a new one: the copy moves there only by a deliberate step, never just by opening it (decision 6).
- **FR-008** Reading another copy's file is not opening it: restore, import and the whole-copy compare work as before. A backup opened as a collection of its own is not linked, so it opens anywhere.
- **FR-041** **A linked collection is never replaced by a whole backup, and a linked backup never replaces a database.** Restoring and checking a backup refuse with `LINK_RESTORE_REFUSED`, before anything is replaced or closed, when the database to be replaced or the backup has linked copies: old link state would undo a removal, a move or new keys. When the database to be replaced can't be read with the backup's passphrase (damaged or missing), the backup alone decides. Single records are still restored from any backup (031) and are recorded as this copy's changes, and the backup still opens on its own, unlinked (FR-008).

## What is recorded

- **FR-009** **Turning the link on is the consent: every linked copy records.** The core switches recording on (temporary triggers) each time it opens a linked collection, so every save by any path is recorded, the app's own editing included. **An unlinked collection never records, and no code path writes change rows for one.**
- **FR-010** The change table (`link_change`, in Changes file layout) holds one row per changed thing: which record, photo or document, which field group (restore's groups, 031 FR-010, and a few more), and which copy changed it in which of its files. It holds **no values, names or content**.
- **FR-011** A change applied from another copy keeps that copy's mark, so it is not sent back as new. A row is removed once every linked copy has confirmed the file that carried it, so the table holds only changes still on their way.

## Changes files

- **FR-012** Each file has **exactly one writer**, and its name says which copy wrote it and in what order:
  - **Finished name:** `<copy identity>-<number>.hoplodex-changes`. **Temporary name:** the same with `.tmp` added, `<copy identity>-<number>.hoplodex-changes.tmp`.
  - **Copy identity:** 128 random bits, written as 32 lowercase hexadecimal characters.
  - **Number:** plain decimal, no padding, starting at 1, one more for each file, never reused. It is a 64-bit integer as the database holds it (at most 9,223,372,036,854,775,807, 19 digits): at one file a second it lasts 292 billion years. Writing would be refused there, never wrapped.
  - **Characters:** only lowercase ASCII letters, digits, `-` and `.`, so a file system that ignores case (Windows, macOS) cannot merge two names.
  - **Length:** at most 69 characters finished and **73 temporary**, one byte each, against a file name limit of 255 bytes. In `C:\Users\<name>\Dropbox\HoploDex\` with a 20-character `<name>`, the longest full path is 120 characters, against Windows' 260 (259 usable); the folder's own path, with its final separator, may be up to 186.
  - **Writing:** the file is written under the temporary name **in the same folder** and then renamed. Its database is built beside the collection, so no other working file appears in the folder. **Readers take only finished names, ignoring everything else**, and **refuse a damaged or truncated file** (every page is checked before anything is read), so a half-written file is never used.
  - **Never in place, never again:** no file is ever changed after it is renamed, and its name is never reused. The number is taken before writing starts, once the folder has room for the file: a write refused for lack of room takes none, while a failure, a stop, a disk that fills or a crash after that uses it up; the writer securely deletes a leftover temporary file the next time it writes.
- **FR-013** A file is a signed header and an encrypted database, or for a key supplement the header alone. Changes file layout says what each holds.
- **FR-014** A file is written when asked and there is something to say: changes, notices or new keys not yet sent, or applied changes not yet confirmed. Otherwise nothing is written, so confirmations don't bounce back and forth. A file holding only confirmations asks for none of its own: it is confirmed along with whatever is sent next, so the last one stays in the folder until then.
- **FR-015** **Only its writer deletes a file, and only once every other linked copy has confirmed applying it.** One copy never removes a file another still needs. (The exceptions are a copy that has left or been removed, FR-026 and FR-029, a re-issued original, FR-031, and a key supplement, FR-040.)

- **FR-040** **New keys don't send content again.** When a copy is accepted (FR-036) or has handed over new keys (FR-038), each other copy writes **one small new numbered file, a key supplement**: a signed header only, naming its waiting files and carrying each one's own file key, locked to the new keys. The files are untouched, so photos are not uploaded again. A supplement holds no changes: it needs no confirmation, is never named as a predecessor (FR-016), and its writer securely deletes it with the last file it names. A writer keeps each waiting file's key until it deletes the file. For the waiting files of a copy that has left (FR-026), a remaining copy writes the supplement, since it holds those keys too. A supplement in the folder counts as already written only if a linked copy signed it and it has its own name, so a file planted there can't stand for one.

## Changes file layout

Everything about a file, in the order a reader meets it. All numbers are unsigned and big-endian, identifiers are 16 random bytes, and times are the writer's clock in seconds since 1970 (UTC).

**Signed:** every byte before the database, by the writer; the database is covered through its hash in the header. **Encrypted:** the database, and nothing else. So anyone who reaches the folder can see the link's and copies' identifiers, public keys, file numbers, how many copies there are, when keys changed and each file's size, but no name, record or count of records.

### The bytes on disk

```text
preamble (14 bytes) | header (header length) | signature (64) | database (database length)
\__________________ signed ________________/                  \_ encrypted, hash signed _/
```

**Preamble**

| Field | Type, size | Purpose |
|---|---|---|
| magic | ASCII `HOPLOCHG`, 8 | says what the file is |
| format version | number, 2 | `1`; a higher one is refused |
| header length | number, 4 | bytes of header that follow |

_Amended 2026-12-13: a header over 16 MiB is refused as damaged before it is read (the owner's decision; [data-model.md](./data-model.md#limit))._

**Header, fixed part**

| Field | Type, size | Purpose |
|---|---|---|
| kind | number, 1 | `0` changes file, `1` key supplement |
| link | identifier, 16 | the same in every copy of this link |
| writer | identifier, 16 | the copy that wrote it; as in the file name |
| file id | identifier, 16 | random per file, so a repeated number shows (FR-023) |
| number | number, 8 | as in the file name (FR-012) |
| previous number | number, 8 | the writer's last file in sequence (FR-016); `0` for none |
| previous file id | identifier, 16 | that file's id; zeros for none |
| re-issues | number, 8 | `N` when this re-issues the writer's file `N` (FR-031), else `0` |

**Header, key replacements** (FR-038): a count (4), then that many of these, oldest first. A writer that has replaced its keys puts them in **every** file until each other copy has applied a file that carried them.

_Amended 2026-12-17: a header carries at most **64** key replacements; more is refused as damaged before any signature is checked, and a copy with more than 64 waiting to be confirmed writes nothing and says `LINK_TOO_MANY_KEY_CHANGES` (the owner's decision; [data-model.md](./data-model.md#limit))._

| Field | Type, size | Purpose |
|---|---|---|
| reason | number, 1 | `1` first opening, `2` move |
| time | number, 8 | when the writer says it did it |
| old signing key, old receiving key | Ed25519 and X25519 public keys, 32 + 32 | the keys being replaced |
| new signing key, new receiving key | same, 32 + 32 | the keys that replace them |
| old signature | Ed25519, 64 | by the old signing key |
| new signature | Ed25519, 64 | by the new signing key |

Both signatures cover `HoploDex key replacement v1`, the link, the writer and the six fields above them.

**Header, rest, for a changes file** (kind `0`)

| Field | Type, size | Purpose |
|---|---|---|
| database length | number, 8 | must be exactly what follows the signature |
| database hash | SHA-256, 32 | lets the signature cover the database |
| recipient count | number, 4 | how many of the next four fields follow |
| recipient | identifier, 16 | a copy that may open the file |
| recipient key | X25519 public key, 32 | the key used, so a copy sees if it isn't its own (FR-039) |
| encapsulated key | HPKE, 32 | needed to unlock |
| locked file key | HPKE ciphertext, 48 | the database's 32-byte key and its 16-byte tag |

**Header, rest, for a key supplement** (kind `1`, FR-040)

| Field | Type, size | Purpose |
|---|---|---|
| recipient, recipient key | identifier 16, public key 32 | the one copy with new keys |
| entry count | number, 4 | how many of the next five fields follow |
| file writer | identifier, 16 | whose waiting file it opens |
| file number, file id | number 8, identifier 16 | which one |
| encapsulated key, locked file key | 32, 48 | that file's key, locked to the recipient |

A file key is locked with HPKE (RFC 9180: X25519, HKDF-SHA256, ChaCha20-Poly1305), bound to `HoploDex file key v1`, the link, and the writer, number and id of the file it opens, so it cannot be moved to another.

**Signature:** Ed25519, 64 bytes, by the writer's signing key over the preamble and header.

**Database** (changes file only): an ordinary HoploDex database in SQLCipher, with the app's usual page settings, keyed with the 32 random bytes made for this file alone (no passphrase).

### Inside the encrypted database

The same schema as any collection, so the schema check passes. **The ordinary tables carry current values:**

| Table | Rows in a changes file |
|---|---|
| `firearms`, `accessories`, `insurance_policies`, `storage_locations` | each added or changed record, whole; and the unchanged policies, locations and mount hosts those point to |
| `insurance_policy_storage_locations`, `mounts`, `disposition_history` | those of the records above |
| `photos`, `document_attachments` | added ones only, with image, thumbnail or content |
| fixed lists, `collection_settings`, `app_state`, `pending_changes` | as in any new database; never read |

A deleted thing has no row here, only its change row.

**The link tables** are the new ones (migration 0015), in every database. This is what each holds in a changes file:

| Table and columns | In a collection | In a changes file |
|---|---|---|
| `link_change`: `kind`, `uid`, `field_group`, `copy_id`, `number`, `ref` | changes still on their way (FR-011) | **the change rows** |
| `link_applied`: `copy_id`, `number`, `file_id` | the last file applied from each other copy | **the writer's confirmation** |
| `link_copy`: `copy_id`, `name`, `made_by`, `made_at`, `first_opened_at`, `moved_at`, `sign_public`, `receive_public`, `installation_id`, `state`, `confirmed_number`, `heard_at` | **the list of copies** | all but `confirmed_number` and `heard_at` |
| `link_notice`: `id`, `kind`, `about_copy`, `by_copy`, `at`, `name`, `old_sign_public`, `old_receive_public`, `sign_public`, `receive_public`, `old_signature`, `signature`, `received_at`, `answer` | **notices** and this copy's answers | the notices passed on; no `received_at` or `answer` |
| `link_fingerprint`: `sha256` | empty | **the writer's collection fingerprint** |
| `link_self`: `link_id`, `copy_id`, `sign_secret`, `receive_secret`, `next_number`, `last_number`, `last_file_id` | this copy's identity and private keys | **empty: private keys never leave** |
| `link_file`: `writer`, `number`, `file_id`, `file_key`, `reissues` | keys of waiting files | **empty** |

| Column | Holds |
|---|---|
| `kind` (of a change) | `firearm`, `accessory`, `policy`, `location`, `photo`, `document` |
| `uid` | the permanent hidden identifier of the record, photo or document |
| `field_group` | one of restore's groups; `storageLocation`, `mount`, `coverage`, `dispositionHistory`, `mainPhoto`; a location's `name` or `notes`; or `added`, `deleted` |
| `copy_id`, `number` | who changed it and in which of its files; no number until first sent |
| `ref` | for `mainPhoto` in a file, the chosen photo's `uid` |
| `state` (of a copy) | `linked`, `left`, `removed` |
| `kind` (of a notice) | `made`, `opened`, `moved`, `removed`, `left` |

Keys are stored as 32 bytes, signatures as 64, identifiers as 32 hex characters and times as the app's other times. A notice is signed by `by_copy` over `HoploDex link notice v1`, the link, kind, both copies, time, name and keys; `opened` and `moved` carry the replacement's two signatures instead. Two replacements of the same old keys are the tampering of FR-039.

The fingerprint is a SHA-256 over every exchanged value, in order of kind and identifier, and the content of every photo and document. Row numbers, photo order and created and updated times are left out, so two copies can list photos added on both in a different order.

_Amended 2026-12-30: a photo's and document's content goes in as its saved SHA-256, each copy's own, and a file written without such hashes isn't compared ([issue #451](https://github.com/exodious/HoploDex/issues/451)); see [database](../../docs/architecture/database.md)._

### The four variants

| | Changes file | Carrying new keys (FR-038) | Re-issue of `N` (FR-031) | Key supplement (FR-040) |
|---|---|---|---|---|
| kind | 0 | 0 (a supplement can carry them too) | 0 | 1 |
| key replacements | 0 | 1 or more | whatever is pending | whatever is pending |
| previous file | last in sequence | last in sequence | the one `N` named | none |
| re-issues | 0 | 0 | `N` | 0 |
| recipients | every other current, accepted copy | the same | the same, without the removed copy | the copy with new keys |
| database | yes | yes, maybe with no changes | yes, what `N` held, under a new key | none |
| part of the writer's sequence | yes | yes | no: it stands in `N`'s place | no |
| deleted by its writer | once all others have applied it | the same | the same | with the last file it names |

### How a reader takes a file

1. The name is a finished name (FR-012); anything else is ignored.
2. Magic and version are right, the header fits inside the file, and its counts fill it exactly.
3. Any key replacement is checked with the old key this copy already holds.
4. The signature verifies with the key of the writer, a current copy this one has accepted. **Nothing below is opened before this.**
5. The database length and hash match what follows.
6. A recipient entry, or a supplement, unlocks the file key; without one the file waits.
7. The database opens, every page passes its check, and the schema is right. Then compare (FR-016).

_Amended 2026-12-30: the database check leaves out `cipher_integrity_check`, so that a lock stops it; the signed length and hash (5) cover every page, and every page read is authenticated ([commands and the session](../../docs/architecture/commands-and-session.md#a-lock-during-a-restore-a-move-here-an-exchange-or-a-comparison))._

## Compare and apply

- **FR-016** Compare reads **all waiting files from all other copies together**, so only each copy's latest word on a field group counts. A file is read only after the files its writer had itself applied. Each file also names the last one in its writer's sequence before it (re-issues and supplements aren't part of the sequence): until that one has arrived, it and that copy's later files wait (the folder may still be filling). A number used up by a failed write is never waited for, and a file not locked to this copy waits for a key supplement (FR-040).
- **FR-017** For each changed field group:

| Incoming change | Result |
|---|---|
| its writer had seen this copy's latest change to the group, or this copy made none | **change**: applies cleanly |
| neither had seen the other's, same value | nothing to choose |
| neither had seen the other's, different values | **conflict** |

  _Amended by [spec 042](../042-linked-copies-desktop/spec.md): a listed change also carries the record's label and, for a conflict, both values as text, so the screens can show them._
  _Amended 2026-12-21: the label ends with the record's serial number, and added and deleted things, storage locations, coverage, mounts, main photos and disposition histories have words too, so a delete conflict also gathers what the deleting copy hasn't seen ([issue #453](https://github.com/exodious/HoploDex/issues/453))._
  _Amended 2026-12-19: a copy with no other linked copy drops its unsent marks when it makes one; the new copy starts with those values._

- **FR-018** An **added** record is listed as new. A **deleted** record is listed as a delete, or as a conflict (delete or keep) if it was changed here unseen, including a photo or document added. A record **changed there but deleted here** is a conflict (bring back or stay deleted).
  _Amended 2026-12-19: disposing of a record is also a conflict when a mount made here, on it or of it, is one the other copy has not seen; a disposal never takes such a mount off unasked._

  _Amended 2026-12-13: a delete of a location, a mount host or an insurance policy is also a conflict (delete or keep) when this copy has newly pointed something at it that the other copy has not seen: a firearm or accessory moved into the location (or a policy set to apply there), an accessory or firearm mounted on the host, a firearm or accessory scheduled on the policy. The same holds the other way round: what another copy points at a location, mount host or insurance policy deleted here is a conflict (bring back or stay deleted), and so is another copy's delete of one that the files being applied point something at. Staying deleted sends the emptied link to the other copies._
- **FR-019** Each listed item is **take theirs** or **keep mine**, and every conflict needs a choice. "Keep mine" is itself a change that goes to the other copies, so the copies stay the same. When a deleted record is brought back, the copy that still has it sends its photos and documents in its next file.
  _Amended 2026-12-19: a change that would point at something new that is not taken (a declined mount host, location, policy or main photo) is not taken either: the current value stays and is sent back._
- **FR-020** A trial run applies the choices and rolls everything back, to report what the save rules would refuse (for example the same make, model and serial number added on both).
  _Amended 2026-12-23: the trial run no longer runs before every apply. The desktop applies first and runs it only when the apply is refused, to list what was refused; *Settle conflicts* also still runs it when a change is new or newer than listed ([issue #448](https://github.com/exodious/HoploDex/issues/448))._
- **FR-021** Apply saves through the app's normal save rules, in one transaction, all waiting files or none. **A file is never applied twice**, nor is its re-issue (FR-031). A refusal or a stop saves nothing and leaves the files. A damaged or truncated file, one not signed by a current copy of this link, or one from a newer HoploDex is refused with nothing changed; an older one is read through a temporary copy.
  _Amended by [spec 042](../042-linked-copies-desktop/spec.md): a save a refusal stops also names the item's key in the error's details (`key`, or `keys` for a group), so the desktop can show it as a conflict row._
  _Amended by [spec 042](../042-linked-copies-desktop/spec.md): every refused save names a key, deletes, mounts and attachments included; an apply can be turned down just before it commits and returns the keys it held back (042 FR-007, FR-009, FR-010)._
  _Amended 2026-12-19: applying a very large change set (about 19 s for 10,000 changed records) is accepted as long-running work. There is no progress screen yet; [issue #448](https://github.com/exodious/HoploDex/issues/448) tracks that and the speed._

## Settling on either copy

Both copies change a record's notes. Each sees the conflict when it reads the other's file, and either can settle it. The choice goes out in that copy's next file, **marked as made after seeing both**, so the other copies take it without asking again. If two copies settle it differently before seeing each other's choice, that is a new conflict (decision 3).

## When copies no longer match

- **FR-022** When two copies have applied all of each other's changes and neither has any unsent, their fingerprints must be equal; compare reports it if not.
- **FR-023** It also reports a copy whose numbering went backwards or repeated (an old backup put back, a file-manager copy in use), and lets the caller give up on a file that is gone for good.
- **FR-024** **Whole-copy fallback:** compare the other copy's collection file with the one you keep, as restore compares a backup (plus storage location), apply your choices, then make a new linked copy from the result and retire the other. Nothing is deleted on its own: a record only the kept copy has stays.
  _Amended by [spec 042](../042-linked-copies-desktop/spec.md): `compare_copy` and `apply_copy` are also offered split at an open connection (`compare_open`, `apply_open`), so a caller can keep the other copy open between listing and applying; their behavior is unchanged._

## Unlinking

- **FR-025** **Unlinking a copy** stops its recording, writes a last file saying it has left (no records), and clears its link tables and keys. Its unconfirmed files stay, so the others can still apply them. If it is the last linked copy, every file of the link in the folder is securely deleted at once.
- **FR-026** **A copy that has left** is no longer waited for, and its waiting changes still apply. Since it can't delete its own files, the remaining copy that knows all have applied them securely deletes them.

## Keys, and removing a copy

- **FR-027** Each copy has **its own keys**, one to sign what it writes and one to receive. The others hold only the public halves: a new copy never receives its maker's private keys. A new linked copy gets first keys from the copy that makes it and replaces them when first opened, so its maker keeps nothing that can read or sign as it. A moved copy makes new keys too. FR-038 says how the others learn them.
- **FR-028** Each file's key is locked to every current copy this one has accepted (FR-036), and the file is signed by its writer. The signature is checked **before** the database is opened; in a file that hands over new keys, the replacement is checked first, with the key it replaces.
- **FR-029** **Removing a copy** (lost, taken, or its passphrase may be known) can be done from any other. Once a copy accepts the removal, it **locks nothing more to the removed copy and applies nothing that copy signed**, including files still waiting, which are securely deleted. To keep the waiting changes of a lost copy you still trust, apply them first.
- **FR-030** The removal travels in the remover's next file. Each other copy lists it and must answer **before it writes or applies anything else**: accept it, or remove the sender instead (the sender may be the one not to trust). The copies the removed one made are listed, to be removed with it if wanted; one that has not yet replaced its first keys is always removed with it, since the removed copy knows them.
- **FR-031** A removed copy already holds the keys of the files it could read, so **their content has to be sent again**. After a removal, each remaining copy writes, for each of its own waiting files that the removed one could read, a **new numbered file** under a new file key, marked in its signed header as **re-issuing file N**, and then securely deletes the original. A copy takes the pair like this:

  | This copy | What happens |
  |---|---|
  | has applied N | nothing to apply; the re-issue counts as applied and is confirmed |
  | has not applied N, and has the re-issue | applies the re-issue and never N, whether N is gone, still there or arrives later |
  | has N, and the re-issue hasn't arrived | N is an ordinary file from a current copy and may be applied; the re-issue then counts as applied |

  The re-issue takes N's place in its writer's order: it waits for what N waited for, and whatever waited for N is satisfied by it.

**What removal cannot take back.** Say it on the removing screen too.

- The removed computer keeps the collection as it was there, and whatever it could already read, including files then in the folder or copied from it.
- Until it is removed, it reads new files and writes changes like any linked copy. What you have already applied stays applied; restoring records from a backup is the way back (FR-041).
- A copy that has not yet received the removal still includes the removed one in what it writes.
- Its passphrase opens any database file or backup that uses the same one (decision 7).

## New and moved copies

A copy you don't know is lost or broken into could add another. So nothing joins unseen.

- **FR-035** **Every other copy is told** when a copy is made or moved. The core reports a notice: which copy was made or moved, **which copy did it** (a move is done by the moved copy itself), when that copy says it did, and when this copy first heard. The notice is signed by the copy that did it, however it arrives, so it can't be passed off as another's. A new copy's first opening is listed too and needs no answer of its own (FR-038).
  _Amended 2026-12-19: showing a new copy's first opening and each copy's state on the desktop screens is deferred ([issue #450](https://github.com/exodious/HoploDex/issues/450))._
- **FR-036** **Until a copy answers** such a notice, it locks nothing to the new copy (or the new keys), applies nothing signed by it, and, as with a removal (FR-030), writes and applies nothing else either. The answers: **accept**, **remove it**, or for a new copy **remove it and the copy that made it**. Each copy answers for itself; an acceptance never travels. On accepting, it writes a key supplement so the new or moved copy can read its waiting files (FR-040).
  _Amended 2026-12-19: in the core, the key supplement goes out at the next write after accepting; the desktop command runs that write at once after an answer, unless another notice still waits for an answer or the folder can't be reached._
- **FR-037** **Telling copies apart.** Each copy has **a name you give it**, when you turn linking on and when you make a copy. It travels only inside the encrypted files, never in a file name or the unencrypted header, and is never taken from the computer. The core reports the **list of linked copies**: name, who made it and when, when first opened, when last moved, and when this copy last heard from it.

- **FR-038** **Handing over new keys.** A copy replaces its keys at a new copy's first opening and at a move. Its files then carry a **key replacement** in the signed header, naming the old and new public keys, signed **with the old signing key and with the new one** (fields in Changes file layout). The others already trust the old one; for a new copy, from the maker's signed notice (FR-035). Each copy also passes replacements on with its list of copies (FR-013).
  - **A new copy's first opening is taken automatically** and listed: you already answered for that copy (FR-036).
  - **A move is asked about** (FR-036).
  - On taking new keys, a copy writes a key supplement for them (FR-040).
- **FR-039** **A set of keys is replaced once at most.** The maker knows a new copy's first keys, as would anyone who got the new copy's file and passphrase before it was opened, and could send a replacement before the real copy does. So each copy remembers replaced keys, and on seeing a **second, different replacement** of the same ones, however it arrives:
  - it refuses it and **holds that copy**: locks nothing to it, applies nothing it signed, and writes and applies nothing else until answered;
  - it reports **tampering**, and passes both replacements on in its next file, so every other copy reports it too;
  - the answers are **remove it**, or **remove it and its maker**. Neither set of keys can be kept, since which is real can't be told. Link that computer again; the whole-copy compare (FR-024) recovers what it hadn't sent.

  The copy left out reports it itself: a file in its name that it didn't write, or files from the others locked to keys under its name that aren't its own. **Limit:** a false replacement shows only when the real copy opens. Until then it reads and writes as that copy. A copy you have not opened yet, listed as opened, is the sign.

## Threat model and attack surface

**Someone who has one of your copies and its passphrase**

- **Can:** read the collection as it is there; read new files, if they reach the folder, and sign changes as that copy, which the others list like any change; remove your other copies (each is asked first, FR-030); make a copy or move this one (each is asked first, FR-036); and hand over new keys for a new copy they made or saw before it was first opened (FR-039). **Using the copy as itself raises no notice**, since nothing about the link changes. Only removing it stops that; a copy you believe is switched off but is still being heard from is the sign.
- **Cannot:** get anything further to a copy the others have not accepted, or have anything it signs applied; make a notice look as if another copy did it; or answer for your other copies. The name and date they give can be anything; who did it and when you first heard cannot be faked.

- **In scope:** a stolen copy adding or moving a copy unnoticed; whoever holds a new copy's first keys sending a false replacement; a removed copy reading later files or getting changes applied; anyone who can reach the folder but is not linked reading, writing, altering or cutting short a file.
- **Out of scope:** what a copy can do before its removal is accepted, a file crafted with a current copy's keys, a crafted database and an already compromised computer.
- **`docs/attack-surface.md`** gains: changes files as input, with a new parser for the header (only the header, with any key replacement, is read before the signature is checked), the private keys and waiting files' keys inside each linked database, the new cryptography libraries, removal, new-copy and moved-copy notices with the names other copies give (shown as plain text), and the installation check.

## Deleted is gone

- **FR-032** The change table holds no record text. Its rows go once confirmed, and unlinking clears them all; the space is overwritten and reclaimed as when a record is deleted.
- **FR-033** Changes files do hold record text, **including, until confirmed, that of records deleted since**, much as a backup does. Every deletion of a changes or temporary file is a secure delete (overwritten, flushed, blocks discarded where supported, then removed).
- **FR-034** What an apply deletes from a collection is wiped like any delete in the app.
- **How long:** a file sits until every other linked copy has applied it, so as long as one of them stays away (decision 4).
- **Tested by** searching decrypted databases for a marker, and by holding a changes file open across its deletion and reading back zeros.

As with every secure delete in HoploDex, this is best effort: SSDs, copy-on-write filesystems and folders mirrored by other programs can keep older blocks or versions.

## Decisions

The owner has settled these.

1. **No new limit.** Photos and documents already obey the app's per-file and per-record limits, and disk space is checked before writing. Files pile up while a copy is away.
2. **The change table notes which copy changed each field group and keeps no old values**, so no replaced or deleted text is kept.
3. **Two copies that settle the same conflict differently** before seeing each other's choice are **asked again**, showing what the other chose.
4. **No time limit** on files waiting to be confirmed; a screen can show their age and offer to remove an absent copy.
5. **Each copy has its own keys**, so a removed one is shut out. This adds two approved libraries:

   | Crate | Version | Used for | License | Maintainer |
   |---|---|---|---|---|
   | `ed25519-dalek` | 3.0.0 | signatures | BSD-3-Clause | the dalek-cryptography project (not RustCrypto) |
   | `hpke` | 0.15.2 | locking file keys to copies | MIT or Apache-2.0 | Michael Rosenberg |

   They add 26 crates, among them RustCrypto's `sha2`, which is also used directly for the database hash and the fingerprint. No version added has had an independent audit. With them, the dependency audit (with `cargo-deny`) passed on 2026-12-12, and the core built without its desktop features.
6. **A new or reinstalled computer** takes its copy by **a deliberate "move this copy here" step**, confirmed as no longer used elsewhere, which gives the copy new keys and keeps its unsent changes. It works when it is the only copy left. For a lost or taken computer, remove the copy instead.
7. After a removal, each copy that accepts it is **prompted, not forced, to change its passphrase**.
8. **Each other copy accepts a new or moved copy first** (FR-036).

## Acceptance criteria

- With two and with three linked copies, exchanging and applying until nothing waits leaves records, photos, documents, mounts, coverage, locations and disposition history the same in all.
- No change on any copy is overwritten without a choice, and a conflict settled on one copy is not asked again on the others unless they settled it too.
- An unlinked collection writes no change rows and no files, and opens, locks and offers "open anyway" as today.
- After a removal, the removed copy's keys open no file written by a copy that has accepted it, and no file signed with them is applied.
- A file not signed by a current copy is refused without its database being opened.
- A new or moved copy is reported on every other copy, with its name, the copy that did it and when, and nothing is locked to it or applied from it before that copy accepts.
- A file's bytes and tables are as Changes file layout says, and no private key is ever in one.
- No file is ever changed in place. Adding a copy or new keys sends no content again, and nothing re-issued after a removal is applied twice, in whichever order the pair arrives.
- The others learn a copy's new keys from its replacement, signed with the old and new keys; a second replacement of the same keys is never accepted and is reported on every copy.
- No installation opens another's linked copy, and no computer name is stored by the link or in a changes file.
- No file is deleted while a linked copy still needs it, applied twice, or read half-written.
- Every requirement above is covered by a test against real encrypted databases.
- The migration is covered by the release upgrade test, and the human-testing seed includes a linked collection with changes waiting.
- The core still builds and tests with `default-features = false`, with no platform-specific code.
- `docs/attack-surface.md` covers changes files as a new input and the keys, and these requirements are recorded under `specs/041-copy-changes/` so code can cite them.
- Performance at 10,000 items (saving while linked, writing, comparing, applying, fingerprinting) is measured against the constitution's budgets and noted in the PR.

## Out of scope

- Every screen: linking a copy, choosing the folder, settling conflicts, moving a copy, unlinking.
- Calling "write the next file" at lock or on a timer, and the timer's length (decided with that work).
- Moving a new copy, or the folder, between computers.
- Database settings (backups, locking, review intervals, photo storage choice): only records and what belongs to them are exchanged.
  _Amended by [spec 043](../043-lock-per-computer/spec.md): locking is no longer a database setting but a setting of each computer. It still isn't exchanged._
- Unsaved form edits.

## Source Request

Issue #432, "Keep two linked copies of a collection in step (core)", as written:

> Add a desktop feature for keeping two linked copies of a collection in step.
>
> Someone works on their encrypted collection in two places (on two computers, for example). Linked copies can each be edited and pass their changes to each other, without overwriting what was edited on the other.
>
> This issue covers the core half only, with no screens:
>
> - Make a linked copy of a collection, and move, unlink or remove copies (this needs a migration). Only linked copies record what they changed; an unlinked collection never does.
> - Each linked copy belongs to one installation and another installation is refused it, so linked installations never share one database file. Unlinked collections keep working as today.
> - Each copy writes encrypted changes files with its new, changed and deleted records, photos and documents. A file has one writer and is deleted only once every other copy has applied it.
> - Every other copy is told when a copy is made or moved, so nothing joins unseen.
> - Remove a copy you no longer trust: it can read nothing written afterwards, and nothing it writes is applied.
> - Compare the waiting changes with the current collection field group by field group, using the groups restore already uses, so a conflict is a choice per field group, settled on either copy.
> - Apply the choices through the normal save rules, and report when copies no longer match.
> - Text that was deleted is securely deleted from changes files once no copy needs them, and when a copy is unlinked.
>
> The screens are separate, later work.

The decisions recorded for it are under [Decisions](#decisions).
