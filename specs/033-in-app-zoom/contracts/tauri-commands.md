# Tauri Commands: In-App Zoom

## `zoom` (new, unscoped)

Input: `{ step: "in" | "out" | "reset" }`. Output: the new zoom, a percentage (`number`).

Moves the main window's zoom one step in or out between 100, 110, 125, 150, 175 and 200, or back to 100, sets it on the main web view and remembers it in `machine.json`. At 200 `in`, and at 100 `out`, change nothing and return the same zoom. Any other `step` is refused in deserialization. A failure to save is logged and not returned: the zoom still applies. It touches no database.

## macOS menu items (new)

The View menu of the default macOS menu gains, before its Enter Full Screen item:

| Id | Text | Key | Does |
|----|------|-----|------|
| `zoom-in` | Zoom In | ⌘= | as `zoom` `in` |
| `zoom-out` | Zoom Out | ⌘- | as `zoom` `out` |
| `zoom-reset` | Actual Size | ⌘0 | as `zoom` `reset` |

They are handled in Rust; the page is sent nothing.

## Unchanged

`set_preview_bounds` (007, #381) already scales the PDF surface by `devicePixelRatio / scale_factor`. `set_appearance` takes no zoom. The capability gains only the command's own `allow-zoom`, no `core:webview:allow-set-webview-zoom`.
