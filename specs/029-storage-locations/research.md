# Research: Storage Locations, with Unscheduled Coverage per Location

All design builds on spec 026 (pull request #308) as it stood at `168d6e59`. If 026 changes before it merges, re-check §2 to §4 after the rebase.

## §1 Where a record's location is kept

**Decision**: `firearms` and `accessories` each get a nullable `storage_location_id`, and it always holds the record's **effective** location. For a mounted record it equals the host's. The backend keeps that true: whenever a record is mounted, and after any save or move of a record that has things mounted on it, the value is copied down the mounts (`services::storage_locations::settle`). Unmounting writes nothing, so the record keeps what it had (FR-004).

**Rationale**: coverage, listing, grouping, filtering and search stay plain column reads, inside the budgets at 10,000 + 10,000 records. `services::mounts::set_mount` is the only writer that mounts something (`mounts` is written nowhere else), so there is one place to hook. The walk down uses the indexed `mounts` host columns, one query per host, and 006's depth limit (16) bounds it.

**Alternatives**: working out the location from the top of the mount chain on every read needs the mount graph in every query that groups, filters or searches, and every unmount path would have to copy the value at that moment. SQL triggers can't walk a chain without recursive triggers.

## §2 Which unscheduled policy covers what

**Decision**: `InsuranceContext.blanket: Option<BlanketInForce>` becomes `blankets: Vec<BlanketInForce>` plus `covering: HashMap<Option<i64>, usize>`, keyed by storage location (`None` is "no location"). For each of `None` and every location, the covering policy is the unscheduled policy in force today that applies there, the later-starting one on a shared boundary day. A policy applies at a location when it covers every location, has no choice recorded, or lists it. Unscheduled records are loaded once, shared out by their location, and 026's `unscheduled_coverage` runs unchanged over each policy's share. `record_warning` takes the record's location and looks the policy up by it, so a disposed record is treated as today.

**Rationale**: nothing about coverage is stored per record (001 FR-036); 026's limit, group and unattached rules apply within one policy, and a "Together" group can't be split because it shares a location (§1).

**Warning order**: uninsured and under-insured first, then 026's "Limit not recorded", then "Locations not recorded".

## §3 Renewals and overlaps

**Decision**: 001 FR-028's suppression asks, for a lapsing policy, whether later-starting unscheduled policies take over all it applies at. One that applies at every location (or has no choice recorded) is taken over only by another such policy, since only that covers records with no location. One limited to chosen locations is taken over when each of them has a later-starting policy that applies there. "Seamless" keeps its meaning: a successor starting no later than the day after the end, per location.

The overlap rule (FR-008) keeps 001's date test (more than one shared boundary day) and adds a location test: either policy applies everywhere, or their lists share a location. The message names the other policy and a shared location, or "every location". The form and import use the same check.

## §4 Upgrade (D6 C)

**Decision**: a new step adds `insurance_policies.covers_every_storage_location` (NULL, 0 or 1) and a junction table, and updates nothing. NULL on a policy with unscheduled coverage means "not recorded", as 026 keeps an unrecorded limit. A policy with no unscheduled coverage keeps NULL and no rows.

## §5 Spreadsheet

**Decision**: see [contracts/spreadsheet-format.md](contracts/spreadsheet-format.md). Choices worth recording:

- **A cell holding several names** (`covered_storage_locations`) has one name per line. A location name can't contain a line break, so no character has to be banned from names and no escaping is needed. The alternative, `;` as in 025's `document_filenames`, would mean refusing `;` in names; that column holds generated file names and is never imported.
- **A table row naming a location that already exists** changes nothing. If its notes differ, the import report says the notes weren't changed. Import never silently overwrites, and a conflict screen for one notes field isn't worth building.
- **A location named only by a row that fails or is skipped** isn't created. Creation happens in the saving row's own transaction.
- **A policy row with unscheduled coverage and no choice** is a row error (016 FR-008, 026 FR-016). An export of an unrecorded policy therefore fails on re-import until the cells are filled, as 026's unrecorded limit does.
- **A mounted row naming a location other than its host's** gets the host's, with a row warning.

## §6 Controls

**Decision**: a shared `MultiSelect` component on the installed `@radix-ui/react-dropdown-menu` (checkbox items that don't close the menu), drawn like `Select`'s trigger, for the policy's chosen locations. Single choices use `Select` with a "No storage location" row and a "New storage location…" row (`LocationSelect`). No new dependency.

Enter on a checkbox row only toggles it, as the one-Enter rule asks (#44). A "New storage location…" dialog opened from a form is portaled, but React still bubbles its submit event to the outer form, so its handler stops propagation.

## §7 Pending changes

**Decision**: the storage location dialog keeps no draft through a lock. Pending changes cover the record and policy forms and their dialogs (003 FR-039), and a new draft kind would need `pending_changes` rebuilt for two short fields. It asks before discarding typed input (`useCloseGuard`). The firearm, accessory and policy forms raise their `FORM_VERSION`; a resumed draft naming a location that no longer exists goes back to the saved value, as `CoverageDialog` does for a policy.

_Amended 2026-12-30: the storage location form's typed name and notes are now kept through a lock ([#491](https://github.com/exodious/HoploDex/issues/491)): from the Storage locations page or Move to location… as their own pending changes (`location`), and from a record or policy form as part of that form's. Dropping them was an oversight; step `0017_pending_changes_location` rebuilds `pending_changes`._

_Amended 2026-12-30: a resumed firearm or accessory form keeps its chosen location while the list of locations is still being read. It used to drop it then, a fault that predates #491 ([#491](https://github.com/exodious/HoploDex/issues/491))._

## §8 Bulk moves

**Decision**: one command moves any set of records, used by the selection bar and "Add firearms and accessories…". It leaves out disposed records and mounted records whose host isn't being moved, and returns each moved record's earlier location for Undo, as 023's Mark verified does. Only the selection bar offers Undo (FR-005). The bar keeps 023's focus behavior, including what #315 reports.

## §9 Search and names

A location's name is matched in Rust over the short list of locations, ignoring case, and the matching ids are bound into both list queries. Renaming a location then needs no re-indexing, and one and two character searches work like the rest. Names are unique ignoring surrounding spaces and A to Z case, as policy names are (016). "No storage location" is refused as a name, since the lists use it as a heading.

## §10 Security and privacy

Location names and notes are sensitive fields (constitution, Security & Data Handling): they live only in the encrypted database, are never logged, and the export dialog says when they will leave the device. Seven new commands take ids, short text and bounded id lists (the 023 bound on records). The import reader takes one more table and one more file.
