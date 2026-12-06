# Data Model: Import Links

No schema change, no migration and no stored column. A label lives only in the running import.

| Name | Where | Lifetime |
|------|-------|----------|
| label | the `label` cell of a firearm or accessory row | read when the file is read; held in `Run`'s label map until the mounts are made; kept with the import's unresolved conflicts until they are resolved or the import is dropped |

`LabelRow`: the table and row number of a labelled row, and the record it became, matched or was added as a duplicate, or none if it failed. `LabelMount`: a mount made by label (its row, record and record ID, cells, the host it was left on and the warning it got), kept like the labels, to make again after a duplicate. Never written to the database, the troubleshooting log, an export or the machine's settings.

The human-testing seed (`examples/human_seed.rs`) gains import samples that use the column (research.md §9); the database seed has nothing to add.
