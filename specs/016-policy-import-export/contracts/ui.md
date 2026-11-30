# Contract: Export and Import Dialogs (delta)

This is a **delta** against [006 contracts/ui-accessories.md §11](../../006-accessory-links/contracts/ui-accessories.md#11-export-and-import-dialogs-fr-020-to-fr-022), as amended since (008 contracts/ui.md §2, issue #56). The texts are the ones the owner approved in the decision round's mockups (D1, D3, D6). No control is added or removed:
- the dialogs keep their components (`ChoiceCards`, `ChosenPathField`, the privacy note, `SegmentedControl`, the decide-all buttons, `ConfirmDialog`);
- they keep their keyboard behaviour (the one Enter rule, #44) and their labels and roles.

## 1. Export dialog (FR-005, FR-006; US3)

- **Counts**: `scopeCounts` names three counts: "49 firearms, 24 accessories and 5 insurance policies" ("1 insurance policy"). It is used in:
  - "Exports {counts}." (no filter);
  - "Entire collection ({counts})";
  - "Current results ({counts})".
- **"Entire collection"'s description**: "Every firearm, accessory and insurance policy, including disposed ones."
- **"Current results"'s note** (shown while it is chosen): "Includes everything mounted on these firearms, the insurance policies they're scheduled under, and the blanket policies."
- **Privacy note**: unchanged, followed, when the chosen scope's `policyCount > 0` or the scope couldn't be read, by its own sentence: "Insurance policies go too, with their policy numbers and the company's and agent's contacts."
  _Amended by [spec 025](../../025-export-documents/contracts/ui.md#export-dialog): the note names documents wherever it names photos, this sentence included, and the result counts them and shows their folder._
- **Result**:
  - The headline counts policies when any were exported: "Exported 49 firearms, 24 accessories, 5 insurance policies and 61 photos."; with none, it is as today.
  - The paths list (`hd-paths`) labels the first file "Firearms" whenever another file is listed, and adds "Policies" with `policySpreadsheetPath` after "Accessories".

## 2. Import dialog, choosing files (FR-007)

- **Description**: "Adds firearms, accessories and insurance policies from CSV or Excel files with the same columns as an export. Photos aren't imported; add them to each record afterwards."
  _Amended by [spec 027](../../027-acquisition-source/contracts/ui.md): "Photos and documents aren't imported", since export writes documents too (025)._
- **Hint**, while fewer than three files are chosen: "Choose one file, or the firearm, accessory and policy files together. Rows that match a firearm, accessory or policy you already have are held for you to decide on."
- **Hint** with three chosen (the picker disabled): "Three files chosen, the most one import takes. Remove one to choose another."
- **Too many files**: `MAX_IMPORT_FILES = 3`; the message is "An import takes at most three files: one of firearms, one of accessories and one of insurance policies. Nothing was added."

## 3. Import report (FR-013; US2, US4)

- **Places**: `TABLE_NAMES.policies = "Policies"`, so every row error, warning, unresolved decision and conflict reads "Policies, row 4".
- **Screen-reader summary**: "Imported {counts}." names policies with the firearms and accessories ("Imported 2 firearms and 3 insurance policies.").
  - With nothing imported, it names the tables the import first reported, once they include policies ("Imported no firearms or policies."), and keeps that after decisions are applied; without a policy table it reads "Imported no firearms or accessories." as before.
- **Conflicts heading**:
  - "{n} {row matches | rows match} {nouns} already in your collection".
  - The nouns name the kinds among the conflicts: "a firearm", "an accessory", "a policy"; "firearms and policies"; "firearms, accessories and policies".
- **Conflicts note**: "Same record ID, a firearm with the same make, model, and serial number, or a policy with the same name. Choose what to do with each one. A firearm can't be added as new while an active one has the same make, model, and serial number. A policy is kept or replaced, never added as new."
  - The policy sentences appear only when a policy row is among the conflicts.
  - Without one, the note is as today.
- **Conflict row** for a policy:
  - **Name:** the row's policy name.
  - **Under it:** "{insurance company} · {policy number}", where a firearm's serial number goes.
  - **Choices:** "Keep existing" and "Replace existing" only (`duplicateAllowed: false`).
  - **Its column heading** names only the tables among the conflicts, as `kindHeading` does: "Policy" when only policies are, "Firearm or policy" for firearms and policies, and "Firearm, accessory or policy" when all three are.
- **Decide-all**: "Add as new" sets every remaining row that allows it, which leaves policy rows undecided (as today for a firearm that can't be duplicated). It is disabled when no remaining row allows it, as when every match is a policy.
- **Replace confirmation**:
  - **Title:** "Replace {counts}?", with policies counted ("Replace 2 firearms and 1 insurance policy?"), in the order the report counts them. The confirm button names the kinds: "Replace policy", "Replace firearms and policies".
  - **Description:** "Their details will be overwritten with the spreadsheet's values." Then "Their photos and documents are kept." only when a firearm or accessory is among them.
    _Amended by [spec 025](../../025-export-documents/contracts/ui.md#import-replace-confirmation): when only policies are replaced it says "Their documents are kept."_
- **Warnings note**: unchanged. A firearm whose policy row failed is a row error, not a warning (D4 A).

## 4. Screens walk

- **Export:** no new screen. The seeded collection already has policies, so the walk's Export shots (`13-export`, `63-export-accessories-disclosure`) show the policy count and the note's sentence.
- **Import:** the walk gains one shot of the import report for the policy sample (shot `105-import-report-policies`: `import-policies.csv` with `import-policies-firearms.csv`, from the seed's import samples). It shows:
  - a policy row matching a seeded policy, with two choices;
  - a failed policy row;
  - the firearm row that named it.
