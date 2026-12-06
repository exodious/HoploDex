# UI: Bulk Edit

## Selection bar (023 FR-007, amended)

Buttons while records are selected, in order: **Mark verified**, **Move to location…**, **Edit…** (icon `pencil`), **Select all N**, **Clear selection**. **Edit…** is disabled with the title "Only disposed records are selected" when every selected record is disposed. After an edit the bar's status region reads the result and **Undo** shows, exactly as after Mark verified and Move to location.

Result text: "Changed {Field} on N records." for one field; "Changed {Field} and K other field(s) on N records." for several; then " Left out: {reasons}." when any; "No record needed changing." never shows (Apply is unavailable then). Undo's own text is "Undone."

## The dialog

Title "Edit N {firearms|accessories|records}" (the noun follows the selection's kinds). Description "Tick each field to change, then choose its new value. Unticked fields stay as they are. You can undo this right after." A form (`hd-dialog__form`) with a submit button.

Body: one row per offered field (FR-003, FR-005), in this order: Make, Model, Type, Action, Kind, Caliber, Cartridge, Barrel length, Capacity, Finish, Condition, How acquired, Acquired from, Date acquired. A row is a `Checkbox` labelled with the field and the field's control under it, indented; the control is disabled and shows its placeholder until the row is ticked. Controls are the form's: `Select` for Type, Action, Kind, Condition and How acquired (with "Not recorded" where clearable); `EntryField` (suggestions, snapping) for Make, Model, Cartridge, Caliber and Acquired from; `DecimalField` (inches) for Barrel length; `NumberField` for Capacity; `TextField` for Finish; `DateField` for Date acquired. Action's choices follow Type when Type is ticked, and otherwise are every action.

Footer line (`hd-form-note`, `role="status"`, updates as the preview returns): "{n} of the {m} selected records change. Unchanged: {u}. Left out: {reasons}." followed per ticked field by "{Field} applies to {firearms|accessories} only; {k} are left out." and "Clears {Field} on {k} records that have one." Parts with a zero count are omitted. Footer buttons: **Cancel** and the primary **Apply to {n} {record(s)}** (submit), disabled until a field is ticked, every ticked field is valid, a count has returned and n is above 0. While a count is pending the line reads "Counting…". Apply shows pending while it runs.

After Apply the dialog closes and focus goes to Undo (as Move to location's does, #315). While the list reloads the dialog keeps the records it was opened on, though the selection is already cleared. If only that reload fails, the bar still shows the result and Undo, and a toast says the list couldn't be refreshed; "Nothing was changed" is said only when the apply itself failed.

Reasons: "{k} disposed", "{k} with no field to change" (`lacksFields`), and the form's message for each refused group, with its count.
