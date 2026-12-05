# Feature Specification: In-App Zoom

**Feature Branch**: `fm/hoplodex-379-zoom-spec`

**Created**: 2026-12-05

**Status**: Draft

**Input**: GitHub issue #379, "Larger text in the app: text size, zoom and scaling on each OS (follow-up to #363)", with the owner's decisions of 2026-12-05: keep each OS's own text size settings working and add an in-app zoom, from 100% to 200%, on Ctrl/⌘ + (and =), Ctrl/⌘ − and Ctrl/⌘ 0 and, on macOS, View › Zoom In, Zoom Out and Actual Size, remembered on each computer; the layout holds down to 400 CSS px wide; the page's width cap stays and scales with the zoom. The issue and the owner's words are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-12-05

The issue's three questions were put to the owner after each OS was checked, and settled in the issue's comment of 2026-12-05 (quoted under [Source Request](#source-request)). The owner's reply to the recommendation: "recommended. zoom range 100-200%, no shrinking below 100."

- Q1: How does a user get larger text in the app on each OS? → **Both**: each OS's own settings keep working, and the app adds a zoom of its own: Ctrl/⌘ + (and =), Ctrl/⌘ − and Ctrl/⌘ 0, with View › Zoom In, Zoom Out and Actual Size on macOS, remembered on each computer. Not the web view's built-in zoom keys, which aren't remembered, reach from 20% to 1000% and give the page a permission to set any zoom.
- Q1, its range → **100% to 200%**, never below 100%.
- Q2: Does the content scale up with the window past some width? → **No.** The page widens to its cap and no further, as now.
- Q3: Does the width cap stay? → **Yes**, at 100rem (1600px at 100%). It is measured in the page's own units, so it grows with the zoom.
- The minimum window stays 800×600, so at 200% the page is laid out in 400 CSS px of width, and it MUST hold there.

## Terms

- **Zoom**: how large the app draws its page, as a percentage of its normal size. It multiplies whatever the OS's own text size or display scale already does.
- **Zoom step**: one of the zoom levels the keys move between: 100%, 110%, 125%, 150%, 175% and 200%.
- **CSS px**: the page's own unit of length. At 200% zoom, an 800-pixel-wide window is 400 CSS px wide.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Make Everything in the App Larger (Priority: P1)

A collector who finds the app's text too small presses Ctrl/⌘ + until it reads comfortably, and Ctrl/⌘ − or Ctrl/⌘ 0 to go back. Everything in the window grows together: text, fields, buttons, photos and the document preview.

**Why this priority**: On macOS no setting makes the app's text larger short of a scaled display resolution, which enlarges everything else on the screen too. This is the request.

**Independent Test**: Press the keys and measure the page's zoom and the size of its text after each.

**Acceptance Scenarios**:

1. **Given** the app at 100%, **When** the collector presses Ctrl/⌘ + (or Ctrl/⌘ =), **Then** the whole page is drawn at 110%; pressed again, 125%, then 150%, 175% and 200%.
2. **Given** the app at 200%, **When** the collector presses Ctrl/⌘ + again, **Then** nothing changes.
3. **Given** the app at 150%, **When** the collector presses Ctrl/⌘ −, **Then** it is at 125%; pressed again, 110%, then 100%, and at 100% a further press changes nothing.
4. **Given** the app at any zoom, **When** the collector presses Ctrl/⌘ 0, **Then** it is at 100%.
5. **Given** the app on macOS, **When** the collector chooses View › Zoom In, Zoom Out or Actual Size, **Then** each does what its key does, and the menu shows the keys beside them.
6. **Given** focus in a text field, an open dialog, the start screen or the lock screen, **When** the collector presses a zoom key, **Then** the zoom changes there too, and no character is typed into the field.
7. **Given** the app at 150%, **When** the collector opens a PDF in the document preview, **Then** the PDF is drawn inside its frame, filling it, not offset or a different size; and **When** the zoom changes with the preview open, **Then** the PDF follows its frame.
8. **Given** a zoom other than 100% and an OS text size or display scale, **When** the collector zooms, **Then** the two multiply: neither is lost.

---

### User Story 2 - The App Remembers the Zoom on This Computer (Priority: P1)

The collector sets the zoom once; HoploDex opens at that zoom on this computer from then on, whichever database is opened, and at 100% on any other computer the same database is opened on.

**Why this priority**: A zoom that resets at every start would have to be set again every day; the owner asked for it remembered.

**Independent Test**: Set a zoom, quit, start again, and check the zoom before any database is opened.

**Acceptance Scenarios**:

1. **Given** the collector set 150% and quit, **When** HoploDex starts again, **Then** the start screen is already at 150%.
2. **Given** the zoom set on this computer, **When** a different database is opened, or the database is moved to another computer, **Then** the zoom is this computer's, not the database's.
3. **Given** the remembered zoom can't be read or isn't one of the zoom steps, **When** HoploDex starts, **Then** it starts at 100% and the rest of what this computer remembers is kept.

---

### User Story 3 - The Layout Holds at Every Zoom (Priority: P1)

At 200% in the smallest window HoploDex allows, every screen is still usable: nothing overlaps, nothing is cut off without a way to reach it, and the page scrolls only up and down.

**Why this priority**: Without it, zooming in would hide controls; the owner set the smallest window at 800×600, so 400 CSS px wide at 200%.

**Independent Test**: Walk the screens at 400 CSS px wide and check that none scrolls sideways and every control can be reached.

**Acceptance Scenarios**:

1. **Given** a window 800×600 at 200%, **When** the collector visits each screen (start screen, lock screen, collection in list and tile views, a firearm's and an accessory's record, each form and dialog, insurance, storage locations, settings, About, the slideshow), **Then** no page scrolls sideways, no text or control overlaps another, and every control can be reached.
2. **Given** a window wider than the page's cap, **When** the zoom changes, **Then** the content widens to its cap, which grows with the zoom, and the content itself doesn't grow with the window beyond it.

### Edge Cases

- Keys held down or pressed quickly: each press moves one step, and the last press wins; the remembered zoom is the one on screen.
- Ctrl/⌘ + on a keyboard where + needs Shift, the keypad's + and −, and Ctrl/⌘ Shift + all count as the same key.
- The zoom keys with Alt, or on macOS with ⌃, are not the zoom's.
- Focus in the PDF preview on Windows or Linux: the zoom keys go to the PDF viewer, which zooms the document within its frame, as its own controls do; the app's zoom takes the keys again once focus is back in the page. On macOS the menu's keys zoom the app wherever focus is.
- A trackpad or touchscreen pinch: see FR-011. Ctrl + mouse wheel is not one of the zoom's inputs, as before, pending the owner's decision (research.md §8).
- Native windows (the passphrase dialog, the OS's file pickers and messages) are drawn by the OS at its own sizes, not at the app's zoom.
- The window is resized or moved to another screen with a different display scale: the zoom stays as it is.
- Saving the zoom fails (the settings file can't be written): the zoom still changes for this run; nothing else is affected.

## Requirements *(mandatory)*

### Functional Requirements

**The zoom**

- **FR-001**: HoploDex MUST let the collector zoom the whole page of its main window from 100% to 200%, in the zoom steps 100%, 110%, 125%, 150%, 175% and 200%. Nothing MUST set it below 100% or above 200%, nor to a value between the steps.
- **FR-002**: Ctrl+ (Windows, Linux) or ⌘ (macOS) with + or = MUST zoom in one step; with − MUST zoom out one step; with 0 MUST return to 100%. At 200% zooming in, and at 100% zooming out, MUST change nothing. The keys MUST work wherever focus is in the main window's page, and MUST NOT also reach the page as typing or as another shortcut.
- **FR-003**: On macOS, the View menu MUST hold Zoom In, Zoom Out and Actual Size, each showing its key, doing what that key does.
- **FR-004**: The zoom MUST be the app's own: the web view's built-in zoom keys MUST stay off, and the page MUST NOT be able to set the zoom to any value but the steps, nor be given a permission that sets the web view's zoom.
- **FR-005**: The zoom MUST apply to the whole page at once (text, spacing, controls, images and the page's width cap) and MUST multiply, not replace, the OS's own text size and display scale.

**Remembering it**

- **FR-006**: The zoom MUST be remembered on this computer, with the color mode and the other appearance settings, never in a database, and MUST be in effect from the first screen at the next start.
- **FR-007**: A remembered zoom that isn't one of the steps, or can't be read, MUST count as 100%, and MUST NOT cost the other settings remembered with it.

**The layout**

- **FR-008**: The minimum window MUST stay 800×600 logical pixels. Every screen MUST stay usable down to 400 CSS px wide and 300 CSS px high: no page scrolls sideways, nothing overlaps, and every control can be reached, scrolling up and down where needed.
- **FR-009**: The page's width cap MUST stay at 100rem, so it grows with the zoom. Past it, the content MUST NOT grow with the window.

**The document preview**

- **FR-010**: The PDF preview MUST be drawn inside its frame, at its frame's size, at every zoom, and MUST follow its frame when the zoom changes while it is open.

**The trackpad pinch**

- **FR-011**: A pinch on a trackpad or touchscreen MAY magnify the main window's page apart from the zoom only where the return to 100% (Ctrl/⌘ 0, and Actual Size on macOS) also returns the pinch to 1×, at 100% as well; where that can't be done, a pinch MUST do nothing. A zoom step MUST leave a pinch as it is. While the page is pinched, the PDF preview MUST still be drawn over its frame. (Built: Linux keeps the pinch with WebKitGTK 2.54 or later and turns it off before that; macOS and Windows have it off, as before. Whether macOS and Windows should turn it on, since each can reset it, and what Ctrl + mouse wheel does, are open: research.md §8.)

### Key Entities

- **Zoom setting**: one of the zoom steps, remembered on this computer with the appearance settings (color mode, collection layout, slideshow options) and never part of a database. No collection data is added or changed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A zoom key press redraws the page at its new size within 100 ms on the reference machines, as other interactive actions do.
- **SC-002**: At 200% in an 800×600 window, every screen of the screenshot walk shows no sideways scrolling and no overlapping controls.
- **SC-003**: After a restart the app's first screen is drawn at the zoom it was left at, every time.
- **SC-004**: At every zoom step, the PDF preview's edges are within 2 CSS px of its frame's.
- **SC-005**: Text at 200% is drawn twice as large as at 100%, on each OS, with and without the OS's own text size.

## Assumptions

These fill in what the decisions didn't say. None changes a decision.

- The zoom steps are those common web browsers use within 100% to 200%.
- At a limit, the key and menu item do nothing and say nothing; the menu items stay enabled.
- No zoom level is shown on screen and no setting is added to a settings page: the keys and, on macOS, the View menu are the way in, as in a browser.
- On macOS each menu item shows one key; the other keys of FR-002 work there too.
- The zoom is the main window's: the native passphrase dialog and the OS's dialogs keep the OS's sizes.

## Relationship to Other Specs and Issues

- **#363** and its PR **#377** widened the page to `--page-max: 100rem` and moved widths and breakpoints to rem and em; this spec keeps the cap (FR-009) and relies on those units to follow the zoom.
- **#381** (PR #384) made the PDF preview follow a page zoom by sending `devicePixelRatio` with its bounds (007's surface); FR-010 checks it under this zoom.
- **#382** (PR #388) fixed the top bar from 901 to 1089 CSS px; FR-008 takes the layout down to 400.
- **008 FR-012** (the browser's own keys taken out of the page) is unchanged; the zoom keys are the app's own, as Ctrl/⌘ L is.
- **010 FR-001** (the macOS application menu's About item) is unchanged; the View menu gains three items.
- PR #387 was a throwaway prototype that turned on the web view's own zoom keys so the owner could try a zoom. It is not this design.

## Source Request

This feature was filed as GitHub issue #379, "Larger text in the app: text size, zoom and scaling on each OS (follow-up to #363)".

**The issue, as filed:**

> ## Report (2026-12-05)
>
> > it didn't address everything I was talking about and I was never asked about my questions about scaling before the PR was created. [...] Other OSes seem to have a way to change the text size that might make it easier to read (I did not check) but on macOS the only way to get larger text in the app is by changing the display resolution, from what I can tell.
>
> Follow-up to #363. #377 (merged) widened the page with the window, up to `--page-max: 100rem` (1600px at the default text size), made the caliber column wrap instead of truncating, and moved widths to rem and breakpoints to em so they follow a larger default text size. The scaling questions in #363's report and its direction comment were not put to the maintainer before #377 was built, and are still open.
>
> ## What's known
>
> - The app has no zoom or text size control of its own: Tauri's zoom hotkeys aren't enabled, and the only zoom in the frontend is the document preview's.
> - macOS: per the maintainer, the only way to get larger text in the app is a scaled display resolution, which enlarges everything on the screen, not just the app. Not checked: whether WKWebView follows any macOS text size setting.
> - Windows and Linux: not checked. Windows has an accessibility text size setting and GNOME has a text scaling factor; whether WebView2 and WebKitGTK apply them to the app is unverified.
>
> ## To decide (maintainer, before anything is built)
>
> 1. How a user gets larger text in the app on each OS: rely on each OS's own settings, add an in-app zoom or text size (for example Ctrl/Cmd + and -, a View menu item, a setting that persists), or both.
> 2. Whether the content should scale up with the window past some width, rather than only widen to a cap.
> 3. Whether #377's 1600px cap stays, changes, or goes, once larger text is possible.
>
> ## Done when
>
> - Each OS is checked first, with what its own text size settings do to the app today.
> - The options go to the maintainer with screenshots at a few window widths and text sizes, and a build or branch to try, before an implementation PR is opened.

**The decisions, from the issue's comment of 2026-12-05:**

> Decisions (the maintainer, 2026-12-05), after checking each OS:
>
> - Today, Windows' Text size and GNOME's Large Text already zoom the whole app; on macOS nothing but a scaled display resolution makes the app's text larger (the Accessibility Text size slider has no effect on it).
> - **Larger text:** keep the OS settings working and add an in-app zoom: Ctrl/Cmd + (and =), Ctrl/Cmd − and Ctrl/Cmd 0, View › Zoom In / Zoom Out / Actual Size on macOS, remembered per computer. Not Tauri's built-in zoom hotkeys (not remembered, 20–1000% range, page-callable permission).
> - **Zoom range:** 100–200%, no shrinking below 100%.
> - **Minimum window:** stays 800×600, so the layout must hold down to 400 CSS px wide (800 at 200%).
> - **No scaling with the window** past the page's width cap.
> - **The width cap stays** at `--page-max: 100rem`; it scales with any zoom.
> - Fixed first, separately: #381 (the PDF preview under a page zoom) and #382 (the top bar from 901 to 1089px).

**The owner's words, 2026-12-05:** "start 379", and on the recommendation: "recommended. zoom range 100-200%, no shrinking below 100."

**A later comment on the issue, 2026-12-05:**

> #381, the PDF preview under a page zoom, is fixed in https://github.com/exodious/HoploDex/pull/384. The page now sends its `devicePixelRatio` with the preview's bounds, and Rust scales them by `devicePixelRatio / scale_factor`, which is the page zoom. Checked under GNOME text scaling (`GDK_DPI_SCALE` 1.25 and 1.5) and Windows' Text size 150% and display scale 125%. An in-app zoom changes `devicePixelRatio` the same way, so the preview should follow it too. The in-app zoom's own E2E should still check the preview once it lands.
>
> Still open here: the in-app zoom itself, and the layout down to 400 CSS px. #382 (the top bar from 901 to 1089px) is separate.
