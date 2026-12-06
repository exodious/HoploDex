# Research: In-App Zoom

## §1 How the page is zoomed

**Decision**: Tauri's `Webview::set_zoom` on the main web view: WebView2's controller zoom factor, WKWebView's `pageZoom` (macOS 11+) and WebKitGTK's zoom level (wry 0.55). The OS web view redraws the whole page larger, its viewport narrows in CSS px, and `devicePixelRatio` is multiplied by the zoom, on all three OSes (measured with the prototype, PR #387, and #381).

**Rationale**: It is the zoom a browser's Ctrl/⌘ + gives: text, spacing, borders, images and the page's width cap grow together (spec FR-005), media queries in em see the narrower viewport, and the PDF surface's placement already scales by `devicePixelRatio / scale_factor` (#381, `SurfaceBounds::in_window`), so the preview follows with no change. It multiplies the OS's own text size and display scale rather than replacing them.

**Alternatives considered**: a larger root font size (`html { font-size }`): only rem-sized things grow, every px in the CSS stays, photos don't, and `devicePixelRatio` doesn't change, so the PDF surface would land wrong again. CSS `zoom` on the root: `getBoundingClientRect` and the surface's bounds disagree between engines, and `devicePixelRatio` stays. Tauri's own zoom hotkeys (`zoom_hotkeys_enabled`): the owner refused them (not remembered, 20% to 1000%, and their script needs `core:webview:allow-set-webview-zoom`, which lets the page set any zoom).

## §2 The steps

**Decision**: 100, 110, 125, 150, 175 and 200 percent, held in Rust (`models::appearance::Zoom::STEPS`, a type that holds no other number). In steps to the next larger, out to the next smaller, reset to 100. At an end the step returns the same level.

**Rationale**: these are Chrome's and Edge's steps inside the owner's range (spec Assumptions). Integers keep the comparison exact and the stored value readable.

## §3 Where it is remembered

**Decision**: a top-level `zoom` in `machine.json`, a percentage, written only by the `zoom` command and read at start. A value that isn't a step, or isn't a number, reads as 100 and costs nothing else in the file (009 research.md §15's lenient reading).

**Rationale**: `appearance` is written whole by the page (`set_appearance`), so a zoom inside it could be set to any value by the page and would be overwritten by the page's copy, which doesn't know the zoom. Kept apart, the page can only step it (FR-004). It is this computer's, not a database's (FR-006).

## §4 The keys and the menu

**Decision**: `src/features/app/zoomKeys.ts` adds one capture-phase `keydown` listener on `window`, installed in `main.tsx` before React renders, in every build (unlike the browser controls, which only production builds install, 008 FR-014): the zoom is a feature, not a lock-down. It takes a chord when Ctrl (Windows, Linux) or ⌘ (macOS) is down, Alt is not, on macOS ⌃ is not, and `event.key` is `+` or `=` (in), `-` (out) or `0` (reset). Shift is ignored, so Ctrl Shift = (`+` on a US keyboard) and the keypad's `+`, `-` and `0` count. An event during composition (`isComposing`) is left alone. A taken chord is canceled (`preventDefault`, `stopPropagation`) and sent to `zoom`. Key repeat sends one step per event; Rust applies them in order.

On macOS, `app_menu::build` puts Zoom In (⌘=), Zoom Out (⌘-) and Actual Size (⌘0) at the top of the View submenu of Tauri's default menu, with a separator before its Enter Full Screen, with ids `zoom-in`, `zoom-out` and `zoom-reset`; `on_menu_event` applies them in Rust. WKWebView offers a key equivalent to the page first: when the page cancels it, the menu doesn't also act, so a key press is one step either way; when focus is in the PDF surface, the menu's key equivalents zoom the app.

**Rationale**: the page sees the keys on every OS (only macOS has a menu), and the keys must work in text fields, dialogs and on the lock screen (US1-6). The key table follows `browserControls.ts`' shape and modifier rules.

**Alternatives considered**: menu accelerators on every OS: Linux and Windows set no menu (010). A global shortcut: it would act when the app isn't focused.

## §5 Security

**Decision**: `zoom` is unscoped (it touches no database) and takes a closed enum, deserialized by serde; anything else is refused before the command runs. It sets only the `main` web view's zoom and writes only `zoom` in `machine.json`. Tauri's zoom hotkeys stay off, so WebView2's own zoom control and pinch zoom stay off (wry sets `IsZoomControlEnabled` and `IsPinchZoomEnabled` from it), and the capability gains no permission but the command's own `allow-zoom`.

**Rationale**: a compromised page can at most zoom between 100% and 200%, which the user can undo with Ctrl/⌘ 0.

## §6 The layout at 400 CSS px

**Decision**: fix what the walk at 200% in 800×600 finds overflowing, within the existing breakpoints in em and the `hd-form-grid--*` classes, so the narrow form is one column where two don't fit. Checked by an E2E test that walks the main screens and asserts no element of the document scrolls wider than the window.

Found and fixed so far:

- The top bar: below 50em wide it takes two rows, the section tabs on the second (`AppShell.css`); what the tabs do with their counts there is an open choice for the owner.
- A record's actions wrap below 47.5em (`record.css`).
- The document viewer: at 300 CSS px tall (200% in 800×600) its title, toolbar and buttons left the page area no height, so a TIFF page was never asked for and stayed "Preparing page 1…". Below 30em tall the viewer now fills the window with tighter chrome (`media.css`); how it gives the page more room is an open choice for the owner.
- The document viewer, further: below 30em tall it scrolls, its page area nearly the window's height, and the PDF surface is sent the part of the page area inside the window on every scroll, hidden once none is (`PreviewSurface.tsx`; the backend refuses a place outside the window).
- The collection and accessory lists: at 400 CSS px the Firearm column was squeezed to a letter a line, and at 640 CSS px the coverage pill broke mid-word. Below 50em the list keeps the name and the value (`GroupedTable`'s `narrowestHidden`); which columns it keeps is an open choice for the owner.
- The pinned strip: its buttons squeezed the name out and ran past the edge; below 50em it keeps the way back and the name (`RunningHead.css`), an open choice for the owner.
- Storage locations: five columns overlapped; below 50em each location stacks as a card with its value and coverage labeled, the table's roles spelled out (`locations.css`, `StorageLocationsPage.tsx`), an open choice for the owner.
- A policy's name was squeezed by its buttons, which now wrap under it (`insurance.css`); the slideshow's caption goes the photo's width below 50em (`slideshow.css`); a dialog under 30em tall scrolls as a whole when its title and buttons don't fit (`components.css`).

The sideways check misses what a box clips inside itself (the list's table, the viewer), so the E2E check also fails on a word drawn across two lines (`e2e/support/zoom.ts`'s `brokenWords`), and the walk's shots at 125% and 200% are looked at too.

**Rationale**: FR-008; the owner set 800×600 as the minimum window.

## §7 At start

**Decision**: `main.rs` calls `set_zoom` on the main web view right after building it, when the remembered zoom isn't 100%. A failure is logged and the app starts at 100%.

**Rationale**: the zoom then applies before the page's first paint (SC-003). The web view keeps its zoom across the page's own loads.

## §8 The trackpad pinch and the mouse wheel

The owner, on the Flatpak prototype (2026-12-05): "well, in this browser (firefox), pinch zoom is separate from page zoom however ctrl+0 resets both. for the pinch to be retained it should be reset when the page zoom is reset". So a pinch stays a separate magnifier only where the return to 100% can return it to 1× too (FR-011).

Then, on the open choices (2026-12-06): "1-8 recommended, 9 enable pinch zoom on all available platforms, reset it with the page reset. Enable mouse zoom on all available platforms, also reset with the page reset. Can close the prototype". So the pinch is on wherever it can be reset, which is every OS but a Linux with WebKitGTK before 2.54, and Ctrl + the mouse wheel zooms everywhere (FR-012).

**What each OS's web view does** (checked 2026-12-05 and 2026-12-06 with real input where it could be sent, scripts kept out of the repo):

| | A pinch | How the app resets it | Evidence |
|---|---|---|---|
| Linux, WebKitGTK 2.54+ | Magnifies (2× pinch: `visualViewport.scale` 2, layout width unchanged, `devicePixelRatio` 2, `innerWidth` halved) | `webkit_web_view_set_magnification(1.0)` (new in 2.54), found by name. `set_zoom_level`, the zoom's own call, leaves it | GTK touchpad pinch events in the Linux dev container (WebKitGTK 2.54.0); the app's E2E |
| Linux, WebKitGTK before 2.54 | Magnifies by default; the app turns it off | None: nothing in the API sets the magnification | WebKitGTK's source: the function is new; the gesture (`wk-view-zoom-gesture`) calls `ViewGestureController::setMagnification` |
| macOS | Off in WKWebView unless `allowsMagnification`, which wry leaves false; the app sets it. Then like WebKitGTK: `devicePixelRatio` 2.59 and `innerWidth` shrinks with a 2.59× pinch | `magnification` set to 1 (a public property; `pageZoom`, the zoom's own call, leaves it) | A magnify gesture posted to the desktop session in the macOS VM (macOS 26.6.2) to the app's E2E build: 2.59×, back to 1× with ⌘ 0 |
| Windows | Off: wry ties WebView2's `IsPinchZoomEnabled` to its zoom hotkeys, which stay off; the app sets `IsPinchZoomEnabled` alone. Chromium keeps the pinch apart: `visualViewport.scale` 2.31, `devicePixelRatio` and `innerWidth` unchanged | WebView2 has no call for it: the DevTools protocol's `Emulation.setPageScaleFactor` with 1, through `CallDevToolsProtocolMethod`. The zoom factor, the zoom's own call, leaves it | A two-finger touch pinch through Windows' touch injection in the Windows VM to the app's E2E build: 2.31×, back to 1× with Ctrl 0; a later pinch still works |

**Decision** (built): `src-tauri/src/pinch.rs`. `install` (from `setup()`) keeps the pinch where it can be reset and turns it off where not; `step_zoom`'s reset calls `reset`, which returns it to 1× at 100% as well; a zoom step leaves it. On Linux the pinch is kept where `webkit_web_view_set_magnification` is found by name in the loaded libraries, and otherwise WebKitGTK's zoom gesture is set to take no events (trackpad and touchscreen), or, should a WebKitGTK not keep it under that key, a trackpad's pinch events are stopped at the widget.

**Windows depends on an experimental method.** `Emulation.setPageScaleFactor` is in the Chromium DevTools protocol's experimental set, not in WebView2's own API, so a WebView2 runtime may change or drop it. It takes no page text (the scale is a number the app formats), and is called from Rust only. `browser-controls.e2e.ts` fails on Windows if it stops working: its pinch test sets the page scale through the same call and expects the reset to take it back to 1×, so a runtime without the method fails at "the pinch never magnified the page", and one that sets but won't reset at "0 at 100% left the pinch". The reset also logs a warning on failure.

**The preview under a pinch** (FR-011): a pinch moves the visual viewport over the page, so `PreviewSurface` places the PDF surface in it (`visualViewport`'s offset and size) and follows its `resize` and `scroll`. WebKitGTK and WKWebView put the magnification in `devicePixelRatio`, which the backend already scales by (#381); WebView2 doesn't, so the page multiplies in `visualViewport.scale` when the window's width (`innerWidth`) is as the layout's and not shrunk with the view (the two engines are told apart by which of `innerWidth × scale` and `innerWidth` is nearer `clientWidth`).

**The mouse wheel** (FR-012): `zoomKeys.ts`'s `installZoomWheel` takes a wheel with the modifier of the keys, Ctrl, or ⌘ on macOS. The convention: browsers zoom the page on Ctrl + wheel on Windows and Linux, and on ⌘ + wheel on macOS, where Ctrl + wheel is the system's own screen zoom (an accessibility setting). The page cancels the wheel and sends the `zoom` command's `in` or `out`, through the same steps and bounds as the keys; one step for each 20 CSS px of wheel movement, started again after a quarter second's pause or a turn the other way (that is how much wheel is a step, not a limit). *A pinch and the wheel*: Chromium (WebView2) sends a touchpad's pinch to the page as a wheel with `ctrlKey` and no key down, so on Windows the wheel zoom takes a wheel only once a Ctrl keydown has been seen (and until its keyup or the window's blur); that wheel is the pinch's and is left to WebView2. WebKitGTK and WKWebView send a pinch as a gesture, never as a wheel (the real magnify gesture on macOS produced no wheel event), so there the modifier on the wheel is enough. In the PDF preview (its own web view) the viewer takes the wheel as it takes the keys: it zooms the document within its frame. Not checked on this work: a real Windows precision touchpad (the VM has none).

**Tests**: `zoomKeys.test.ts` (the wheel's steps, counting, the pinch's wheel on Windows, ⌘ on macOS); `browser-controls.e2e.ts` pinches (the E2E-only `e2e-pinch` listener: GTK events on Linux, `setMagnification` on macOS, the page scale factor on Windows) and expects the reset, or no magnification where WebKitGTK is older than 2.54, and on Linux turns a real X11 mouse wheel with Ctrl held; `document-preview.e2e.ts` checks the surface over a pinched page on every OS; `PreviewSurface.test.tsx` the visual viewport's place and the ratio. By hand in the VMs: a real magnify gesture and ⌘ + wheel in the macOS VM, a real touch pinch and Ctrl + wheel in the Windows VM, in the app's E2E build.
