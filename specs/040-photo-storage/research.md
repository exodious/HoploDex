# Research: How a Database Stores Photos

## §1 Where the answers live

**Decision**: two nullable columns on the single `collection_settings` row, `photo_size` and `photo_details`, each with a `CHECK` on its values. NULL is "not chosen yet".

**Rationale**: they are per-database settings like the lock and review settings beside them, so they travel with the file and its backups (spec FR-008).

**Alternatives**: `machine.json` (rejected: per computer, not per database); a settings key-value table (rejected: nothing else uses one).

## §2 Asking the question

**Decision**: the backend refuses an add with `PHOTO_STORAGE_UNDECIDED`, whose details carry the two answers as saved and whether the database has photos. The page shows the dialog, saves both answers with `update_photo_settings`, and sends the refused add again, then the rest of the batch.

**Rationale**: the backend enforces that nothing is stored before the answers (spec FR-001). One refusal carries all the dialog needs, so no command only reads them. A dropped path is checked for the answers before its drop is taken, so the same drop can be added afterwards. That refusal holds the session's fresh drops, and saving the second answer renews them once for another two minutes, since the question can stay open longer than a drop lives. A chosen file's owner, limits and type are checked first, so a file that can't be added doesn't raise the question.

**Alternatives**: the page reading the settings before each add (rejected: the rule would live only in the page).

## §3 Rewriting the files

**Decision**: a small module of our own that walks JPEG segments and PNG chunks, with bounds checks, and cuts or overwrites bytes. No crate new to the build (`flate2`, already in it, inflates a PNG's compressed text).

**Rationale**: removing or blanking details must not re-compress the picture (spec FR-016, FR-017). The crates looked at either only read metadata or don't cover XMP, IPTC and the pictures listed after a JPEG together.

**Alternatives**: decode and re-encode (rejected: re-compresses); an image-metadata crate (rejected: another dependency for a part of the work).

## §4 JPEG

- **Remove all**: kept are the segments that draw the picture (JFIF's APP0 without its thumbnail, the ICC profile, Adobe's APP14, the coding tables, frames and scans) and, when the picture is turned, camera data holding only the orientation.
- **Remove location only**: blanked in place, so no offset moves: the camera data's GPS directory (its entries and the values they point to); XMP's GPS properties and its city, state, country and location properties; IPTC's content location, city, sub-location, state and country datasets. Each attached still is treated the same way, and so is the embedded preview of any camera data, wherever that is carried. Comments and the camera maker's private data are kept. APP11 JUMBF boxes, where content credentials (C2PA) are kept, are zeroed whole without being searched, so that no offset moves.
- **Refused**: a location that is announced but can't be followed (a directory or value outside its segment), or XMP that mentions location and can't be walked, or camera data with more than 8 directories (spec FR-020).

## §5 PNG

- **Remove all**: kept are the chunks that draw the picture (header, palette, image data, transparency, colour and gamma, physical size, animation) and, when turned, camera data holding only the orientation.
- **Remove location only**: the `eXIf` chunk's GPS directory and uncompressed XMP are blanked as in §4, and the chunk's checksum redone. A compressed text chunk that holds location is removed whole; it is inflated, in memory and bounded, only to see whether it does. A hex-encoded profile in a text chunk is blanked where it sits. The content credentials' `caBX` chunk is left out without being searched.
- Data after the end chunk is dropped under every answer.
- Compressed text is inflated out of one budget of 1 MiB (1,048,576 bytes) a file, so that many blocks, each a thousandth of what it inflates to, can't exhaust a low-memory machine (spec FR-023). The owner: "Use a 1 MiB total budget for compressed text in one PNG; text past it is removed." Only blocks that could hold location are searched, and only XMP and captions are read for a smaller copy.

## §6 Videos and attached stills

**Decision**: the still is the picture up to its end marker (found by passing over segments and scan data), then the further pictures the file itself lists: the multi-picture index (CIPA DC-007) or the XMP container directory, with an image type. Each is walked to its own end and only those bytes carried. Everything else after the picture is dropped. The multi-picture offsets are rewritten when what lies between them changes, and the XMP properties that say a video follows are cleared (spec FR-009, FR-010).

**Rationale**: keeping only what is positively a listed still means a video can't slip through, however it was appended.

## §7 Smaller copies

**Decision**: when a photo is over 3200 px on the long side or its still is over 1.5 MiB: decode under the existing limits, turn it upright, resize to at most 3200 px, put transparency on white, encode as JPEG at quality 85 with the colour profile. Unless the details answer is "Remove all", the camera data (orientation set to upright, without its embedded preview), XMP and IPTC are carried over, with location blanked under "Remove location only"; a JPEG's comments, or a PNG's text captions, go into one JPEG comment, cut at 65,533 bytes. Also dropped from a copy: a PNG `eXIf` over 65,527 bytes, PNG XMP over 65,504 bytes, XMP that can't be walked and JPEG extended XMP (spec FR-018). A smaller copy of a PNG doesn't carry camera data or IPTC kept in a hex-encoded text block (spec FR-018). If the result is no smaller than the still, the still is stored instead, treated as under "Full size".

A copy keeps the file's name as picked, as a PNG named `.jpg` already does; an export gives the written file the extension of its real type.

## §8 Upright thumbnails

**Decision**: apply the decoder's reported orientation before making the thumbnail. Only new photos (spec FR-021).

## §9 Performance

The new work is one decode (already done for the thumbnail), a resize and a JPEG encode. It runs where decoding runs today: between two holds of the session, one at a time. The resize filter is chosen by measuring a 50 MP photo in `performance_test.rs` against the 1 s budget.

Measured 2026-12-10 on the Linux dev container, a 50 MP photo stored as a smaller copy: 1278 ms at the release profile's `opt-level = "s"`; 1154 ms with a triangle filter; 824 ms with Catmull-Rom and the `image`, `zune-jpeg` and `zune-core` crates at `opt-level = 3`. Catmull-Rom is kept and those three crates are built at 3.

## §10 Safety

The module reads untrusted bytes in the app process. It runs after the owner, size (15 MiB) and type checks, uses no `unsafe`, indexes through checked slices, follows each offset only inside its segment, and visits each directory once. A structure it can't walk is refused, not copied through, when the answer requires something removed. Camera data's entries can all point at the same bytes, so the values handled are budgeted at twice its length, nested blocks included, and past that the photo is refused (spec FR-024). The owner: "Use a budget of 2 times the camera data's length; past it, refuse the photo with the existing can't-be-removed-safely message." Only the first list of further pictures in a multi-picture index is read. Pixel limits and the scan cap apply before any decode, as today.

## §11 Limits

The 15 MiB limit and the owner's 1 GiB total are checked against the file as picked, before it is read, as today; what is stored counts toward the total from then on.
