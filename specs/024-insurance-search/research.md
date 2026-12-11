# Research: Search the Insurance Page

## §1. The same matching needs the same kind of index

**Decision**: a new step, `0005_policy_search`, creates `insurance_policies_fts`: an external-content FTS5 table over `name`, `policy_number`, `insurance_company`, `company_contact`, `agent_name`, `agent_contact` and `notes`, `tokenize = 'trigram remove_diacritics 1'`, with insert, delete and update triggers written as `accessories_fts`'s are, then `'rebuild'` to index the policies already there.

**Rationale**: the other searches ignore case and accents because their trigram tokenizer does. `LIKE` ignores only ASCII case.

**Alternatives**: `LIKE` for every length (no migration, but "societe" would not find "Société"); filtering in the web view (a second, different matching, and it would need every document's name there).

## §2. One command, one optional query

**Decision**: `list_insurance_policies` takes `query?: string`. Absent, empty or only spaces lists every policy, as today. Otherwise it returns the policies that match, in the same order and shape. A policy matches through its own index, or through `document_names_fts` joined to `document_attachments.policy_id`, which already indexes every owner's document names (019 research.md §2). One or two characters use `LIKE` over the seven columns and over its documents' names, as `list_firearms` and `list_accessories` do.

**Rationale**: both other lists take a `query` on their list command. No new command, so no new ACL entry.

**Alternatives**: a command returning only matching ids (cheaper to serialize, but a new command for at most a few hundred rows).

## §3. `SearchTerms`

**Decision**: trimming, the quoted FTS5 phrase, the three-character rule and the `LIKE` escaping move to `commands/search_terms.rs`, used by all three searches.

**Rationale**: a third real copy (constitution I), and "the same matching" is then one piece of code.

## §4. Deleting a policy

**Decision**: `delete_policy` always calls `db::reclaim_deleted_record` (today only when the policy had documents), and that function's list of indexes gains `insurance_policies_fts`.

**Rationale**: FTS5 keeps a deleted row's words in its segments until they are merged (004 research.md §14), so every policy delete now leaves words to clear. Its cost, a `VACUUM`, is the one a firearm delete already pays and 019's timing already covers for a policy.

_Amended 2026-12-10 ([issue 417](https://github.com/exodious/HoploDex/issues/417)): a delete no longer runs `VACUUM`; it returns the freed pages, and the next close or lock rewrites the file ([the database](../../docs/architecture/database.md))._

## §5. The page

**Decision**: the query is `AppShell` state, passed to `InsurancePage` as the other pages get their browse state, so it lasts while the database is open. The page fetches the matches when the debounced query or the collection's `revision` changes, keeps the matching ids with the query they answer, and filters the store's policies by them. The results line quotes that query, so it always describes the cards shown. Until the first answer for a search, typing leaves every card listed; coming back to the page with a search on lists none, so the full list doesn't flash.

**Rationale**: the cards keep coming from the one collection store, so a card never shows stale details, and a deleted policy leaves the results at once.

## §6. Performance

One statement over at most a few hundred policies and the two indexes. A search of three or more characters goes through the trigram indexes. A shorter one scans the policies' columns and each policy's document names.

A document's name is stored after its bytes in its row, so SQLite would read a whole file to reach the name. The first release timing showed it: about 245 ms for a short search with only 100 MiB of policy documents, which real documents would multiply many times over. **Decision**: the step redefines `idx_document_attachments_policy` as `(policy_id, original_filename)`, so a short search reads names from the index alone (`query_plan_test.rs` holds it to that). **Alternative**: moving `file_bytes` to the end of the row, a table rebuild that rewrites every file.

The command also loads the insurance context for each policy's status, which `get_value_summary` already does within its budget at 10,000 records.
