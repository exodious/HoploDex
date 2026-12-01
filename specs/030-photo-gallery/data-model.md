# Data Model: Photo Slideshow

No database schema change.

## machine.json: `appearance` (this computer)

| Field | Values | Default | A value this version doesn't know |
|-------|--------|---------|-----------------------------------|
| `theme` | unchanged | | |
| `browseView` | unchanged | | |
| `slideshowSeconds` | `5`, `8`, `15`, `30` | `8` | reads as `8` |
| `slideshowAccessories` | boolean | `false` | reads as `false` |

Each field is still read on its own. An earlier HoploDex ignores the new fields and drops them when it next writes the file.

## In memory only

- **PhotoRef**: `{ id, owner: { kind: "firearm" | "accessory", id } }`.
- **Slideshow session** (dropped when the database closes): the order (spec FR-015 to FR-017), the photos shown so far and the position among them, playing or paused, whether the caption is up.
- **Disposed shown** (dropped when the database closes).
