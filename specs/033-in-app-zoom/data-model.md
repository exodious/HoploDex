# Data Model: In-App Zoom

No database change.

## `machine.json`

| Field | Type | Default | Notes |
|-------|------|---------|-------|
| `zoom` | integer percent, one of 100, 110, 125, 150, 175, 200 | 100 | Written only by `zoom` ([contracts/tauri-commands.md](contracts/tauri-commands.md)). Any other value, or one that isn't a number, reads as 100 without touching the other fields (research.md §3). Not in `appearance`, which the page writes whole. |
