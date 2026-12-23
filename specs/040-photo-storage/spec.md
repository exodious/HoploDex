# Feature Specification: How a Database Stores Photos

**Created**: 2026-12-10

**Status**: Approved on 2026-12-10

**Input**: GitHub issue #418, "Ask how photos are stored and what details they keep, the first time one is added". The issue and the owner's decisions are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Why

Photos are stored exactly as added today. At about 0.6 MiB each, 500 photos take about 0.3 GB instead of 1.28 GB. Photos can also carry the place they were taken, which often reveals the owner's home, and they take it with them when exported. HoploDex shows none of these details itself.

Today a photo with a video appended to it is also stored whole, video included, and exported with it: the add path checks only the first bytes and saves the file's bytes unchanged.

## Terms

- **Answers**: the database's two settings, *photo size* (**Full size** or **Smaller copies**) and *details saved inside photos* (**Remove all**, **Remove location only** or **Keep all**).
- **Question**: the dialog that asks for the answers.
- **Details**: what a photo carries beside its picture: location, date and time, camera make, model and serial number, software, author, copyright, captions, an embedded preview, a depth map and an HDR gain map.
- **Still**: the picture itself, without any video appended to the file.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Choose How the Database Stores Photos (Priority: P1)

A collector adds a photo to a database that has never been asked. HoploDex asks, once, how photos are to be stored and what to do with the details saved inside them, then adds what was chosen.

**Why this priority**: It is the request itself; nothing else applies until it is answered.

**Independent Test**: Add a photo to a new database by the file chooser and by drag-and-drop, answer or cancel the question, and check what is stored.

**Acceptance Scenarios**:

1. **Given** a database with no answers and no photos, **When** the collector adds a photo of any size with the file chooser or by drag-and-drop, **Then** the question appears, nothing is preselected, "Add photo" is disabled until both are answered, and nothing is stored before that.
2. **Given** the question is up for a batch of photos, **When** the collector answers both and presses "Add photo", **Then** the answers are saved, every photo of the batch is added under them, and it isn't asked again.
3. **Given** the question is up, **When** the collector cancels, **Then** no photo is stored and no answer is saved.
4. **Given** a database that has photos and no answers, **When** the next photo is added, **Then** the question also says that photos already in the database are not changed, and they stay byte for byte as they were.
5. **Given** the answers were saved, **When** the database is closed and opened again, **Then** they are still in force, as they are on any computer that opens the database file.

---

### User Story 2 - Store Full Size or Smaller Copies (Priority: P1)

With **Full size** a photo is kept as it is; with **Smaller copies** a large photo is stored as a smaller one.

**Why this priority**: It is what keeps a large collection small, while full detail stays an option for insurance and for reading markings.

**Independent Test**: Add photos on each side of each limit under each answer and compare what is stored with what was added.

**Acceptance Scenarios**:

1. **Given** "Full size", **When** a photo of any size is added, **Then** nothing is resized or re-compressed.
2. **Given** "Smaller copies", **When** a photo within both 3200 px on the long side and 1.5 MiB is added, **Then** its pixels are stored untouched.
3. **Given** "Smaller copies", **When** a photo over 3200 px on the long side, or over 1.5 MiB, is added, **Then** a copy of at most 3200 px is stored: JPEG at quality 85, upright, with the colour profile kept and transparency put on white, and the original is stored nowhere.
4. **Given** "Smaller copies" and a photo over a limit whose copy comes out no smaller, **When** it is added, **Then** the original is kept, with the details answer still applied.
5. **Given** a photo taken with the camera turned, **When** it is added under either answer, **Then** its thumbnail is upright.

Examples under "Smaller copies":

| Photo added | Within 3200 px? | Within 1.5 MiB? | Stored |
|---|---|---|---|
| 12 MP camera photo, 4032×3024, 3 MiB | no | no | a 3200×2400 copy, usually under 1 MiB |
| PNG screenshot, 3200 px long side, 4 MiB | yes | no | a JPEG copy at the same pixel size |
| JPEG quality 100, 2000 px, 1.86 MiB (measured) | yes | no | a copy at the same pixel size, 0.33 MiB |
| JPEG quality 100, 2000 px, 1.49 MiB (measured) | yes | yes | as it is |
| JPEG saved from a messaging app, 1600×1200, 0.4 MiB | yes | yes | as it is |

---

### User Story 3 - Keep or Remove the Details Saved Inside Photos (Priority: P1)

The collector decides whether the location and the other details a photo carries are stored with it.

**Why this priority**: A photo's location often reveals the owner's home, and it leaves with the photo when it is exported.

**Independent Test**: Add a photo that carries every kind of detail under each answer, and search what is stored for each.

**Acceptance Scenarios**:

1. **Given** "Full size" and "Keep all", **When** a photo with nothing appended is added, **Then** it is stored byte for byte.
2. **Given** "Full size" and "Remove all", **When** a photo is added, **Then** it stores no details, with identical pixels, upright as before.
3. **Given** "Full size" and "Remove location only", **When** a photo is added, **Then** no location is stored anywhere in the file, date, camera and an HDR gain map are kept, and the pixels are identical.
4. **Given** a smaller copy, **When** the answer is "Keep all" or "Remove location only", **Then** the copy carries date, camera and captions, with location only under "Keep all"; under "Remove all" it carries none of them.
5. **Given** a photo whose location or details can't be removed safely, **When** it is added, **Then** it is refused and nothing is stored.

---

### User Story 4 - Never Store a Video (Priority: P1)

A photo can have a video appended to it. HoploDex keeps the photo's own still image and leaves the video out.

**Why this priority**: The owner doesn't want videos stored in the database.

**Independent Test**: Add photos with a video appended in each known way, under every pair of answers, and search what is stored for the video.

**Acceptance Scenarios**:

1. **Given** any answers, "Full size" and "Keep all" included, **When** a photo with an appended video is added, **Then** no video is stored, the still keeps identical pixels unless the size answer makes a smaller copy, and the file's note that it carries a video is cleared.
2. **Given** "Smaller copies" and a still within 1.5 MiB whose video takes the file over it, **When** it is added, **Then** the still is not re-compressed.
3. **Given** a photo with a gain map or depth map before its video, **When** it is added, **Then** that still picture stays or goes as the answers say.

---

### User Story 5 - Change the Answers in Database Settings (Priority: P2)

Database settings shows both questions and can change them, or answer them before the first photo.

**Why this priority**: The question is asked once, so there must be a way back to it.

**Independent Test**: Open Database settings with neither, one and both answered, change them, and check stored photos are unchanged.

**Acceptance Scenarios**:

1. **Given** a question not yet answered, **When** Database settings is open, **Then** it shows "Not chosen yet" and dashed option borders.
2. **Given** only one question answered there, **When** the next photo is added, **Then** the dialog opens with that one already selected.
3. **Given** answers are changed, **When** photos are looked at, **Then** every stored photo is as it was, and the change applies to photos added afterwards.

---

### Edge Cases

- A photo over 15 MiB is still refused, as picked, whatever the answers.
- A photo with a video appended is measured against 1.5 MiB without its video.
- A dropped file refused because nothing was answered yet is added after the answer, once.
- A PNG's compressed text block that holds location can't be edited in place, so the whole block is removed.
- A camera maker's private data is kept with "Remove location only" and is not searched for location.
- A smaller copy never carries an HDR gain map or depth map, whatever the details answer.
- A malformed or over-pixel image is refused as before, whatever the answers.
- Data appended after the picture that is not an attached still picture is left out, under every answer.

## Requirements *(mandatory)*

### Functional Requirements

**The question**

- **FR-001**: The first photo added to a database whose answers aren't both set MUST be preceded by the question, whatever the photo's size, for the file chooser and drag-and-drop alike. Nothing is stored until both are answered. A batch is asked once.
- **FR-002**: The question is one dialog, "How should this database store photos?", sized to its content. Nothing is preselected, and "Add photo" is enabled once both are answered.
- **FR-003**: Under "Photo size" it offers **Full size** ("As added. The most detail for markings and insurance.") and **Smaller copies** ("Photos over 3200 pixels on the long side, or over 1.5 MiB, are stored as smaller copies.").
- **FR-004**: Under "Details saved inside photos", with the hint "A photo can record where it was taken, which often reveals your home, and also when and with which camera.", it offers **Remove all** ("Location, date, camera and the rest."), **Remove location only** ("Keeps date, camera and the rest.") and **Keep all** ("Location included.").
- **FR-005**: Its introduction reads "This applies to every photo you add from now on.", and for a database with photos adds "Photos already in this database are not changed." Its footer note reads "You can change both later in Database settings. Your own files aren't changed."
- **FR-006**: Cancel MUST cancel the whole add: no photo is stored and no answer is saved.

**Database settings**

- **FR-007**: Database settings MUST show both questions with the same options and no "Ask". They can be answered there before the first photo. A question not yet answered shows "Not chosen yet" and dashed option borders. If only one was answered there, the question dialog opens with that one already selected. The two sit under the heading "Photos". While a question is unanswered the line "Choose here, or HoploDex asks when you add the next photo." shows; once answered, "Applies to photos added from now on. Photos already stored aren’t changed."
- **FR-008**: The answers MUST be saved in the database and used for every later photo. A database from an earlier version starts with neither. Changing them counts toward the next backup. A change applies to photos added afterwards; photos already stored are never changed.

**Videos**

- **FR-009**: No video MUST be stored, under any answers. The photo's own still image, its key frame, is kept without re-compressing it, and the details and size answers then apply to that still.
- **FR-010**: Still pictures attached to the still (HDR gain map, depth map) stay as the answers say. Anything else appended after the picture, JPEG or PNG, is left out, and the file's note that it carries a video is cleared.

**Photo size**

- **FR-011**: With **Full size**, nothing is resized or re-compressed.
- **FR-012**: With **Smaller copies**, a photo within both 3200 px on the long side and 1.5 MiB (measured without any video) is stored with its pixels untouched.
- **FR-013**: With **Smaller copies**, a photo over either limit is stored as a copy of at most 3200 px on the long side: JPEG quality 85, upright, colour profile kept, transparency put on white. If the copy comes out no smaller than the original, the original is kept. The details answer applies either way.
- **FR-014**: The 15 MiB limit stays, on the file as picked.

**Details saved inside photos**

- **FR-015**: The details answer applies at any size. The colour profile and the upright rotation always stay.
- **FR-016**: **Remove all** MUST cut out, without re-compressing, location, date and time, camera make, model and serial number, software, author, copyright, captions, the embedded preview, depth map and HDR gain map (the HDR effect is lost). A smaller copy carries none of it.
- **FR-017**: **Remove location only** MUST blank location where it sits and keep everything else, including date, camera, depth map and HDR gain map. A smaller copy carries date, camera and captions, with location blanked. A PNG compressed text block holding location is removed whole. A camera maker's private data is kept and not searched. Content credentials (C2PA, in a JPEG's APP11/JUMBF boxes or a PNG's `caBX` chunk) can record a location, so they are removed without being searched.
- **FR-018**: **Keep all** MUST store the file byte for byte, apart from any video. A smaller copy carries date, camera, location and captions; a JPEG's comments are captions, and go into one comment block. Limits, for any smaller copy that carries these: comment and caption text past 65,533 bytes is dropped; so are a PNG `eXIf` over 65,527 bytes, PNG XMP over 65,504 bytes, XMP that can't be walked and JPEG extended XMP; and a smaller copy of a PNG doesn't carry camera data or IPTC kept in a hex-encoded text block.
- **FR-019**: A smaller copy never carries an HDR gain map or depth map.
- **FR-020**: A file whose location or details can't be removed safely MUST be refused, never stored with them. The refusal reads "{name}: HoploDex couldn't remove the details saved inside this photo, so it wasn't added." One limit: refuse a photo with more than 8 camera-data directories under **Remove location only**, with the existing can't-remove-the-details message.
- **FR-023**: One PNG's compressed text blocks MUST be inflated to at most 1 MiB (1,048,576 bytes) in all. Text past that is removed: a block that could hold location is removed under **Remove location only**, and a smaller copy doesn't carry it. A photo stored as it is under **Keep all** is unaffected.
- **FR-024**: Under **Remove location only**, the value bytes handled in one piece of camera data MUST NOT exceed twice its length; past that the photo is refused as in FR-020.

**Thumbnails**

- **FR-021**: Thumbnails of new photos MUST be turned upright.

  _Amended 2026-12-21 ([#449](https://github.com/exodious/HoploDex/issues/449)): the full photo of a still PNG with a rotation tag is also shown upright, as a turned copy made when it is viewed; the stored photo is unchanged. For the largest such photos this takes about 8 seconds (measured 7.0 to 8.2 s), past the 1 s action budget, with the thumbnail showing meanwhile._

**Data handling**

- **FR-022**: A declined original, and removed details, MUST only ever be held in memory: never written to the database, a temporary file, a cache or a log. The user's own files are not changed or deleted.

### Key Entities

- **Collection settings** (existing, one per database): gains *photo size* and *photo details*, each empty until answered.
- **Photo** (existing): what is stored of it now depends on the two answers. No field is added.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: No stored photo, added under any answers, holds an appended video.
- **SC-002**: A photo added under "Remove location only" or "Remove all" holds no location anywhere in its file.
- **SC-003**: 500 photos stored as smaller copies take about 0.3 GB, against 1.28 GB as added.
- **SC-004**: Adding a photo, downscaling and re-encoding included, is measured against the 1 s action budget.
- **SC-005**: Changing an answer changes no stored photo.
- **SC-006**: Existing limits and refusals (type, size, pixel count, 50 per record) behave as before.

## Assumptions

- Thumbnails of photos taken with the camera turned are likely sideways today (found by reading the code, not yet reproduced).
- A copy of a 15 to 50 MP firearm photo averaged 0.6 MiB (0.26 to 0.91) across four freely licensed samples.

## Out of Scope

- Shrinking, or removing details from, photos already stored (a possible later feature).
- Document attachments.
- Videos already stored inside photos stay, as stored photos are never changed.
- Photos copied by restore-from-backup or import-from-database: they are copied as stored, details included.

## Relationship to Other Specs and Issues

- **001 FR-007** (photos and their limits) is unchanged apart from what is stored of an accepted photo (FR-011 to FR-020). **001 FR-008** (thumbnails) and **006 FR-007a** (accessory photos) are unchanged apart from FR-021.
- **003** (databases, backups): the answers live in the database, so they travel with it and with its backups.

## Source Request

This feature was filed as GitHub issue #418, "Ask how photos are stored and what details they keep, the first time one is added".

**The issue, as filed:**

> Photos are stored exactly as added. Modern camera photos are often several MB each, so a collection with many photos grows large quickly. Photos also carry details inside the file, such as where they were taken, which often reveals the owner's home.
>
> ## Proposal
>
> The first time a photo is added to a database, whatever its size, ask two questions in one dialog: how photos should be stored (full size, or smaller copies), and what to do with the details saved inside them. The answers are per-database settings, changeable later in Database settings. Photos already in the database are not changed, and the dialog says so. A database that already has photos asks the next time a photo is added.
>
> Full resolution matters for insurance records and for reading markings, so full size stays an option.
>
> ## Settled
>
> - Smaller copies: up to 3200 pixels on the long side, quality 85.
> - The existing per-photo size limit stays as it is.
> - Thumbnails of portrait photos are turned upright.
>
> The remaining details are worked out in the spec below.

**The owner's decisions while the spec was drafted, 2026-12-10:**

> I think the user should be asked if they want metadata kept

> The first time a photo is added of any size, it needs to ask both questions. Existing photos stay as they are - we can entertain an optimization and (optional) metadata stripping feature some other time. If a database already has photos, ask the question the next time a photo is added. It should say that existing photos are unaffected.

> For photos, but what does Ask mean on D4? What happens if the choice is changed back to Ask? It implies per photo at least to me, so I think it may be confusing

> N4 stored as they are but the metadata question still applies. If the photo size fits within the file size limits why would we decompress it which would just make the picture worse?

> N5 because a 3200 px image can be larger than 1.5 then I don't see why we'd remove the 1.5 limit

On videos inside photos:

> I don't want to store videos in the database

> If the user adds a Live Photo it should use the designated key frame as a still image

The owner's other answers, each after what it was asked about:

> The large photo spec, recommended except: I'm confused by D4 and D5. D3 I think the user should be asked if they want metadata kept

(The recommendations that stood: copies of up to 3200 px at quality 85, the existing per-photo limit kept, and sideways thumbnails fixed here.)

On one dialog or two:

> one dialog but try and minimize the dead white space at the bottom.

On the choices for the details:

> the three way choice. I can see someone wanting to keep the date/time and camera info but not the location.

On whether the details question applies to photos of any size:

> yes any size. My answer to N2 should apply here as well if they only strip the location I'd expect the HDR to remain

("N2" is the three-way choice above.)

On photos already within the limits:

> no recompression if it fits within the limits

On Database settings:

> the settings should show the questions without Ask, but if a choice hasn't been made yet they should be able to set it there if they want to. Will need some visual indicator that no choice has been made yet.

On Cancel:

> cancel should cancel the add photo operation not a way to not answer the question

On the Database settings wording and the refusal message (FR-007, FR-020), asked while planning:

> Use the proposed refusal message, the Photos heading, and keep both lines under the questions.

On a limit for a PNG's compressed text (FR-023), asked at review:

> Use a 1 MiB total budget for compressed text in one PNG; text past it is removed.

On camera data in a PNG's hex-encoded text block (FR-018), asked at review:

> Record it as a limit beside FR-018: a smaller copy of a PNG doesn't carry camera data or IPTC kept in a hex-encoded text block.

On a JPEG's comments in a smaller copy (FR-018), asked at review:

> a smaller copy carries a JPEG's comments in one comment block, cut at 65,533 bytes.

On camera data whose values overlap (FR-024), asked at review:

> Use a budget of 2 times the camera data's length; past it, refuse the photo with the existing can't-be-removed-safely message.

On camera data with many directories (FR-020), asked at the security review:

> Refuse a photo with more than 8 camera-data directories under Remove location only, with the existing can't-remove-the-details message.

On content credentials (FR-017, SC-002), decided at review:

> drop C2PA blocks (JPEG APP11/JUMBF, PNG caBX) under Remove location only without searching them, per SC-002
