# Quickstart: Photo Slideshow

Automated: `cargo test` and `npm test` for the order, the options and the command; `npm run test:e2e` for the journeys (`photos-documents.e2e.ts`, `locking.e2e.ts`). Run them as `DEVELOPMENT.md` says.

By hand, on the human-testing seed (`docs/development/human-testing.md`), never a real database:

1. Collection → Slideshow. A photo fills the window; it moves on after 8 s with a crossfade.
2. ← and →, then Space. F twice (full screen and back).
3. I: the caption. Check it over a light and a dark photo. "Open record", then Back: the same photo, paused.
4. Options: 15 s, Accessory photos: Show, Disposed: Show. Lock, reopen: the first two are kept, Disposed is Hide again.
5. Turn on the OS's "reduce motion": photos change with no animation.
