# Quickstart: In-App Zoom

Automated: `cargo test` (the steps, `machine.json`'s `zoom`, the menu's ids), `npm test` (`zoomKeys.test.ts`), and `npm run test:e2e` for the journeys (`browser-controls.e2e.ts`: the keys, the restart, the layout at 400 CSS px; `document-preview.e2e.ts`: the PDF surface at 150%, Linux). Run them as `DEVELOPMENT.md` says.

By hand, best effort before a release, on the human-testing seed (`docs/development/human-testing.md`), never a real database.

**Setup** (every check):

1. Run `scripts/human-testing.sh` (on macOS and Windows, as `docs/development/human-testing.md` says for that OS).
2. On the database chooser, choose "Main collection" and enter the passphrase `human testing passphrase`.

**M1. The View menu (macOS).**

1. Open the View menu. Expect Zoom In ⌘=, Zoom Out ⌘- and Actual Size ⌘0 above Enter Full Screen.
2. Choose Zoom In. Expect the page at 110%.
3. Press ⌘= with a real keyboard, once. Expect 125% (one step, not two).
4. Press ⌘⇧= (⌘+) once. Expect 150%.
5. Choose Actual Size. Expect 100%.

**M2. With the OS's own text size.**

1. Windows: Settings › Accessibility › Text size, 150%; or GNOME: Accessibility › Large Text on. Start HoploDex.
2. Press Ctrl + twice. Expect the page at 125% on top of the OS's size, and Ctrl 0 back to the OS's size alone.
3. Open the first firearm's record, attach any PDF in its Documents section, and open it. Expect the PDF inside its frame.

**M3. Remembered.**

1. Press Ctrl/⌘ + three times (150%). Quit HoploDex.
2. Start it again. Expect the chooser already at 150%.
3. Press Ctrl/⌘ 0. Quit and start again. Expect 100%.
