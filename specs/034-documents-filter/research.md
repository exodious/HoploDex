# Research: Documents Filter

## §1 What "has documents" is tested by

**Decision**: an `EXISTS (SELECT 1 FROM document_attachments d WHERE d.firearm_id = f.id)` term in `list_firearms`'s one statement, `d.accessory_id = a.id` in `list_accessories`, bound to the choice as 021's photo term is: `(:documents = 'any' OR (:documents = 'with') = EXISTS (…))`.

**Rationale**: `document_attachments.firearm_id`, `.accessory_id` and `.policy_id` are each the leading column of an index (`idx_document_attachments_firearm`, `_accessory`, `_policy`; 0001, 0004, 0005, 0009), so the term is one index probe per row the other terms leave, as 021 research.md §1 found for photos. It reads the documents themselves, so FR-002's own-documents rule is exact, and a deleted document needs no bookkeeping (FR-005).

**Alternatives considered**: a stored count or flag on the record. Rejected: a column would need a migration, and a second place to keep right.

## §2 The wire shape

**Decision**: the existing `PhotoFilter` enum (`any` | `with` | `without`, serialized lowercase, default `Any`) is reused for documents under a second name, `pub type DocumentFilter = PhotoFilter` in Rust and `export type DocumentFilter = PhotoFilter` in TypeScript, with a doc comment saying what each is for. `ListFirearmsInput`, `ListAccessoriesInput` and `list_insurance_policies` gain `documents: DocumentFilter`, `#[serde(default)]` to `Any`, so every existing caller, test and the export keep their meaning.

**Rationale**: the same three states, the same `as_sql`. A second enum would copy 20 lines; renaming `PhotoFilter` would touch a dozen files for a word.

**Alternatives considered**: a `Presence` enum replacing `PhotoFilter` (a rename across Rust, TypeScript and 021's contracts, for no behavior); `hasDocuments?: boolean` (three states in an optional boolean read worse).

## §3 The export's "Current results"

**Decision**: nothing in Rust. The export's `filter` is a `ListFirearmsInput` (`import_export.rs`), so it carries `documents` once the field exists and the dialog fills it. The dialog's `exportFilter` adds `documents`, and its `currentResults` description adds " with documents" / " without documents" after the photos words (and before 023's date words), as it words photos.

**Rationale**: spec FR-010; 021 research.md §2 and 023 FR-015 did the same for photos and the dates.

## §4 The Filter menu

**Decision**: `FilterMenu` gains the Documents group after Photos. `Filters`, `NO_FILTERS`, `filtersOn` and `narrows` in `browse/types.ts` gain `documents`, so the count on the button, Reset all, the heading's "N of M" and the empty state all follow from the one definition each page already uses. Both pages' browse state (`BrowseState`, `AccessoryBrowseState`) and `AppShell`'s initial states gain `documents: "any"`.

**Rationale**: spec FR-001, FR-006 to FR-009; 021 research.md §4.

## §5 The Insurance page

**Decision**: the policies' list command takes the choice and answers as it answers a search. `list_insurance_policies` gains `documents: Option<DocumentFilter>` and `ops::list_policy_views_with(conn, query, documents)` keeps the policies that meet both (an `EXISTS` over `document_attachments.policy_id`); `ops::list_policy_views(conn, query)` stays and calls it with `Any`, so no existing caller changes. On the page, `usePolicySearch` takes the choice as well: when the search is blank and the choice is Any it answers nothing and the store's list shows whole; otherwise it asks for the matching ids and the cards are the store's policies in those ids, as today for a search. Navigating to the page mounts it, so it asks again and a policy whose last document was deleted drops out (spec US6-6).

**Rationale**: policies in the store (`CollectionProvider`) carry no document count (it is only on `PolicyDeletionImpact`), and adding one to every policy view would make every list pay for a number only this filter reads. The page already treats "ask the server which policies match" as one flow with a pending state that keeps the whole list from flashing (024 research.md §5); the filter joins that flow instead of making a second one.

**Alternatives considered**: a `documentCount` on `InsurancePolicyView`, filtered on the page. Rejected as above, and the count would go stale until the store reloads.

The page's filter control is `PolicyFilterMenu`, exported from `FilterMenu.tsx` beside `FilterMenu`: the same trigger button and a single Documents group. The state (`policyDocuments`) lives in `AppShell` beside `policySearch`, so it lasts while moving between pages and starts at Any with each open.

## §6 The headings and empty states

**Decision**: collection and Accessories: unchanged code paths (`narrows`, `filtersOn`). Insurance: the "Policies" heading's count reads "N of M" while `query` or the choice narrows; a results line says "N policies match “q”. Clear search" only with a search, as today; with the filter only and nothing matching, an empty block reads "No policies match the filter." with a "Reset filters" link; with a search and nothing matching, today's text stays and "Reset filters" is added while the filter is on (spec FR-016).

## §7 Performance (Principle IV)

One `EXISTS` index probe per candidate row, on the 021 pattern. `performance_test.rs` gains the documents rows beside the photo rows (10,000 records, half with documents, each choice, with and without a search, grouped and not), release-only as its siblings. The Insurance list is tens of policies; its query adds one probe per policy.

## §8 Test plan notes

Rust tests add real documents through `document_ops::add_document` (as `main_collection.rs` does). `query_plan_test.rs` gains the documents index rows beside the photos ones (`idx_document_attachments_firearm` / `_accessory` / `_policy` used, no full scan).

## §9 Attack surface

Unchanged. An enum field on three existing session-scoped read commands' input (`list_firearms`, `list_accessories`, `list_insurance_policies`); no new command, path, capability, file or **Accepted** risk. The enum is a closed set serde refuses outside (`VALIDATION_ERROR`). Nothing new is logged: the choice is not a record's value.

## §10 Seed

No data-model change, so `tests/human_seed_coverage_test.rs` is not triggered. The seed (`support/main_collection.rs`) already gives documents to firearms and to a policy; whether it has an accessory with one is checked in tasks, and one is added if not, so the Accessories page's filter has both kinds to show in the screenshots and manual checks.
