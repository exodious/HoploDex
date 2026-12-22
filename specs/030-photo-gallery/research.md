# Research: Photo Slideshow

## §1 The order

**Decision**: a pure module in the page keeps, for the current round, the photos not yet shown by item, how many of each item's photos the round has shown, and the last 10 items it picked. For each pick: the gap is `min(10, items with included photos − 1)`; the candidates are the items with a photo left that are not among the last *gap* picks; of those, only the ones the round has shown fewest times are kept; one is taken at random, weighted by its photos left, and one of its photos at random. With no candidate, a new round starts (the last picks are kept) and the pick is made from it. The random source is passed in.

**Why "fewest shown first"**: picking uniformly among all remaining photos can strand an item's last photo inside the gap, so a round of a balanced collection would drop photos. Going through the items in passes can't: with more items than the gap, at any point in a pass the items not yet taken in it outnumber those of them still inside the gap, so one can always be taken. With `items ≤ 10` the gap is `items − 1` and the passes repeat one cycle. So when every item has the same number of photos, a round never ends early (spec FR-017). An item with many more photos has some left over, which is what the owner chose (spec Q14).

**Cost**: each pick is linear in the number of items, 10,000 at the supported scale, once every few seconds.

**Rejected**: shuffling the whole round at the start and repairing it (more code, and the pool can change while the collector is on a record page).

## §2 Which photos exist

**Decision**: a new scoped command, `list_photo_refs`, returns every photo's id and owner. The page filters by the options, using the record summaries it already holds for each item's status and name.

**Why**: `list_photos` is per record and carries thumbnails; 10,000 calls would break the budget. The columns asked for precede `original_bytes` in the row, so SQLite reads no photo.

**Rejected**: adding photo ids to the list commands' summaries, which every list would then carry.

## §3 Full screen

**Decision**: Tauri's own `set_fullscreen` and `is_fullscreen`, granted to the `main` web view by `core:window:allow-set-fullscreen` and `core:window:allow-is-fullscreen`.

**Why**: the owner chose true full screen knowing it needs a new window permission (spec Q7). `is_fullscreen` is needed so the slideshow ends only a full screen it started, and so F still works after the OS leaves full screen on its own. What a compromised page could newly do: put the main window into full screen and keep re-entering it, covering the rest of the screen with the page.

**Rejected**: the web page's Fullscreen API, which behaves differently on the three web views; a command of HoploDex's own, which would do the same with more code.

## §4 The remembered options

**Decision**: `slideshowSeconds` and `slideshowAccessories` join `Appearance`, saved by `set_appearance` and handed to the page at start.

**Why**: "remembered on this computer" is what `Appearance` already is, and the main web view keeps no storage of its own. A time other than 5, 8, 15 or 30, and a value of the wrong type, read as the default, so the page can put nothing else in `machine.json`.

## §5 The caption's legibility

**Decision**: when the caption is up, the page draws the photo as laid out (the dark border included) onto a small canvas, averages the relative luminance under the caption, and picks dark or light text, whichever contrasts more with that average. Behind the text lies a soft, feathered shade of the opposite color, strong enough that the text keeps 4.5:1 against it even over pure black or pure white (spec SC-004).

**Why**: the owner asked that the text color "account for what was underneath". A color alone fails over a photo that is part light, part dark; the shade covers that. A photo's blob URL is the page's own, so the canvas can be read.

## §6 Showing and loading photos

**Decision**: originals through `get_photo_original`, as the record's photo viewer reads them, into blob URLs. The next photo is loaded and decoded while the current one is up; only the previous, current and next URLs are kept, and the rest are revoked. The crossfade is CSS, off under `prefers-reduced-motion`. A photo that fails to load or decode shows a message in its place.

_Amended 2026-12-21 ([#449](https://github.com/exodious/HoploDex/issues/449)): the next photo is asked for only once the current one is in, one request at a time, with the thumbnail standing in meanwhile ([frontend](../../docs/architecture/frontend.md))._

## §7 Where it lives in the app

**Decision**: a `slideshow` route. The shell shows the slideshow in place of the top bar and page, so nothing under it can take focus. Its state (order, history, position, paused, caption) is kept by the shell, as the lists' browse state is, so the back trail returns to it from a record. The Collection button starts a new one. Locking unmounts the shell, which ends the full screen and drops the state.
