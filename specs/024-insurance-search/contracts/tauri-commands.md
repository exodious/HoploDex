# Contract: Tauri commands (spec 024)

A change to [001's `list_insurance_policies`](../../001-firearms-inventory/contracts/tauri-commands.md#list_insurance_policies). No command is added or removed, and the ACL manifest is unchanged.

## `list_insurance_policies({ query?: string }) → InsurancePolicy[]`

- `query` absent, empty or only spaces: every policy, as before.
- Otherwise: the policies whose name, policy number, insurance company, company contact, agent name, agent contact or notes contain the trimmed text, or one of whose own documents' file names does. From three characters, ignoring letter case and accents; one or two characters ignore ASCII case, as `list_firearms` does. The text is matched literally.
- The order (by name) and each policy's shape, derived status included, are unchanged. Nothing says what matched.

## `delete_insurance_policy` (amended behaviour)

After the commit the search indexes are merged and the file vacuumed on every delete, not only when the policy had documents. Input and output are unchanged.

## Unchanged

`list_firearms`, `list_accessories` and `export_collection`: a policy's details and documents make no firearm or accessory match.
