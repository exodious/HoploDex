# Tauri Commands: Photo Slideshow

## `list_photo_refs` (new, scoped)

Input: none. Output: `PhotoRef[]`, every photo of every firearm and accessory in the open database, disposed ones included, in id order:

```ts
{ id: number; owner: { kind: "firearm" | "accessory"; id: number } }
```

It returns no image data, file name or other column, and changes nothing. Errors: the session scope's, and `INTERNAL_ERROR` for a database error.

## `set_appearance` (amended)

Input: `{ appearance: { theme, browseView, slideshowSeconds: 5 | 8 | 15 | 30, slideshowAccessories: boolean } }`, output `null`. A value outside these reads as its default. Otherwise as before: unscoped, saved in `machine.json`, handed to the page at start in `window.__HOPLODEX_APPEARANCE__`.

## Tauri's own window commands (new permissions, `main` web view only)

- `core:window:allow-set-fullscreen`
- `core:window:allow-is-fullscreen`

## Used unchanged

`get_photo_original` (the photos), `get_firearm` (a caption's year and country of manufacture). The caption's other fields come from `list_firearms`' and `list_accessories`' summaries the page already holds.

_Amended 2026-12-21 ([#449](https://github.com/exodious/HoploDex/issues/449)): the slideshow also calls `get_photo_thumbnail`, for the stand-in shown while an original is on its way ([frontend](../../../docs/architecture/frontend.md))._
