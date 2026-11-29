# UI: Import Dates and Sheets

Only the Import dialog's report changes. Mockups the owner approved (2026-11-28) were drawn in the app's own styles; the section below is the approved one.

## "Sheets that weren't imported"

Shown in the report when `skippedSheets` is not empty, after the tally and the folded "what the import changed" lists, and before "Rows that couldn't be imported". Built as that section is:

```html
<section class="hd-io-section" aria-labelledby="skipped-sheets-title">
  <h3 class="hd-io-section__title" id="skipped-sheets-title">Sheets that weren’t imported</h3>
  <p class="hd-form-note">These sheets aren’t firearm or accessory tables, so nothing on them was read. The other sheets were imported.</p>
  <ul class="hd-row-errors hd-row-errors--info">
    <li><span class="hd-row-errors__row hd-num">inventory.xlsx, sheet “Notes”</span><span>Its header has neither a firearm_type nor a kind column.</span></li>
  </ul>
</section>
```

- Informational styling (`hd-row-errors--info`), as Warnings: nothing failed.
- No tally box: the "skipped" box counts rows skipped at a conflict.
- The screen-reader summary after the tally (`hd-sr-only`) adds "{n} sheet(s) weren't imported." when there are any.
- The section stays while the import's conflicts are decided and after they are applied.

## Row messages

Ambiguous dates and two-digit years appear under "Rows that couldn't be imported" like any row error (contracts/tauri-commands.md). The not-a-date message is unchanged.

## The stop

A workbook with no table stops in the dialog's existing error banner (`hd-banner--error`, `role="alert"`), with the message from contracts/tauri-commands.md, and the dialog stays on the file step.
