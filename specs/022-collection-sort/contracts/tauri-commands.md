# Contract: Tauri Commands (Sort the Collection)

Amends `list_firearms` ([001](../../001-firearms-inventory/contracts/tauri-commands.md#list_firearms)) and `list_accessories` ([006](../../006-accessory-links/contracts/tauri-commands.md#accessories-new)). No command is added or removed; session gating, error codes and the other fields are unchanged.

## Shared shape

```ts
type SortBy =
  | "make_model"           // the default
  | "estimated_value"
  | "acquisition_price"
  | "acquisition_date"
  | "year_of_manufacture"  // list_firearms only
  | "created_at"
  | "updated_at";

type SortDirection = "asc" | "desc";

type ListSort = { by: SortBy; direction: SortDirection };  // both required
```

_Amended by [spec 023](../../023-value-and-audit-dates/spec.md): `SortBy` also takes `"value_updated_on"` and `"verified_on"`, for both commands; they carry no `sortValue`, since every summary carries both dates (023 contracts/tauri-commands.md, 023 research.md §6)._

## `list_firearms`

- **Input** gains `sort?: ListSort`. Absent, it is `{ by: "make_model", direction: "asc" }`, the order before this feature.
- **Order**: within each group (the groups keep their order), and across search results and disposed firearms shown, by the sorted value in `direction`, firearms with none last in both directions, then make, then model, then id, ascending. `make_model` orders by make, then model, in `direction`, then id ascending. Research.md §2 gives the values and why dates compare as text.
- **Output**: each `FirearmSummary` gains `sortValue?: number | string`: for `acquisition_price` (whole dollars) and `year_of_manufacture`, a number; for `acquisition_date` (`YYYY-MM-DD`), `created_at` and `updated_at` (`YYYY-MM-DD HH:MM:SS`, UTC), a string. Absent for `make_model` and `estimated_value`, and when the firearm has nothing recorded.
- **Errors**: a `sort` outside these shapes is `VALIDATION_ERROR`, as any malformed input.
- **Performance**: within 500 ms at 10,000 firearms for every `by` and `direction`, with and without `query` and `groupBy` (022 FR-014).

## `list_accessories`

- **Input** (`ListAccessoriesInput`) gains `sort?: ListSort`, as above. `year_of_manufacture` is `VALIDATION_ERROR` ("Accessories have no year of manufacture.").
- **Order**: as `list_firearms`, the ties being make, model, the kind's place in the kinds list, then id, ascending: the order before this feature, plus the id.
- **Output**: each `AccessorySummary` gains `sortValue?: number | string`, as above.

## `get_export_scope`, `export_collection`

No change of shape. The `filter` they take is a `ListFirearmsInput`, so it carries the page's `groupBy` as well as its `sort`; with `scope: "filtered"`, the spreadsheet lists the matched firearms in the page's order, group by group when it is grouped, followed, as before, by the firearms mounted on them that the filter didn't match, in id order (022 FR-012).
