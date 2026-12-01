# Contract: spreadsheet changes

Both record tables (firearm and accessory) gain `acquisition_type`, just before `acquisition_source`. Import reads columns by header, so order doesn't matter to it.

| Column | Export | Import |
|---|---|---|
| `acquisition_type` | `bought`, `traded`, `gifted`, `inherited`, `built`, `other`, or blank | Optional column. Either the stored value or the shown name (Bought, Traded, Gift, Inherited, Built, Other), any letter case. Blank = not recorded. Any other value fails the row: `acquisition_type must be bought, traded, gifted, inherited, built or other, not "<value>".` |
| `acquisition_source` | the recorded text | As before, plus: control characters fail the row, and the value is snapped as `make` is (004 FR-026), across both tables and the values on record, each change in the report. Maximum 200 characters. |

**Blank import spreadsheet** hints:

- `acquisition_type`: "Optional. How it was acquired. One of: bought, traded, gifted, inherited, built, other."
- `acquisition_source`: "Optional. Who or where it came from, for example a shop or a person."
