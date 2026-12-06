# Implementation Plan: In-App Zoom

**Branch**: `fm/hoplodex-379-zoom-spec` | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

## Summary

The main web view is zoomed with Tauri's own `Webview::set_zoom`, which is the OS web view's page zoom (WebView2's zoom factor, WKWebView's `pageZoom`, WebKitGTK's zoom level): everything in the page grows together and `devicePixelRatio` follows, so the PDF preview's placement (#381) follows too. One new unscoped command, `zoom`, takes only a direction (`in`, `out`, `reset`); Rust holds the zoom steps, the current zoom, and remembers it in `machine.json` as its own `zoom` field, and sets it on the main web view as the window is built at start. The page's keys (Ctrl/⌘ +, =, −, 0) are caught by a small capture-phase listener installed before React renders, in every build; on macOS the View menu of Tauri's default menu gains Zoom In, Zoom Out and Actual Size, handled in Rust. Tauri's own zoom hotkeys stay off and the page gets no zoom permission. The layout is made to hold at 400 CSS px wide, checked by an E2E walk at 200% in an 800×600 window.

## Technical Context

**Language/Version**: Rust (backend), TypeScript and React 18 (page)

**Primary Dependencies**: none added (Tauri 2.11's `Webview::set_zoom`, muda's menu items)

**Storage**: no schema change. `machine.json` gains `zoom`, a percentage ([data-model.md](data-model.md))

**Testing**: `cargo test` (steps, the remembered value, the menu's ids), Vitest (the key table), WebdriverIO E2E (the keys, the restart, the PDF surface, the layout at 400 CSS px)

**Target Platform**: Linux (packages and Flatpak), macOS 11+, Windows

**Performance Goals**: spec SC-001 (a zoom step redrawn within 100 ms)

**Constraints**: minimum window 800×600 (unchanged); page cap `--page-max: 100rem` (unchanged)

**Scale/Scope**: one command, one setting, three menu items, one key listener, layout fixes for 400 CSS px

## Constitution Check

- **Code quality**: reuses `MachineSettings`, the macOS menu builder (`app_menu.rs`) and the way `browserControls.ts` installs its listener. No new dependency or layer. Pass.
- **Testing**: every acceptance scenario has a test (Test Levels). Pass.
- **UX consistency**: no new screen or control; keys and menu items follow the browsers' and macOS's own (spec Assumptions). Pass.
- **Performance**: a step is one native call and one small file write. Pass.
- **Security and data handling**: nothing written to a database; `machine.json` gains one number the page can only step between the fixed levels ([research.md](research.md) §5). Pass.

**Attack surface** (`docs/attack-surface.md`): `ipc-commands` changes: the unscoped `zoom` is added to `UNSCOPED_COMMANDS` with an **Ask** that it takes only its three directions and writes only `zoom` to `machine.json`; the `machine.json` question names `zoom`. `webview-config` gains an **Ask** that Tauri's zoom hotkeys stay off (`zoom_hotkeys_enabled` unset) and the capability grants no `core:webview:allow-set-webview-zoom`, and its **Code** names `src/features/app/zoomKeys.ts`. The capability gains only the command's own `allow-zoom` ([research.md](research.md) §5). The trackpad pinch (FR-011, [research.md](research.md) §8) adds `src-tauri/src/pinch.rs` to `webview-config` and `unsafe-ffi` (a WebKitGTK function found by name, and WebKitGTK's own zoom gesture turned off), with an **Ask** that a pinch is kept only where the reset returns it to 1× (on macOS `allowsMagnification`, on Windows `IsPinchZoomEnabled` and the DevTools protocol's `Emulation.setPageScaleFactor` with fixed strings), and one that `zoomKeys.ts`'s wheel only sends the `zoom` command's directions, and the E2E-only `e2e-pinch` listener to the E2E-only entry.

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `browser-controls.e2e.ts` (it already starts the app and presses keys at the page): Ctrl/⌘ = and + step up to 200% and stop, − steps down to 100% and stops, 0 returns to 100%, each read from `devicePixelRatio` and the root element's width; a key in a text field types nothing | the PDF surface at 150% lies over its frame (`document-preview.e2e.ts`, Linux, as #381's check: it needs the screen) | US1-1 to 4: Rust (`zoom` steps) and Vitest (`zoomKeys.test.ts`: which chords count); US1-5: Rust (the menu's ids map to the directions), the menu itself by hand on macOS (quickstart M1); US1-6: E2E (text field) and Vitest (dialogs, composing); US1-8: by hand (quickstart M2) |
| US2 | same file: zoom to 150%, relaunch, the chooser is at 150% before anything is opened | none | US2-1, 2: Rust (`machine_settings` keeps `zoom` across loads, not in a database); US2-3: Rust (a value not a step, or unreadable, reads as 100% and keeps `appearance`) |
| US3 | `browser-controls.e2e.ts`: at 200% in 800×600, the chooser, the collection (list and tiles), a record, the add firearm form, a dialog, insurance, the slideshow and settings scroll no wider than the window | the screenshot walk at 200% for the pull request's before/after | US3-2: the same file checks the main area's cap is still 100rem at 200% |

## Project Structure

```text
specs/033-in-app-zoom/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md  tasks.md
├── contracts/tauri-commands.md
└── checklists/requirements.md

src-tauri/
├── src/models/appearance.rs        # `Zoom` (the steps) and `ZoomStep`
├── src/services/machine_settings.rs # `zoom` field, `step_zoom`
├── src/commands/appearance.rs      # `zoom` command, `step_zoom`, `set_main_zoom`
├── src/app_menu.rs                 # View › Zoom In / Zoom Out / Actual Size (macOS)
├── src/commands_list.rs, src/main.rs (start zoom, menu event)
└── (unit tests beside each; acl_manifest_test unchanged)

src/
├── features/app/zoomKeys.ts (+ test)  # the key listener
├── main.tsx                           # installs it
└── CSS fixes for 400 CSS px wide

e2e/support/zoom.ts (zoomTo, the keys, the overflow finder), e2e/specs/browser-controls.e2e.ts,
e2e/specs/document-preview.e2e.ts, `npm run screenshots -- --zoom=200` (e2e/run-e2e.mjs, support/screenshots.ts, wdio.conf.ts)
docs/architecture/, docs/attack-surface.md
```

**Structure Decision**: the zoom type sits with the other remembered appearance values; everything else is a small change where the thing already lives.

## Close-out (at pull request time)

- **#379**: closed by the pull request (`Closes #379`).
- **#381** and **#382** are closed: no comment. #387 (the prototype PR) is the owner's to close.
- No other open issue is partly settled. Check the open issue list again when the pull request opens.

## Complexity Tracking

No violations.
