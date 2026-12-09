# Feature Specification: Niter Colors

**Feature Branch**: `fm/hoplodex-niter-colors`

**Created**: 2026-12-09

**Status**: Clarified

**Input**: The owner's request for more color in the desktop app, to make it both more pleasant to look at and more useful. Their words and answers are reproduced under [Source Request](#source-request) and [Clarifications](#clarifications) so this spec stands on its own.

## Source Request

The owner asked on 2026-12-08 for different or more colors than the app has now, and said it was "worth considering whether or how color can be used to both make the app more aesthetically pleasing and functional". They chose the **Niter** palette: the app's own niter blue and bronze, used on whole surfaces instead of on state alone. For the uses of color they wanted coverage shown on every row (which the app already does), a coverage summary at the top of the collection, and no colors by firearm type. They were "not sure about the due for a check. doesn't that contravene UI consistency?", and asked: "what about showing that highlight when filtering or sorting by verified date/status?" They chose that over always-on marks, for both the value date and the verification date.

So, in the desktop app:

- the Niter palette: a blue top bar with a gold trim line, a blue-tinted page, blue headings, table header and primary button, in light and dark;
- a coverage summary at the top of the collection: how much value is covered, under-insured and uninsured, in one bar, replacing today's orange attention banner and keeping what it says about policies;
- while a list is sorted or filtered by the value date or the verification date, a date past the database's period is highlighted on its row; otherwise dates stay as quiet as they are now, and the record page is unchanged.

## Clarifications

### Session 2026-12-09

- Q: Which palette? → A: **Niter**, in light and dark (FR-001).
- Q: Does the summary replace the banner? → A: Yes, and it keeps what the banner said about policies: one that is ending soon or has expired (FR-004, FR-010). It also counts accessories, which the banner never did (FR-003).
- Q: A "due for a check" count in the summary, or a mark on every row? → A: **No.** The owner questioned it as against UI consistency and chose the highlight only while a list is sorted or filtered by the date (FR-005, FR-009, FR-011).
- Q: Which dates, which lists? → A: Both the value date and the verification date, on the Collection and Accessories lists, rows and tiles (FR-009).
- Q: The covered segment reads as empty when nearly the whole bar is covered, and the Insurance page's bar looks different. → A: **Fill covered with the Covered badge's green, keep its outline, and give the Insurance page's overview the same bar** (FR-008, FR-016). The Accessories page has no coverage bar.
- Chosen here, small enough to change by reading the requirement: the segment for coverage that can't be confirmed (026 FR-018, 029 FR-014), which the banner counted apart, is one fourth segment of the bar, hatched, so that what the banner said about it is still said (FR-003); a collection with no value shows no bar, only its policy notices (FR-004).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A Niter look in light and dark (Priority: P1)

A collector opens HoploDex and sees a blue top bar with a gold line under it, a blue-tinted page, blue headings, a blue table header and a blue primary button, in light and in dark. Forms, dialogs, field values and photos stay neutral; a warning, an all-clear and a destructive action keep their colors and meanings.

**Why this priority**: It is the owner's choice of look, and every screen shows it.

**Independent Test**: Open each screen in light and in dark and check the tokens: `tokens.test.ts` measures every text and control pair.

**Acceptance Scenarios**:

1. **Given** the app in light or dark, **When** any page shows, **Then** the top bar is the bar blue with a bronze line under it and the page ground is blue-tinted (FR-001).
2. **Given** a list, a record page, the Insurance page, **When** they show, **Then** page titles, group titles, panel titles and the table header are blue, and the primary button is blue (FR-001).
3. **Given** a form or dialog, **When** it shows, **Then** its fields, their values and its photos are neutral, and a warning badge, a "Covered" badge and a Delete button are the colors they were (FR-002).
4. **Given** the keyboard focus on a tab or a tool in the top bar, **When** it shows, **Then** the focus ring is the bar's text color and at least 3:1 on the bar (FR-014).

### User Story 2 - A coverage summary at the top of the collection (Priority: P1)

At the top of the Collection page one bar shows how much of the collection's value is covered, under-insured, uninsured and can't be confirmed, with a count and an amount for each, and a notice for each policy ending soon or expired.

**Why this priority**: It tells a collector in a second what the old banner's sentence took a paragraph to say, and it holds at 2,000 records.

**Independent Test**: A collection with a covered, an under-insured and an uninsured firearm and an uninsured accessory shows four legend entries with their counts and amounts, each with its own shape.

**Acceptance Scenarios**:

1. **Given** firearms and accessories in each coverage state, **When** the Collection page shows, **Then** the bar has one segment per state that has value, sized by value, and the legend names each with its counts of firearms and accessories and its amount (FR-003, FR-004).
2. **Given** the summary, **When** it is seen without color, **Then** its segments still differ: covered a flat wash with an outline, under-insured striped, uninsured solid, can't be confirmed hatched (FR-008).
3. **Given** a policy ending within 30 days or expired, **When** the page shows, **Then** a notice names it as the banner did, with the warning icon, and **Review insurance** opens the Insurance page (FR-004).
4. **Given** a search or a filter, **When** the list narrows, **Then** the summary does not change (FR-007).
5. **Given** records past their value or verification period, **When** the summary shows, **Then** it says nothing about them (FR-005).

### User Story 3 - Dates past their period stand out while a list is sorted or filtered by them (Priority: P2)

A collector sorts the Collection by Last verified. Each row's "Verified Aug 14, 2023" or "Never verified" line carries a clock and a teal ground when that date is past the database's period; a recent date stays a quiet line. The same for the value date, and on the Accessories list.

**Why this priority**: It makes 023's lines useful for the one job they were added for, finding what to check, without marking every old record all the time.

**Independent Test**: Sort a list by Last verified: a record never verified or verified over the period ago has the marked line; one verified within it does not; sort by Make & model and no row is marked.

**Acceptance Scenarios**:

1. **Given** a list sorted or filtered by Last verified, **When** it shows, **Then** a row or tile whose verification date is none or past the verification period has a clock and a teal ground on its line, and one within the period has today's quiet line (FR-009).
2. **Given** a list sorted or filtered by Value updated, **When** it shows, **Then** the same holds for a record with a value whose value date is none or past the value period, and a record with no value has no line (FR-009).
3. **Given** a list that is neither sorted nor filtered by a date, **When** it shows, **Then** no date line shows and nothing is marked (FR-011).
4. **Given** a record page, the summary or the Insurance page, **When** they show, **Then** no date is marked (FR-011).
5. **Given** a marked line read by a screen reader, **When** it is read, **Then** it says its date and that the record is out of date or due for a check (FR-009).

### Edge Cases

- A collection with records but none with value, and no lapsing policy: no summary (FR-004).
- All value covered: the bar is one segment, a flat wash with an outline.
- A very small segment: at least 8 px wide, so it stays visible.
- The two periods differ: each date is judged against its own (023 FR-013).
- A disposed record is not counted in the summary (023 FR-012's lines already show only while Disposed is on Show).
- The window's minimum width: the legend and the notices wrap; the bar keeps its height.

## Requirements *(mandatory)*

### Functional Requirements

**The look**

- **FR-001**: The design tokens (`src/styles/tokens.css`) MUST give the Niter palette in light and in dark, and use it on whole surfaces: the top bar (a blue ground with a bronze trim line under it, in both themes), the page ground, page, group and panel titles, the record's name and labels, the table header (blue ground, blue text, a bronze line under it) and the primary button. The tokens' three blocks (light, and dark twice) MUST stay identical in their names and values.
- **FR-002**: Forms, dialogs, field values and photos MUST stay neutral. Warning (blaze), all-clear (olive) and destructive (red) MUST keep their colors and meanings, and no new color MAY be mistaken for them: the new teal is used only by FR-009.

**The summary**

- **FR-003**: The Collection page MUST open with a coverage summary: one bar over the value of every active firearm **and** every active accessory that has an estimated value above $0, one segment per coverage state that has value, sized by value: **Covered**, **Under-insured**, **Uninsured**, and **Can't be confirmed** (026 FR-018, 029 FR-014: the two kinds of unconfirmed coverage together). A record's state is the backend's warning, as the Insurance page's overview takes it (020 FR-002).
- **FR-004**: Under the bar, a legend MUST name each segment with its swatch, the amount, and the counts of firearms and accessories in it (the words of 006 FR-012's rule: "1 firearm and 2 accessories"); under-insured shows the amount short, as the Insurance page's legend does. Below it, the summary MUST name each policy that has expired or ends within 30 days, in the words the banner used ("“Cabin Policy” expires in 22 days", "“Range Bag Rider” has expired", the backend's flags, 001 FR-028), each with the warning icon, and a **Review insurance** button that opens the Insurance page. With no value and no such policy, nothing shows.
- **FR-005**: The summary MUST NOT count or mention records due for a check or with an old value.
- **FR-007**: The summary, the section tabs' counts and the Insurance page MUST NOT change with the search or the filters (021 FR-011).
- **FR-008**: The summary MUST NOT depend on color alone: each segment has its own shape (covered a flat wash with an outline, so a bar that is nearly all covered does not read as empty; under-insured striped; uninsured solid; can't be confirmed hatched) and its word in the legend, and stays distinct under simulated red-green and blue-yellow color blindness.
- **FR-010**: The summary MUST replace the Collection page's orange attention banner. Everything the banner said is kept: the policy notices (FR-004), the uninsured and under-insured firearms and the coverage that can't be confirmed (FR-003), now with accessories. The Insurance tab's attention count (firearms only) and the Insurance page are unchanged.

**The highlight**

- **FR-006**: The Collection and Accessories lists' summaries MUST carry `verificationDue`: no verification date, or one before the verification period's cutoff (023 FR-013), computed with the same cutoff as the Last verified filter (023 FR-014).
- **FR-009**: While a list is sorted or filtered by the value date or the verification date, 023 FR-012's line for that date, in each row and tile of the Collection and Accessories lists, MUST carry a **clock icon** and a **teal ground** when that date is past its period or missing (`valueOverdue`; `verificationDue`), and keep today's quiet line when it is within it. The line's words are unchanged; a screen reader also hears "out of date" or "due for a check".
- **FR-011**: Nothing else changes: a list neither sorted nor filtered by a date shows no date line and no mark; the record page, the summary, the selection bar and the Insurance page mark no date.

**Measured**

- **FR-012**: Every text pair MUST be at least 4.5:1, and every control border and the summary's segments at least 3:1, in light and dark, measured from the token values (`src/styles/tokens.test.ts`).
- **FR-013**: `--rule-strong` MUST be at least 3:1 on `--vellum` and on `--sheet`, as `tokens.css` states.
- **FR-014**: The focus ring on the top bar MUST be the bar's text color, at least 3:1 on the bar.
- **FR-015**: Every screen (the chooser, forms, dialogs, tiles, Insurance, Locations, Accessories, settings, audit mode and the slideshow) MUST be checked in light and dark; the screenshot walk gains the list sorted by Last verified.
- **FR-016**: The Insurance page's coverage overview MUST draw its bar and legend swatches with the same styles as the summary (`components/coverageBar.css`, one set, so they cannot drift): covered a flat wash of the Covered badge's green (`--od-wash`) inside a 2px `--od` outline, under-insured striped, uninsured solid, and its two not-confirmed kinds hatched in opposite directions, each with an outline in its own color. Its figures, legend words, counts and notes do not change. _Added 2026-12-09 on the owner's answer: the covered segment was unfilled, and the two bars should match._

### Key Entities

No entity changes. The list summaries gain a derived flag (data-model.md).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every pair in FR-012 to FR-014 meets its ratio in both themes (the PR lists the lowest figures).
- **SC-002**: A collector can read the covered, under-insured and uninsured value of a 2,000-record collection from the summary without scrolling.
- **SC-003**: Sorting by Last verified shows every overdue row marked and no other row; sorting by anything else shows none.
- **SC-004**: Filtering and sorting stay within 023 FR-022's budget: `verificationDue` is a comparison per summary already read.

## Assumptions

- The database is private and local; nothing here sends data anywhere.
- Other palettes, colors by firearm type, storage location colors, layout, fonts, icons (but the new clock), wording, the logo and the app icon are out of scope.
- The project's website and the showcase and store pictures show the old look; retaking them is their own change (`docs/development/screenshots.md`).
