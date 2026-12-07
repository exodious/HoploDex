# Contract: Audit Mode in the UI

Wording follows 023 contracts/ui-review-dates.md §1 and §2. "Today's" dates are formatted by `formatDate`.

## §1 The button

- **Collection** and **Accessories** toolbars: a `Button` (size sm, icon `check`) **Audit**, before **Slideshow** on the Collection's and before the view control on Accessories', in `hd-toolbar__end`.
- With a held run for the page: **Resume audit**, and a ghost **Start over** beside it.
- With no active record in the list: `unavailable="No active records to audit"` on **Audit**, or on **Start over** while a run is held (the button looks disabled, stays in the tab order, the reason is its title and description, activating does nothing).
- In the default window the Collection's toolbar stays one row with **Audit** on it: the search field narrows (030's rule). With **Resume audit** and **Start over**, or **Reset all**, it may wrap, and below 900 px it wraps as it does for the other buttons.

## §2 The audit page (route `audit`)

Under the top bar, in the main area:

1. The **audit bar** (a `section` named "Audit", sticky below the top bar, in the neutral sheet colours of the selection bar):
   - the name: "Audit · Collection" or "Audit · Accessories";
   - the position, "12 of 49", and a progress track, `role="progressbar"` named "Audit progress", `aria-valuenow` = position, `aria-valuemax` = number of steps;
   - **Previous** (secondary, small, `chevronLeft`), unavailable on the first step;
   - **Next** (secondary, small, `chevronRight` after the text), **Finish** on the last step;
   - **Mark verified & next** (primary, small, `check`), unavailable with the title "A disposed record can't be marked verified" when the record is disposed;
   - **Close** (ghost, small).
   - Below, a status line:
     - before a press, for a record with mounted records: "Marking it verified also marks 2 records mounted on it." (the description of **Mark verified & next**);

       _Amended 2026-12-06: shown only until the step's record has been marked in the run, by the bar or by its page's own **Mark verified**, and again once an Undo or revert takes that mark back (#364 follow-up)._
     - after one, in a polite `role="status"` region: "Marked <name> verified." or "Marked <name> verified, with 2 records mounted on it." with **Undo** (secondary, small, `revert`; named "Undo, <name>", and absent once a date it would put back has changed); then "Undone." **Mark verified & next** is named "Mark verified & next, <step's name>". The summary shows the same text and **Undo**
2. The record page for the step, exactly as opened from the list, its back link labelled "Collection" or "Accessories" and acting as **Close**.

Keys: ← **Previous**, → **Next**, Esc **Close**; none while a dialog, menu, text field or the photo viewer has the keyboard, or with Ctrl, ⌘, Alt held. A move puts focus on the page's wrapper.

## §3 The summary

Heading "Audit finished" (`hd-page-title`), then:

- the line "44 verified · 3 skipped · 2 already verified today" (numbers in `hd-num`);
- when records were verified with those marked: "Verifying 9 of the firearms also verified the 6 accessories mounted on them." (worded from what was mounted by `describeCounts`, as the lists' counts are);
- when there are skipped records, a heading "Skipped" and a list of links, each the record's name, opening its page (back returns to the summary);
- buttons **Audit the skipped** (primary, when any), **Audit accessories** (secondary, after a firearm run; it resumes an unfinished accessory run, else starts one), and **Back to Collection** / **Back to Accessories** (ghost).

## §4 Markers on a record page (amends 023 §2)

After **Mark verified**:

- the **Last verified** label is followed by `ChangedMark` (the "Changed" tag and the revert arrow), the arrow named "Revert Last verified to “Oct 14, 2026”" or "to “Never”";
- the value is the new date; **Mark verified** is not shown;
- the revert puts back the dates, shows **Mark verified** again, moves focus to it, and says "Put back Last verified for <name>."

After **Still current**: the same beside **Replacement value**, named "Revert Value updated to “Aug 31, 2026”" or "to “Date not recorded”"; its message "Put back Value updated for <name>."

The toast after the action stays as it is. A failed revert shows the error toast and leaves the marker.
