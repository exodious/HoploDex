import type { SummaryLine } from "./types";
import "./linked-copies.css";

const sender = (line: SummaryLine) => {
  const all = [line.from, ...(line.alsoFrom ?? [])];
  if (all.length === 1) return `from “${line.from}”`;
  return `from ${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}`;
};

function Group({ title, did, lines }: { title: string; did?: string; lines: SummaryLine[] }) {
  if (lines.length === 0) return null;
  return (
    <section>
      <h3>{`${title} (${lines.length})`}</h3>
      <ul className="hd-link-list hd-link-summary__lines">
        {lines.map((line, index) => (
          <li key={index}>
            <span className="hd-link-summary__label">{line.label}</span>
            <span>{did ?? line.groups.join(", ")}</span>
            <span className="hd-link-summary__from">{sender(line)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** New, Changed and Deleted records, for what was applied and what will be.
 * Every name in it is another copy's text. */
export function SummaryGroups({
  summary,
}: {
  summary: { new: SummaryLine[]; changed: SummaryLine[]; deleted: SummaryLine[] };
}) {
  return (
    <div className="hd-link-summary hd-form-section">
      <Group title="New" did="Added" lines={summary.new} />
      <Group title="Changed" lines={summary.changed} />
      <Group title="Deleted" did="Deleted" lines={summary.deleted} />
    </div>
  );
}
