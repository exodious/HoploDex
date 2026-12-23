# Feature Specification: Photo Slideshow

**Feature Branch**: `fm/hoplodex-015-photo-gallery`

**Created**: 2026-12-01

**Status**: Final

**Input**: GitHub issue #15, "Photo gallery for browsing the collection", as the owner redirected it on 2026-12-01: a slideshow of the collection's photos, one at a time in random order, that can also be moved through by hand, with a caption of an item's details and a way to its record page; with an option to also show accessory photos. The issue and the owner's words are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-12-01

The first round of questions proposed a grid of photo tiles. The owner's reply (quoted under [Source Request](#source-request)) replaced it with a slideshow. The second round asked 16 questions about the slideshow. The owner's reply, in full:

> Slideshow: 5C. 1B. 7B. 8 I was thinking more like an overlay in one corner like you used to have on music videos back when those were a thing. Some text drawn on top but with something clickable to open the record. The text color would have to account for what was underneath so that it's legible. 9C only pause if actually opening the record. Navigation should take them back. 10A but omit caliber, include the year and country if available. 11B. Otherwise recommended

Below is each question with the text of the chosen option, quoted as it was asked, without its letter or its "(recommended)" mark. The `.png` names are mockups shown with the questions; they aren't part of the repository.

- Q1: Where is it started from? → **B**: "a "Slideshow" button on the Collection page only. It starts at once."
- Q2: A firearm with several photos? → **A**: "every photo is in the show. Question 13 keeps one item's photos apart."
- Q3: Firearms with no photos? (the issue's question) → **A**: "skipped. If there is nothing at all to show, a message says so."
- Q4: The transition? → **A**: "crossfade, about 0.8 s." Asked with it: "In every option it isn't adjustable, manual moves use it too, pressing again moves on without waiting for it, and with the computer's "reduce motion" setting on, photos change with no animation."
- Q5: Time on each photo? → **C**: "as A, but remembered on this computer." Option A read: "8 s, changeable to 5 / 8 / 15 / 30 s in an Options menu (`06-options.png`), kept until the database closes."
- Q6: What is on screen? → **A**: "the photo alone. Back, forward, Pause, Details, Options and Close appear when you move the pointer or press a key, then fade."
- Q7: How big? → **B**: "as A, plus a "Full screen" button and the F key for true full screen. This needs a new window permission, a small addition to the attack surface." Option A read: "fills the app window. Maximize the window for a big view." Asked with it: "In every option: the back button or ← shows the photo you just saw; the forward button or → goes forward again, then on to new ones. Moving by hand restarts the time for that photo." The questions' introduction also said: "The slideshow itself is dark in light and dark themes, and shows each photo whole, never cropped (say if not)."
- Q8 (under "The details overlay"): What does it look like? → none of the three options. The owner: "I was thinking more like an overlay in one corner like you used to have on music videos back when those were a thing. Some text drawn on top but with something clickable to open the record. The text color would have to account for what was underneath so that it's legible."
- Q9: Does opening it pause the show? The question went on: "It opens on a click on the photo, the I or Enter key, or the Details button." → **C**: "no; the show goes on and the overlay follows each photo." The owner added: "only pause if actually opening the record. Navigation should take them back." Asked with it: "In every option: Space pauses and plays; ← → still move with the overlay open; Esc closes the overlay first, then the slideshow. Back from a record you opened returns to the slideshow on the same photo, paused. Say if you want other keys or another behavior."
- Q10: Which details? → **A**, changed by the owner: "10A but omit caliber, include the year and country if available." Option A read: "firearm: name (make, model, nickname), type, cartridge, caliber, action. Accessory: name, kind, cartridge or caliber, "Mounted on". Blank fields are left out; disposed items are tagged." The question said: "Neither option shows the serial number, value, insurance, acquisition, disposition or notes, since someone may be watching with you. If you want any of these, say so."
- Q11: Accessory photos? The question went on: "Every accessory with photos counts, mounted or not, each as its own item." → **B**: "the same, but remembered on this computer." Option A read: ""Accessory photos: Hide / Show" in the Options menu (`06-options.png`), off at first, kept until the database closes." The question ended: "Changing any option during the show starts a new random round."
- Q12: Disposed firearms and accessories? (the issue's question) → **B**: "hidden by default, with "Disposed: Hide / Show" in the Options menu, kept until the database closes."
- Q13: The minimum gap before the same item comes up again: counted how? (the issue's question) → **A**: "in photos: 10 other photos. If there aren't enough other items for that, the gap is as long as they allow, and never twice in a row. Pausing and skipping don't distort it. It also holds across a reshuffle."
- Q14: "If one item has many more photos than the rest, only its photos may be left in a round." → **A**: "never twice in a row wins. The round ends early and a new one starts, so some of that item's photos wait for a later round. If only one item has photos, they simply follow each other." Option B, not chosen, read: "every photo is shown in every round; the gap shrinks as needed, even to back to back."
- Q15: The idle lock while the show plays? → **A**: "unchanged. With the defaults, the database locks after 10 minutes of watching without input. You can set a longer idle time in Database settings (up to 240 minutes)." The question said: "In either case HoploDex doesn't hold off the computer's screen saver or sleep, which would need a new native dependency."
  _Amended by [spec 043](../043-lock-per-computer/spec.md): the idle time is this computer's setting, at most 30 minutes._
- Q16: Does it follow the Collection page's search and filters, including the photo filter (#14)? → **A**: "no. It always draws from everything with photos, narrowed only by its own options."

## Terms

- **Item**: a firearm or an accessory. Each is its own item, an accessory mounted on a firearm included.
- **Included photos**: every photo of every item the slideshow's options let in (FR-002, FR-005, FR-006).
- **Round**: one random pass through the included photos, in which no photo comes up twice.
- **Gap**: how many other photos must be shown before another photo of the same item.
- **Caption**: the details overlay, text drawn over the photo in a corner.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Watch the Collection as a Slideshow (Priority: P1)

A collector starts a slideshow that shows one photo at a time, moves to the next with a crossfade after a delay, and shows them in random order without showing the same firearm again too soon, until the round runs out; then it reshuffles and starts over.

**Why this priority**: It is the request itself; on its own it is a usable feature.

**Independent Test**: With a controllable clock and random source, run a whole round and the next one, and check the order against the gap rule.

**Acceptance Scenarios**:

1. **Given** a collection with firearms that have photos and firearms that have none, **When** the collector presses "Slideshow" on the Collection page, **Then** the slideshow fills the app window at once with one photo, whole, on a dark background, and playing; no firearm without photos ever appears.
2. **Given** the slideshow is playing, **When** the time per photo has passed since the photo came on screen, **Then** the next photo replaces it with a crossfade.
3. **Given** the computer's "reduce motion" setting is on, **When** a photo changes, **Then** it changes with no animation.
4. **Given** 12 firearms with 3 photos each, **When** a whole round plays, **Then** every one of the 36 photos is shown exactly once, and at least 10 other photos come between two photos of the same firearm.
5. **Given** the end of a round, **When** the show goes on, **Then** a new random round starts, and the gap holds between the last photos of one round and the first of the next.
6. **Given** 3 firearms with photos, **When** the show plays, **Then** at least 2 other photos come between two photos of the same firearm.
7. **Given** one firearm has 10 photos and two others have 1 each, **When** the show plays, **Then** the same firearm is never shown twice in a row; a round ends early when only photos that would break the gap are left.
8. **Given** only one firearm has photos, **When** the show plays, **Then** its photos follow each other, each once per round.
9. **Given** disposed firearms with photos, **When** the show plays, **Then** they don't appear; **When** the collector chooses "Disposed: Show" in Options, **Then** a new round starts that includes them.
10. **Given** no included photo exists, **When** the slideshow opens, **Then** a message says there are no photos to show, and Options and Close work.
11. **Given** the collector chose 15 seconds in Options, **When** HoploDex is closed and opened again and the slideshow started, **Then** each photo stays 15 seconds.
12. **Given** the Collection page is searched or filtered, **When** the slideshow starts, **Then** it draws from every included photo, whatever the search and filters.
13. **Given** the slideshow is playing and no key, pointer or touch input arrives for the idle lock's time, **When** that time passes, **Then** the database locks as it does anywhere, the slideshow is gone from the screen, and the window is no longer in the full screen the slideshow started.

---

### User Story 2 - Move Through It by Hand (Priority: P1)

The collector goes forward or back without waiting for the delay, with buttons or keys, pauses, and can go to true full screen.

**Why this priority**: The owner asked for it; without it the collector is tied to the delay.

**Independent Test**: Go forward and back with the buttons and with the keys, and check which photo shows each time.

**Acceptance Scenarios**:

1. **Given** a photo on screen, **When** the collector presses → or the forward button, **Then** the next photo comes up without waiting for the delay, and its time starts over.
2. **Given** the collector has seen photos A, B and C, **When** they press ← twice and then → three times, **Then** they see B, A, B, C and then a new photo.
3. **Given** the first photo of a slideshow, **Then** there is nothing to go back to: the back button is disabled and ← does nothing.
4. **Given** the slideshow is playing, **When** the collector presses Space or the Pause button, **Then** the show stops on that photo until they press Space or Play; moving by hand while paused stays paused.
5. **Given** the pointer and keyboard are still, **Then** only the photo is on screen (and the caption, if it is up); **When** the pointer moves or a key is pressed, **Then** the controls appear, and fade after about 3 seconds unless one has keyboard focus, the pointer is on one, or the Options menu is open.
6. **Given** the controls, **When** the collector uses only the keyboard, **Then** every control can be reached and operated, and Space or Enter on a focused button activates that button and does nothing else.
7. **Given** the slideshow, **When** the collector presses F or the "Full screen" button, **Then** the window goes to true full screen, and again returns it; **When** they leave the slideshow while in the full screen it started, **Then** the window leaves full screen.
8. **Given** the slideshow, **When** the collector presses Esc with the caption down, or the Close button, **Then** the slideshow closes to the Collection page as they left it.

---

### User Story 3 - See What a Photo Is, and Open Its Record (Priority: P1)

With a click or a key press, the collector brings up a caption in a corner with a few details about the item, and goes from there to its record page and back.

**Why this priority**: Without it the slideshow can't be used to get anywhere.

**Independent Test**: Bring up the caption, check its details, open the record, and go back.

**Acceptance Scenarios**:

1. **Given** a photo on screen, **When** the collector clicks the photo, presses I or Enter, or presses the Details button, **Then** a caption appears in the bottom left corner, drawn over the photo; the show goes on.
2. **Given** the caption is up, **When** the photo changes, **Then** the caption shows the new photo's item, never the previous one's.
3. **Given** the caption is up, **When** the collector clicks the photo, presses I or Enter or the Details button again, or presses Esc, **Then** the caption goes away; the slideshow stays.
4. **Given** a firearm with every field filled in, **Then** its caption shows its name (make, model and nickname), type, cartridge, action, year of manufacture and country of manufacture, and an "Open record" control; it shows no caliber, serial number, value, insurance, acquisition, disposition or notes.
5. **Given** an accessory with a cartridge, mounted on a firearm, **Then** its caption shows its name, kind, cartridge and "Mounted on" with that firearm's name.
6. **Given** a record with blank fields, **Then** the caption leaves them out, with no empty lines or labels.
7. **Given** a disposed item, **Then** its caption is tagged "Disposed".
8. **Given** a light photo, a dark one, or one that is part light and part dark under the caption, **Then** the caption's text stays readable.
9. **Given** the slideshow is playing with the caption up, **When** the collector opens the record, **Then** its record page opens; **When** they go back, **Then** the slideshow returns on the same photo, paused, with the caption up.
10. **Given** the collector opened a record from the slideshow and there deleted that photo, or disposed of that item while disposed items are hidden, **When** they go back, **Then** the slideshow shows another included photo, paused.

---

### User Story 4 - Include Accessory Photos (Priority: P2)

The collector chooses to see accessory photos too.

**Why this priority**: The owner asked for it after the issue was filed.

**Independent Test**: With accessories that have photos, turn the option on and off and check what the slideshow shows.

**Acceptance Scenarios**:

1. **Given** the option has never been set, **When** the slideshow starts, **Then** it shows no accessory photo.
2. **Given** accessories with photos, mounted and not, **When** the collector chooses "Accessory photos: Show" in Options, **Then** a new round starts that includes every one of them, each as its own item for the gap rule.
3. **Given** the collector turned accessory photos on, **When** HoploDex is closed and opened again, **Then** they are still on.
4. **Given** an accessory photo on screen, **When** the collector turns accessory photos off, **Then** another included photo replaces it, or the message of FR-004 if there is none.
5. **Given** the caption of an accessory, **When** the collector opens the record, **Then** the accessory's record page opens, and going back returns to the slideshow.

---

### Edge Cases

- Exactly one included photo: it stays on screen; nothing animates and there is nowhere to go.
- A photo that can't be read or shown (for example one too large to open, 001 FR-007): its place says it can't be shown, and the show goes on.
- Large photos: the time per photo counts from when the photo is on screen, not from when loading began. The previous photo stays up while the next one loads.
- Keys pressed faster than photos load: the show goes to the last photo asked for.
- Changing an option when the photo on screen is still included: it stays on screen.
- The collection has accessory photos only, or only disposed firearms have photos: the message of FR-004 shows, and the options that would include them are reachable.
- Locking (Ctrl+L, ⌘L, idle, sleep or screen lock) and closing the app work during the slideshow as everywhere.
- A small window: the caption and the controls don't cover each other's buttons.

## Requirements *(mandatory)*

### Functional Requirements

**Starting and what is included**

- **FR-001**: The Collection page MUST have a "Slideshow" button that opens the slideshow and starts it playing at once, with a new random order each time. No other page has one. The slideshow MUST NOT follow the Collection page's search, grouping, sort or filters.
- **FR-002**: Every photo of every included item MUST be in the slideshow, not only an item's thumbnail photo.
- **FR-003**: Items without photos MUST be skipped.
- **FR-004**: When there is no included photo, the slideshow MUST say that there are no photos to show, with Options and Close available.
- **FR-005**: Disposed firearms and accessories MUST be left out unless Options has "Disposed: Show". The choice starts at "Hide" and is kept until the database closes (a lock closes it).
- **FR-006**: Accessory photos MUST be left out unless Options has "Accessory photos: Show". With it, every accessory with photos is included, mounted or not, each as its own item. It starts at "Hide" and is remembered on this computer.
- **FR-007**: Changing any option during the show MUST start a new random round. The photo on screen stays if it is still included.

**Showing and moving**

- **FR-008**: The slideshow MUST fill the app window and show one photo at a time, whole and never cropped, on a dark background in both themes.
- **FR-009**: While playing, it MUST move on after the time per photo, counted from when the photo is on screen. The time is 8 s at first; Options offers 5, 8, 15 and 30 s; the choice is remembered on this computer.

  _Amended 2026-12-21 ([#449](https://github.com/exodious/HoploDex/issues/449)): a photo that takes more than 0.1 s to arrive is stood in for by its thumbnail; the time still counts from the photo itself._
- **FR-010**: Photos MUST change with a crossfade of about 0.8 s, not adjustable, for automatic and manual moves alike; a further move doesn't wait for it. With the computer's "reduce motion" setting on, there is no animation.
- **FR-011**: At rest only the photo (and the caption, if up) is on screen. Back, forward, Pause/Play, Details, Full screen, Options and Close MUST appear when the pointer moves or a key is pressed, and fade after about 3 s, but not while one has keyboard focus, the pointer is on one or the Options menu is open.
- **FR-012**: Back (button or ←) MUST show the photo shown before; forward (button or →) goes forward again through those, then on to new ones. Moving by hand restarts the time for the photo. Space or the button pauses and plays.
- **FR-013**: The "Full screen" button and the F key MUST toggle true full screen. Leaving the slideshow by any way (Close, Esc, opening a record, a lock, closing the database) MUST end the full screen the slideshow started. Full screen the window already had is left as it was.
- **FR-014**: Keys: ← and → move; Space pauses and plays; I and Enter show and hide the caption; F toggles full screen; Esc hides the caption if it is up, and otherwise closes the slideshow. On a focused button or in the Options menu, Space and Enter act only on that control. Keys with Ctrl, ⌘ or Alt are not the slideshow's.

**The random order**

- **FR-015**: The order MUST be random. A round never shows a photo twice. When a round has no photo left that can be shown next, a new round of all included photos starts.
- **FR-016**: The gap MUST be 10 other photos, or one less than the number of items with included photos if that is smaller. It is never shortened, and it holds across every new round, one started by changing an option included. With one item it is none, and its photos follow each other. It counts the photos the order brings up: going back and forward again, and pausing, don't change it.
- **FR-017**: When every photo left in a round belongs to an item that the gap rules out, the round MUST end there and a new one start. When every item has the same number of photos, no round ends early: each shows every photo.

**The caption and the record**

- **FR-018**: A click on the photo, I, Enter or the Details button MUST show or hide the caption: text drawn over the photo in the bottom left corner, with an "Open record" control. It doesn't pause the show; while up, it follows each photo. A new slideshow starts with it hidden.
- **FR-019**: The caption's text MUST stay legible over any photo: its color (light or dark) MUST be chosen from what is under it, with a soft shade of the opposite color behind it.
- **FR-020**: A firearm's caption MUST show its name (make, model, nickname), type, cartridge, action, year of manufacture and country of manufacture; an accessory's, its name, kind, cartridge and "Mounted on". Blank values are left out, and a disposed item is tagged "Disposed". It MUST NOT show the caliber, serial number, value, insurance, acquisition, disposition or notes, and nor may anything else on the slideshow screen.
- **FR-021**: "Open record" MUST open the item's record page, and the show is paused from then. Going back from the record, by its back link or Esc, MUST return to the slideshow on that photo, paused, with the caption as it was; if the photo is no longer included, on another one.

**Safety and limits**

- **FR-022**: The idle lock MUST be unchanged: watching is not input. HoploDex doesn't hold off the screen saver or sleep.
- **FR-023**: The slideshow MUST read photos only the way the record pages already do, adding no new way to read an image or any file. It changes nothing in the database.
- **FR-024**: Every control MUST have an accessible name and work from the keyboard (WCAG 2.1 AA); the photo's text alternative names the item and nothing more.

### Key Entities

- **Slideshow options**: time per photo and "Accessory photos", remembered on this computer and never part of a database; "Disposed", kept while the database is open. No collection data is added or changed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a collection of 10,000 items with photos, finding what is included and choosing the first photo takes under 1 s, and choosing each later photo under 100 ms.
- **SC-002**: At any time per photo, with ordinary photos, the next photo is loaded before it is due, so the screen is never empty between photos.
- **SC-003**: In any run of the order, no two photos of one item are closer than the gap (FR-016), over rounds and reshuffles, and no round repeats a photo.
- **SC-004**: The caption's text has a contrast of at least 4.5:1 against its shade over a pure black and over a pure white photo.
- **SC-005**: A collector can go from the Collection page to a shown item's record page and back to the same photo with the keyboard alone.

## Assumptions

These fill in what the questions didn't ask. None changes a chosen option.

- The same input that shows the caption hides it (click, I, Enter, Details), as well as Esc.
- A click anywhere on the slideshow that isn't a control counts as a click on the photo, the dark border beside it included.
- Opening a record leaves the full screen the slideshow started; going back doesn't re-enter it.
- "Country of manufacture" is shown when the record has one.
- "Mounted on" names the record the accessory is mounted on directly (006 FR-013).

## Relationship to Other Specs and Issues

- **001 FR-007 to FR-010** (photos and thumbnails) and **006 FR-007a** (accessory photos) are unchanged, as is the record pages' own photo viewer.
- **003** (idle lock and locking) is unchanged (FR-022).
- **021** (photo filter, #14): the slideshow doesn't use it (Q16).
- **007** (document preview) and **011** (Flatpak) are unchanged: the slideshow opens no document and reads no file.

## Source Request

This feature was filed as GitHub issue #15, "Photo gallery for browsing the collection".

**The issue, as filed:**

> New feature, not yet specified. Run it through `/speckit-specify`.
>
> ## Request (2026-09-26)
>
> A gallery view for browsing the whole collection by photo. It's separate from the photo view inside a firearm's record (FR-009/FR-010): the goal is browsing the collection, not viewing one record's images.
>
> - Selecting a photo shows an overlay with a few high-level details only (make, model, caliber, etc.), and a way to go from the overlay to the full record.
> - A mode that cycles through photos on its own, in random order. A hard-coded minimum period must pass before the same firearm's photo can come up again (at the least, never twice in a row) until the list runs out. Then it reshuffles and starts over.
>
> ## Open questions for the spec
>
> - How are firearms with no photos handled: skipped, or shown with the generic FR-009 thumbnail?
> - Do disposed firearms appear?
> - Which details does the overlay show beyond make, model and caliber?
> - Is the recurrence period counted in photos or in time?
> - How does it relate to the photo-presence filter (#14), the natural entry point into this view?
>
> A new screen, so add it to the screenshot walk in `e2e/screenshots/screens.e2e.ts`.
>
> ---
> _Generated by [Claude Code](https://claude.ai/code)_

**The owner's words, 2026-12-01:**

> Pull the 0.3.0 items into 0.2.0 and add them to the queue

> The photo gallery issue predates accessories I think. It should include an option to also display accessory photos

The issue was filed on 2026-09-26, before accessories existed (spec 006).

**The owner's words, 2026-12-01, on a first set of mockups that showed a grid of photo tiles:**

> That gallery isn't really what I had envisioned. What is shown just looks like the tile view with less detail. I guess I was thinking more of a slideshow that shows a single image at a time, with some transitions to the next image? And to be able to advance through it to the next, skipping the delay, with forward / back navigation buttons, or key presses for the same. And a click (or a key press) to bring up an overlay of some details about the item, with a way to go to the record page.

The owner's answers to the second round of questions are under [Clarifications](#clarifications).
