# Data Model: Acquisition Details

## Step `0007_acquisition_type`

On `firearms` and on `accessories`:

```sql
ALTER TABLE <table> ADD COLUMN acquisition_type TEXT
    CHECK (acquisition_type IS NULL
           OR acquisition_type IN ('bought', 'traded', 'gifted', 'inherited', 'built', 'other'));
CREATE INDEX idx_<table>_acquisition_source ON <table> (acquisition_source)
    WHERE acquisition_source IS NOT NULL;
```

Then `firearms_fts` and `accessories_fts` and their three triggers each are dropped, recreated and filled (research.md §1). `firearms_fts` gains `acquisition_source` and `acquisition_type_name`; `accessories_fts`, which has `acquisition_source`, gains `acquisition_type_name`. The name is the label:

| Stored | Label |
|---|---|
| `bought` | Bought |
| `traded` | Traded |
| `gifted` | Gift |
| `inherited` | Inherited |
| `built` | Built |
| `other` | Other |
| NULL | (none; "Not recorded" on a record, "Unspecified" as a group) |

Each `_after_update` trigger stays as `0006_review_dates` left it (023 research.md §4): `AFTER UPDATE OF` the columns its body reads, with `acquisition_source` and `acquisition_type` added to the firearms' list and `acquisition_type` to the accessories'.

No existing row changes.

## Validation

| Field | Rule |
|---|---|
| `acquisitionType` | optional; one of the stored values |
| `acquisitionSource` | optional; trimmed, blank stored as NULL; at most 200 characters (checked on every save, 008); no control characters (checked when the value is new or changed) |
