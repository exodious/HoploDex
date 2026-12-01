# Feature Specification: Acquisition Details

**Feature Branch**: `fm/hoplodex-055-acquisition-source`

**Created**: 2026-11-30

**Status**: Final

**Input**: GitHub issue #55, "Examine the acquisition source field: what it records, and whether it offers suggestions".

## Source Request

From issue #55 (opened 2026-10-01), verbatim:

> ## Origin (2026-10-01)
>
> Raised while planning spec 006 (accessory records, #50). Its FR-003 said an accessory's acquisition source should follow 004's entry rules and offer suggestions and snapping, "drawn from firearms and accessories together". A firearm's acquisition source has never done either: it is a plain text box with no suggestions, no snapping and no length limit. It was never one of 004's entry fields.
>
> To keep the two forms consistent, 006 now treats an accessory's acquisition source exactly as a firearm's (plain free text), and the question moved here. The owner's note: "Acquisition source" may be too generic, and the field bears examination before suggestions are added to it.
>
> ## Today
>
> - `firearms.acquisition_source TEXT`, optional, free text. 006 adds the same column to `accessories`.
> - The firearm form shows it as a plain `TextField` in the Acquisition group, beside the date and price.
> - It is exported and imported as the `acquisition_source` column, with no snapping.
> - It is not searched and not a grouping field.
>
> ## Questions for the spec
>
> - **What does the field record?** "Source" mixes several things: where the item came from (a dealer, an online auction, a private party, a gun show, an estate), how it was acquired (bought, traded, gift, inheritance, built), and from whom. Disposition already splits these into a **type** (sold, traded, gifted, destroyed, lost/stolen) and a **recipient**. Should acquisition mirror that, with an acquisition type from a fixed list and a "from" (the seller, giver or estate)?
> - **Suggestions and snapping** (004 FR-009 to FR-013, FR-026): worth offering for the "from" value, on the firearm and accessory forms alike? Sources repeat (the same dealer, GunBroker, a family member), but free-form entries like "Gift from Dad, Christmas 2019" would then appear in the suggestion list.
> - **Entry rules** (004 FR-015: at most 100 characters, no control characters): apply them?
> - **Search and grouping**: should acquisition details be searchable, or a grouping field ("everything bought from this dealer")?
> - **Records the owner may need to keep**: does any record-keeping practice (for example, a seller's details for a private sale) call for more structure? The application stays record-only and never judges legal status.
>
> ## Schema and timing
>
> - Suggestions, snapping and entry rules alone need **no schema change**: at most an added index. They can be built after 0.1.0.
> - Splitting the field (a type plus "from") **changes existing columns** on `firearms` and, after 006, `accessories`. Like #50 and #53, that is cheapest before 0.1.0, while migrations are edited in place (#24). The spec should decide early which kind of change it is.
>
> ## Constraint
>
> Whatever is decided applies to firearms and accessories alike (constitution III: UI consistency).
>
> Related: #50 (spec 006), #24 (migrations after release).

0.1.0 and 0.1.1 have shipped since, so every schema change is now a new migration step that loses no existing value (009 FR-021).

## What is true today

Checked in the code on 2026-11-30. Where it differs from the issue, the code is what counts.

- **Names**: the forms and record pages already say **Acquired from** (placeholder "Seller, shop, or person"), beside **Date acquired** and **Price paid**. Only the stored column and the spreadsheet column say `acquisition_source`. 001 FR-003 defines it as "source (from whom acquired)". The blank import spreadsheet's hint reads "Where it came from, for example a shop or a person."
- **Length**: the issue says there is no limit. Since 008 there is one: 200 characters, on both kinds of record, on entry and on import. Control characters are not refused.
- **Search**: the Accessories page's search already matches Acquired from (006 FR-018 searches every accessory field). The collection page's search does not. The two pages differ today.
- **Grouping, sorting, filtering**: Acquired from is not a grouping field. 022 sorts by Date acquired and Price paid, not by Acquired from. 021 filters by disposed and photos only.
- **Disposition**: a fixed type (Sold, Traded, Gifted, Destroyed, Lost or stolen), chosen from cards, and a required free-text Transferred to (200 characters), whose hint follows the type. Neither is searched, grouped or suggested.
- **Values in use**: the human-testing demo data already mixes the three things the issue names: who ("Ridgeline Arms", a person's name), where ("Gun show", "Online auction") and how ("Inherited").

## Clarifications

### Session 2026-11-30

The owner answered "1 all recommended" to the nine questions put together after the investigation, each with options and mockups. The recommendations taken:

- Q: What does the field record? → A: Two things: **How acquired**, an optional choice from a fixed list, and **Acquired from**, free text saying who or where. The label "Acquired from" and the spreadsheet column `acquisition_source` keep their names; a new `acquisition_type` column goes just before it, matched on import ignoring case, blank allowed, an unknown value failing its row (FR-001 to FR-003, FR-015 to FR-017).
- Q: What is on the How acquired list? → A: Bought, Traded, Gift, Inherited, Built, Other; blank shows as "Not recorded". The list is fixed (FR-001).
- Q: How is it chosen on the form? → A: A drop-down with "Not recorded" first. Acquired from takes the rest of that row and Date acquired and Price paid move to a second row. The other three fields show for every choice, none is cleared or required by it, and the hint under Acquired from follows the choice. The record page shows How acquired above Acquired from; lists and tiles don't show it (FR-004 to FR-006).
- Q: What happens to existing text on upgrade? → A: Every value stays exactly as typed in Acquired from, and How acquired starts blank. Nothing is guessed (FR-007).
- Q: Does Acquired from offer suggestions and snapping? → A: Both, as Make has them, from firearms and accessories together, active and disposed, with no built-in entries, on entry and on import. Disposition's Transferred to is not changed (FR-008 to FR-010).
- Q: Which entry rules apply? → A: Surrounding space trimmed, control characters refused, and the 200-character maximum kept (FR-011).
- Q: Is it searched? → A: Both pages search Acquired from and the How acquired name (FR-012).
- Q: Is it a grouping field? → A: Both How acquired and Acquired from, on both pages; on the collection page's Group by menu under an "Acquisition" heading. No new filter or sort (FR-013, FR-014).
- Q: Does record keeping call for more structure (a seller's address, license number or ID)? → A: No more fields. Such details go in Notes, or in an attached bill of sale or receipt.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Record how an item was acquired, and from whom (Priority: P1)

A collector records a pistol bought from a shop, a rifle a parent left them, and a suppressor they built. For each they choose How acquired and, if they want, type who or where it came from.

**Why this priority**: It is the change to what a record says; the other stories find and carry it.

**Independent Test**: Create and edit a firearm and an accessory with and without each choice, reopen them, and read their record pages.

**Acceptance Scenarios**:

1. **Given** the add firearm or add accessory form, **When** it opens, **Then** the Acquisition group shows How acquired ("Not recorded") and Acquired from on one row, and Date acquired and Price paid on the next.
2. **Given** that form, **When** the user chooses Inherited, types "Family estate" in Acquired from and saves, **Then** the record page shows "How acquired: Inherited" above "Acquired from: Family estate".
3. **Given** that form, **When** the user changes How acquired, **Then** the hint under Acquired from follows the choice, and Acquired from, Date acquired and Price paid keep what they hold.
4. **Given** a saved record with a choice, **When** the user sets How acquired back to "Not recorded" and saves, **Then** the record page shows "How acquired: Not recorded".
5. **Given** an edit form, **When** How acquired differs from what is saved, **Then** it is marked Changed and can be reverted, as the other fields are.
6. **Given** a record of either kind, **When** nothing is chosen or typed in any acquisition field, **Then** it saves.

---

### User Story 2 - Keep what was recorded when upgrading (Priority: P1)

A collector opens a database made by 0.1.0 or 0.1.1 and agrees to the upgrade. Everything they typed in Acquired from is still there.

**Why this priority**: Losing or rewriting recorded provenance is the worst thing this feature could do.

**Independent Test**: Upgrade each stored release database and compare every row.

**Acceptance Scenarios**:

1. **Given** a database from a released version, **When** it is upgraded, **Then** every Acquired from value is unchanged and every record's How acquired is blank.
2. **Given** the upgraded database, **When** the user searches the collection or Accessories page for an Acquired from value, **Then** the records that hold it are found.
3. **Given** pending changes to a record's form kept by a released version, **When** they are resumed after the upgrade, **Then** they open with their input, and How acquired as the record has it.

---

### User Story 3 - Pick a source already on record (Priority: P2)

The collector buys again from the same shop. While typing in Acquired from, they see the sources already on record and pick one, and a different spelling of it snaps to the one on record.

**Why this priority**: Consistent spelling is what makes grouping by source useful.

**Independent Test**: With sources on firearms and accessories, type partial and variant spellings on both forms.

**Acceptance Scenarios**:

1. **Given** firearms and accessories with Acquired from values, **When** the user focuses or types in Acquired from on either form, **Then** the values of both are suggested, ranked and limited as Make's are, each with how many records use it.
2. **Given** "Ridgeline Arms" on record, **When** the user types "ridgeline  arms" and leaves the field, **Then** it changes to "Ridgeline Arms" with the note other entry fields show, before anything is saved.
3. **Given** a value used only by a deleted record, **When** the user types it, **Then** it is not suggested.
4. **Given** an Acquired from value with a control character or over 200 characters, **When** the user or an import tries to save it, **Then** it is refused with the reason.
5. **Given** a saved record whose Acquired from holds a control character, **When** the user saves another change without editing that field, **Then** the save succeeds.

---

### User Story 4 - Find and group by acquisition (Priority: P2)

The collector wants everything inherited, or everything bought from one shop.

**Why this priority**: It is what recording the type and a consistent source is for.

**Independent Test**: Search and group both pages with records of each type and several sources.

**Acceptance Scenarios**:

1. **Given** a firearm and an accessory acquired from "Ridgeline Arms", **When** the user searches "ridgeline" on the collection page and on the Accessories page, **Then** each page finds its record, and a search of one or two characters finds it too.
2. **Given** a record whose How acquired is Inherited, **When** the user searches "inherit" on its page, **Then** it is found.
3. **Given** the collection page, **When** the user opens Group by, **Then** an "Acquisition" heading offers How acquired and Acquired from; the Accessories page's menu offers both too.
4. **Given** grouping by How acquired, **Then** the groups come in the list's order (Bought, Traded, Gift, Inherited, Built, Other), with "Unspecified" last.
5. **Given** grouping by Acquired from, **Then** the groups are the recorded values, alphabetical as that page's other text groupings are, with "Unspecified" last.

---

### User Story 5 - Export and import acquisition details (Priority: P2)

The collector exports their collection and imports spreadsheets, old exports among them.

**Why this priority**: The spreadsheet is how the data moves and is checked outside the app.

**Independent Test**: Export, import into an empty database and compare; import a 0.1.x-shaped sheet and a sheet with bad values.

**Acceptance Scenarios**:

1. **Given** records of both kinds with every How acquired value and with none, **When** they are exported and imported into an empty database, **Then** How acquired and Acquired from are the same on every record.
2. **Given** a sheet without an `acquisition_type` column, **When** it is imported, **Then** its rows import with `acquisition_source` as before and How acquired blank.
3. **Given** a row whose `acquisition_type` is "INHERITED", **Then** it imports as Inherited; **and Given** one reading "borrowed", **Then** that row fails, naming the column, the value and the allowed values.
4. **Given** rows whose `acquisition_source` are spelling variants of a value on record or of each other, **When** imported, **Then** they snap as make's do (004 FR-026), and the report lists each change.
5. **Given** the blank import spreadsheet, **Then** both its record sheets have `acquisition_type` just before `acquisition_source`, each with a hint.
6. **Given** the import dialog, **Then** it says that photos and documents aren't imported.

### Edge Cases

- **How acquired and Acquired from are independent.** Either may be recorded without the other.
- **Built with no source** is normal; so is a Gift with a price, or a Bought with none. The app never judges the combination.
- **Disposed records** keep both values, and their forms can correct them. Restoring or disposing changes neither.
- **An existing value with a control character** (possible from an imported cell or a paste before this feature) is kept until that field is edited, and is never suggested or snapped to. Importing an export that holds it fails that row, with the reason.
- **Existing spelling variants** are not rewritten; each stays its own group, and suggestions offer the most used spelling (004 FR-012, FR-014).
- **Replacing a record by import** takes the sheet's acquisition values, blank when the sheet lacks the column, as for every other optional column.
- **Suggestions show recorded names** when the empty field gets focus, as Make's do. This is accepted.

## Requirements *(mandatory)*

### Functional Requirements

**What is recorded**

- **FR-001**: A firearm and an accessory MUST each have an optional **How acquired**, one of Bought, Traded, Gift, Inherited, Built and Other, or blank. The user cannot add, rename or remove choices.
- **FR-002**: **Acquired from** MUST stay an optional free-text field saying who or where the item came from, on both kinds of record. The three acquisition fields it joins stay optional, and no choice requires, clears or limits any of them.
- **FR-003**: The application MUST stay record-only: it MUST NOT judge legal status or require any acquisition detail. It gets no field for a seller's address, license number or identification.

**Forms and record pages**

- **FR-004**: The firearm and accessory forms MUST offer How acquired as a drop-down with "Not recorded" first, on the Acquisition group's first row with Acquired from, which takes the rest of the row; Date acquired and Price paid make the second row. The Changed mark and revert apply to it (014 FR-006).
- **FR-005**: While Acquired from shows no snapping note or error, the hint under it MUST follow How acquired: none when blank; "The seller, shop or auction." (Bought); "Who you traded with." (Traded); "Who gave it to you." (Gift); "Whose estate, or who left it to you." (Inherited); "Who supplied the receiver or main part, if anyone." (Built); "Who or where it came from." (Other).
- **FR-006**: Both record pages MUST show How acquired above Acquired from ("Not recorded" when blank). Lists and tiles MUST NOT show either.

**Upgrade**

- **FR-007**: The upgrade MUST keep every Acquired from value exactly as recorded, leave How acquired blank on every record, guess nothing, and lose no other value (009 FR-021). Pending changes kept by a released version MUST still resume.

**Suggestions, snapping and entry rules**

- **FR-008**: Acquired from MUST offer suggestions and snapping as Make does (004 FR-009 to FR-014), on both forms, from the values of firearms and accessories together, active and disposed, with no built-in entries, computed when shown (004 FR-011).
- **FR-009**: On import, `acquisition_source` MUST be snapped as make is, within and across the record tables, and every change reported (004 FR-026).
- **FR-010**: Disposition's Transferred to is unchanged and takes no part in these suggestions.
- **FR-011**: Acquired from MUST be trimmed, MUST refuse control characters on entry and on import, and keeps its maximum of 200 characters (008). A saved value with a control character stays valid until that field is changed. Snapping and suggestions work on values up to 200 characters.

**Search and grouping**

- **FR-012**: The collection page's and the Accessories page's search MUST both match Acquired from and the How acquired name, as they match other recorded text (001 FR-013), for searches of any length.
- **FR-013**: Both pages MUST group by How acquired and by Acquired from; blanks group as "Unspecified", last. How acquired groups come in the list's order; Acquired from groups are keyed by the recorded text and ordered as the page's other text groupings are. The collection page's Group by menu holds both under an "Acquisition" heading.
- **FR-014**: No filter or sort is added.

**Export and import**

- **FR-015**: Export MUST write an `acquisition_type` column just before `acquisition_source` in the firearm and accessory tables, holding `bought`, `traded`, `gifted`, `inherited`, `built`, `other` or blank.
- **FR-016**: On import, `acquisition_type` MUST be optional, accept either the stored value or the shown name (so `gifted` or Gift), matched ignoring letter case, blank meaning not recorded; any other value MUST fail its row, with a message naming the column, the value and the allowed values.
- **FR-017**: The blank import spreadsheet MUST include `acquisition_type` in both record sheets with a hint listing its values, and a spreadsheet exported by 0.1.x MUST import as before.

**Wording**

- **FR-018**: The import dialog MUST say that photos and documents aren't imported, since export writes both (025).

### Key Entities

- **Firearm** and **Accessory** (extended): each gains an optional How acquired. Acquired from, Date acquired and Price paid are unchanged in what they hold.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After an upgrade from each stored release database, every record's Acquired from value is unchanged, character for character, and no other recorded value differs.
- **SC-002**: With 10,000 firearms and 10,000 accessories, search and grouping stay within 500 ms, saving within 1 s, and Acquired from's suggestions within the 50 ms the other entry fields meet (004 research.md §5).
- **SC-003**: An export imported into an empty database reproduces How acquired and Acquired from on 100% of records, apart from spelling variants merged by snapping, each of which the report lists.

## Assumptions

- Disposition is not changed: the issue is about acquisition.
- Specs 023 (value and audit dates) and 026 (blanket per-item limit) are separate and nothing here depends on them.
