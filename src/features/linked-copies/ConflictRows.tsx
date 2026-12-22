import { Button } from "../../components";
import { keepEnterOut } from "../../components/radioKeys";
import { choosing } from "./choosing";
import type { Choice, Conflict } from "./types";

// The rows of Settle conflicts and of the comparison with another copy: one
// table per record, a choice on each row, none made for the person (042
// FR-008, FR-009, FR-023). Everything shown was written by another copy, so it
// is text only (042 FR-016).

interface Props {
  rows: Conflict[];
  chosen: Record<string, Choice>;
  onChoose: (changes: Record<string, Choice>) => void;
  /** The heading of the other side's column for a row. */
  otherName: (row: Conflict) => string;
  /** Offers "Keep all mine" for a record. */
  shortcuts?: boolean;
}

function recordsOf(rows: Conflict[]): { id: string; label: string; rows: Conflict[] }[] {
  const records = new Map<string, { id: string; label: string; rows: Conflict[] }>();
  for (const row of rows) {
    const label = row.label ?? "Unnamed record";
    // By copy too: a table names one in its column heading.
    const id = `${row.kind}:${row.uid}:${row.from}:${label}`;
    const record = records.get(id) ?? { id, label, rows: [] };
    record.rows.push(row);
    records.set(id, record);
  }
  return [...records.values()];
}

export function ConflictRows({ rows, chosen, onChoose, otherName, shortcuts = false }: Props) {
  const all = (to: Choice, of: Conflict[]) => onChoose(choosing(to, of));
  return (
    <div className="hd-link-rows">
      {recordsOf(rows).map((record, index) => (
        <div
          key={record.id}
          className="hd-link-record"
          role="group"
          aria-labelledby={`hd-link-record-${index}`}
        >
          <div className="hd-link-record__head">
            <h3 id={`hd-link-record-${index}`}>{record.label}</h3>
            {shortcuts && (
              <div className="hd-link-bulk">
                <Button size="sm" onClick={() => all("mine", record.rows)}>
                  Keep all mine
                </Button>
                <Button size="sm" onClick={() => all("theirs", record.rows)}>
                  Take all theirs
                </Button>
              </div>
            )}
          </div>
          <table className="hd-table hd-link-table">
            <thead>
              <tr>
                <th scope="col">Field</th>
                <th scope="col">This copy</th>
                <th scope="col">{otherName(record.rows[0])}</th>
                <th scope="col">Your choice</th>
              </tr>
            </thead>
            <tbody>
              {record.rows.map((row) => (
                <tr key={row.key}>
                  <th scope="row">{row.groupLabel}</th>
                  {row.refusal ? (
                    <td colSpan={2}>
                      <p className="hd-link-refusal">{row.refusal}</p>
                    </td>
                  ) : (
                    <>
                      <td>{row.mine ?? "—"}</td>
                      <td>{row.theirs ?? "—"}</td>
                    </>
                  )}
                  <td>
                    <div
                      className="hd-link-choices"
                      role="radiogroup"
                      aria-label={`${record.label}: ${row.groupLabel}`}
                    >
                      {row.choices.map((choice) => (
                        <label key={choice.value}>
                          <input
                            type="radio"
                            name={`choice-${row.key}`}
                            checked={chosen[row.key] === choice.value}
                            onChange={() => onChoose({ [row.key]: choice.value })}
                            onKeyDown={keepEnterOut}
                          />
                          {choice.label}
                        </label>
                      ))}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ))}
    </div>
  );
}
