import "../../components/coverageBar.css";
import { Button, Icon } from "../../components";
import { daysUntil } from "../../lib/dates";
import { formatDollars } from "../../lib/money";
import { useCollection } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { coverageShortfall } from "../insurance/coverage";
import { accessoryRecord, firearmRecord, type InsuranceRecord } from "../insurance/records";
import { countKinds, describeCounts, type RecordCounts } from "../mounts/recordCounts";

type Key = "covered" | "under" | "uninsured" | "unconfirmed";

/** 039 FR-003 to FR-005: how much of the collection's value is covered,
 * under-insured, uninsured or can't be confirmed, firearms and accessories
 * together, and which policies are lapsing, at the top of the Collection page.
 * It replaces 001's attention banner (039 FR-010). Each segment differs in shape
 * as well as color (washed and outlined, striped, solid, hatched), and the legend says it
 * in words, so color is never the only signal (039 FR-008). It is the whole
 * collection's, whatever the page's search and filters (021 FR-011). */
export function CoverageSummary() {
  const { firearms, accessories, policies, summary } = useCollection();
  const { open } = useNavigation();

  const active: InsuranceRecord[] = [
    ...firearms.filter((f) => f.status === "active").map(firearmRecord),
    ...accessories.filter((a) => a.status === "active").map(accessoryRecord),
  ];
  // 020 FR-001: a record with no value adds nothing; $0 is a value with nothing to cover.
  const valued = active.filter((r) => (r.estimatedValue ?? 0) > 0);
  const WARNINGS: Record<Key, InsuranceRecord["insuranceWarning"][]> = {
    covered: ["none"],
    under: ["under_insured"],
    uninsured: ["uninsured"],
    // 026 FR-018, 029 FR-014: neither covered nor known to be short.
    unconfirmed: ["limit_not_recorded", "locations_not_recorded"],
  };
  const split = (key: Key) => valued.filter((r) => WARNINGS[key].includes(r.insuranceWarning));
  const value = (records: InsuranceRecord[]) =>
    records.reduce((n, r) => n + (r.estimatedValue ?? 0), 0);
  const segments: {
    key: Key;
    label: string;
    value: number;
    shown: number;
    counts: RecordCounts;
    short?: boolean;
  }[] = (["covered", "under", "uninsured", "unconfirmed"] as const)
    .map((key) => {
      const records = split(key);
      return {
        key,
        label: {
          covered: "Covered",
          under: "Under-insured",
          uninsured: "Uninsured",
          unconfirmed: "Can’t be confirmed",
        }[key],
        value: value(records),
        // As the Insurance page's legend: the gap, not the whole value.
        shown: key === "under" && records.length > 0 ? coverageShortfall(summary) : value(records),
        short: key === "under",
        counts: countKinds(records.map((r) => r.label.record)),
      };
    })
    .filter((s) => s.value > 0);
  const total = segments.reduce((n, s) => n + s.value, 0);

  // The backend's warning flags, which already leave out a blanket policy
  // that has been renewed or replaced (001 FR-028).
  const lapsing = policies.filter((policy) => policy.expiredWarning || policy.expiringWarning);
  if (total === 0 && lapsing.length === 0) return null;

  return (
    <section className="hd-summary" aria-label="Coverage of the collection's value">
      {total > 0 && (
        <>
          <div className="hd-coverbar" aria-hidden>
            {segments.map((s) => (
              <span
                key={s.key}
                className={`hd-coverbar__seg hd-coverbar__seg--${s.key}`}
                style={{ flexGrow: s.value }}
              />
            ))}
          </div>
          <ul className="hd-summary__legend">
            {segments.map((s) => (
              <li key={s.key}>
                <span className={`hd-coverbar__swatch hd-coverbar__seg--${s.key}`} aria-hidden />
                <span className="hd-summary__label">{s.label}</span>
                <strong className="hd-num">{formatDollars(s.shown)}</strong>
                {s.short && <span className="hd-muted">short</span>}
                <span className="hd-muted hd-num">{describeCounts(s.counts)}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      <div className="hd-summary__notices">
        {lapsing.map((policy) => {
          const daysLeft = daysUntil(policy.effectiveEndDate);
          return (
            <span key={policy.id} className="hd-summary__notice">
              <Icon name="alert" size={14} strokeWidth={2} />
              {policy.expiredWarning
                ? `“${policy.name}” has expired`
                : `“${policy.name}” expires in ${daysLeft} ${daysLeft === 1 ? "day" : "days"}`}
            </span>
          );
        })}
        <Button variant="secondary" size="sm" onClick={() => open({ page: "insurance" })}>
          Review insurance
        </Button>
      </div>
    </section>
  );
}
