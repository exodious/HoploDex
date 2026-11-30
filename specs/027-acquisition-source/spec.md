# Feature Specification: Acquisition Details

**Feature Branch**: `fm/hoplodex-055-acquisition-source`

**Created**: 2026-11-30

**Status**: Draft (waiting for the owner's answers)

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

Pending: the owner's answers to the questions put on 2026-11-30.

## User Scenarios & Testing *(mandatory)*

[NEEDS CLARIFICATION: the stories follow from the owner's answers on what is recorded (a type and "from", or the one field), suggestions, search and grouping.]

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Whatever this feature changes MUST apply to firearms and accessories alike, on their forms, record pages, lists, export, import and the blank import spreadsheet.
- **FR-002**: An upgrade MUST keep every existing Acquired from value exactly as recorded.
- **FR-003**: The application MUST stay record-only: it MUST NOT judge legal status or require any acquisition detail.

[NEEDS CLARIFICATION: the remaining requirements follow from the owner's answers.]

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After an upgrade from each stored release database, every record's Acquired from value is unchanged, character for character.
- **SC-002**: With 10,000 firearms and 10,000 accessories, search and grouping stay within 500 ms and saving within 1 s.

## Assumptions

- The three acquisition fields stay optional.
- Disposition is not changed: the issue is about acquisition.
