import { useState } from "react";
import type { Ref } from "react";
import { Badge, Button, Disclosure, InsuranceWarningBadge } from "../../components";
import { formatDate } from "../../lib/dates";
import { formatDollars } from "../../lib/money";
import { useStorageLocations } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import type { AccessorySummary } from "../accessories/types";
import type { FirearmSummary } from "../browse/types";
import { RecordName } from "../mounts/RecordName";
import type { RecordLabel, RecordRef } from "../mounts/types";
import { expiryLabel } from "./coverage";
import { countKinds, describeCounts, kindHeading } from "../mounts/recordCounts";
import { accessoryRecord, firearmRecord, refKey, type InsuranceRecord } from "./records";
import type { BlanketSummary, InsurancePolicy, OverLimit, PolicySummary } from "./types";

/** One policy: its term, its blanket usage when it is the blanket policy in
 * force, the firearms and accessories scheduled under it, and contacts (001 FR-015, FR-027,
 * FR-028, FR-036). */
export function PolicyCard({
  policy,
  blanket,
  summary,
  firearms,
  accessories,
  activeRecords,
  onOpen,
  onEdit,
  onDelete,
  onRestoreFromBackup,
  actionsRef,
}: {
  policy: InsurancePolicy;
  /** The blanket policy in force today, if any. */
  blanket: BlanketSummary | null;
  /** Makes the name a link to the policy's own page; omitted on that page. */
  onOpen?: () => void;
  summary: PolicySummary | undefined;
  /** The active firearms scheduled under this policy. */
  firearms: FirearmSummary[];
  /** The active accessories scheduled under this policy (006 FR-009). */
  accessories: AccessorySummary[];
  /** Every active firearm and accessory, to name those over the limit per
   * record (026 FR-011). */
  activeRecords: InsuranceRecord[];
  onEdit: () => void;
  onDelete: () => void;
  /** Offered only on the policy's own page (031 FR-001). */
  onRestoreFromBackup?: () => void;
  /** The card's actions: the policy page pins a strip once they scroll away. */
  actionsRef?: Ref<HTMLDivElement>;
}) {
  const scheduledAmounts = new Map(
    (summary?.individuallyScheduled ?? []).map((s) => [refKey(s.record), s]),
  );
  const scheduled = [...firearms.map(firearmRecord), ...accessories.map(accessoryRecord)];
  const limit = policy.blanketCoverageLimit;
  const inForce = blanket?.policyId === policy.id ? blanket : null;

  return (
    <article className="hd-policy" aria-labelledby={`policy-${policy.id}`}>
      <header className="hd-policy__head">
        <div className="hd-policy__title">
          <h3
            className="hd-policy__name"
            id={`policy-${policy.id}`}
            // On its own page, the pinned strip's "back to top" focuses it.
            tabIndex={onOpen ? undefined : -1}
          >
            {onOpen ? (
              <button type="button" className="hd-policy__open" onClick={onOpen}>
                {policy.name}
              </button>
            ) : (
              policy.name
            )}
          </h3>
          <p className="hd-policy__meta">
            {policy.insuranceCompany} · Policy{" "}
            <span className="hd-serial">{policy.policyNumber}</span>
          </p>
        </div>
        <div className="hd-policy__actions" ref={actionsRef}>
          <Button size="sm" icon="pencil" onClick={onEdit}>
            Edit
          </Button>
          {onRestoreFromBackup && (
            <Button size="sm" icon="archive" onClick={onRestoreFromBackup}>
              Restore from backup…
            </Button>
          )}
          <Button
            size="sm"
            variant="ghost"
            icon="trash"
            aria-label={`Delete ${policy.name}`}
            onClick={onDelete}
          />
        </div>
      </header>

      <div className="hd-policy__term">
        <span>
          {formatDate(policy.effectiveStartDate)} – {formatDate(policy.effectiveEndDate)}
        </span>
        <TermBadge policy={policy} />
      </div>
      {policy.isExpired && policy.expiredWarning && (
        <p className="hd-policy__alert">
          {scheduled.length > 0
            ? "Every firearm or accessory with an estimated value scheduled on an expired policy counts as uninsured. If it has been renewed, edit the end date."
            : "If it has been renewed, edit the end date."}
        </p>
      )}

      {limit != null &&
        (inForce ? (
          <UnscheduledCoverage
            policy={policy}
            limit={limit}
            inForce={inForce}
            records={activeRecords}
          />
        ) : (
          <div className="hd-policy__block">
            <p className="hd-muted">
              Unscheduled coverage limit <span className="hd-num">{formatDollars(limit)}</span> —
              not in force, so it covers nothing.
            </p>
            {policy.limitPerRecord == null && <LimitNotRecorded />}
            <AppliesAt policy={policy} />
          </div>
        ))}

      {scheduled.length > 0 && (
        <div className="hd-policy__block">
          <div className="hd-policy__block-head">
            <span className="hd-eyebrow">Scheduled individually</span>
          </div>
          <ScheduledTable
            records={scheduled}
            amounts={scheduledAmounts}
            expired={policy.isExpired}
          />
        </div>
      )}

      {(policy.companyContact || policy.agentName || policy.agentContact) && (
        <dl className="hd-policy__contacts">
          {policy.companyContact && (
            <div>
              <dt>Company</dt>
              <dd>{policy.companyContact}</dd>
            </div>
          )}
          {(policy.agentName || policy.agentContact) && (
            <div>
              <dt>Agent</dt>
              <dd>{[policy.agentName, policy.agentContact].filter(Boolean).join(" · ")}</dd>
            </div>
          )}
        </dl>
      )}

      {policy.notes && (
        <div className="hd-policy__notes">
          <span className="hd-eyebrow">Notes</span>
          <p>{policy.notes}</p>
        </div>
      )}
    </article>
  );
}

/** 029 FR-007, FR-011: where the unscheduled coverage applies, or that it
 * isn't recorded, in place of any claim about what is covered (029 FR-014). */
function AppliesAt({ policy }: { policy: InsurancePolicy }) {
  const { locations } = useStorageLocations();
  if (policy.coversEveryStorageLocation == null) {
    return (
      <p className="hd-policy__alert hd-policy__alert--block">
        <InsuranceWarningBadge kind="locations_not_recorded" /> Where this policy’s unscheduled
        coverage applies isn’t recorded, so coverage can’t be confirmed. Edit the policy to choose.
      </p>
    );
  }
  const names = policy.storageLocationIds
    .map((id) => locations.find((l) => l.id === id)?.name)
    .filter((name): name is string => name != null);
  return (
    <p className="hd-policy__note">
      Applies at: {policy.coversEveryStorageLocation ? "every location" : names.join(", ")}
    </p>
  );
}

/** 026 FR-018: said wherever a limit per record is missing, in place of any
 * claim about what is covered. */
function LimitNotRecorded() {
  return (
    <p className="hd-policy__alert hd-policy__alert--block">
      <InsuranceWarningBadge kind="limit_not_recorded" /> The limit per firearm or accessory isn’t
      recorded, so coverage can’t be confirmed. Edit the policy to enter it.
    </p>
  );
}

/** What the unscheduled coverage in force pays toward, against its limit
 * (001 FR-036, 026 FR-005, FR-010). */
function UnscheduledCoverage({
  policy,
  limit,
  inForce,
  records,
}: {
  policy: InsurancePolicy;
  limit: number;
  inForce: BlanketSummary;
  records: InsuranceRecord[];
}) {
  const each = inForce.limitPerRecord;
  const counted = inForce.countedTotal;
  return (
    <div className="hd-policy__block">
      <div className="hd-policy__block-head">
        <span className="hd-eyebrow">Unscheduled coverage</span>
        <span className="hd-muted hd-num">
          {`${plural(inForce.firearmCount, "firearm", "firearms")} and ${plural(inForce.accessoryCount, "accessory", "accessories")}`}
        </span>
      </div>
      <Meter value={counted} limit={limit} />
      <p className="hd-policy__figures">
        <strong className="hd-num">{formatDollars(counted)}</strong>
        <span className="hd-muted">
          {" "}
          of <span className="hd-num">{formatDollars(limit)}</span> limit
        </span>
        {counted > limit ? (
          <InsuranceWarningBadge
            kind="under_insured"
            label={`Over by ${formatDollars(counted - limit)}`}
          />
        ) : (
          each != null &&
          policy.coversEveryStorageLocation != null && (
            <span className="hd-muted hd-num"> · {formatDollars(limit - counted)} to spare</span>
          )
        )}
      </p>
      {counted < inForce.total && (
        <p className="hd-policy__note">
          The records it covers are worth {formatDollars(inForce.total)}; only{" "}
          {formatDollars(counted)} counts, because of the limit per firearm or accessory.
        </p>
      )}
      <AppliesAt policy={policy} />
      {each == null ? (
        <LimitNotRecorded />
      ) : (
        <p className="hd-policy__note">
          Covers every firearm and accessory not scheduled individually, paying at most{" "}
          <span className="hd-num">{formatDollars(each)}</span> for each. A firearm and its mounted
          accessories count {inForce.mountedAccessoriesShareLimit ? "together" : "separately"}.
        </p>
      )}
      {!policy.coversUnattachedAccessories && (
        <p className="hd-policy__note">Accessories not mounted on a firearm aren’t covered.</p>
      )}
      {each != null && inForce.overLimitPerRecord.length > 0 && (
        <OverLimitList limit={each} over={inForce.overLimitPerRecord} records={records} />
      )}
    </div>
  );
}

/** 026 FR-011: one warning line that opens into what is over the limit per
 * record. A firearm counted with its accessories is one row. */
function OverLimitList({
  limit,
  over,
  records,
}: {
  limit: number;
  over: OverLimit[];
  records: InsuranceRecord[];
}) {
  const [open, setOpen] = useState(false);
  const named = new Map(records.map((record) => [refKey(record.label.record), record.label]));
  const members = over.flatMap((unit) => unit.members);
  const short = over.reduce((total, unit) => total + unit.short, 0);
  const others = (unit: OverLimit) =>
    unit.members.filter((member) => !sameRecord(member, unit.record)).length;
  return (
    <div className="hd-policy__over">
      <Disclosure
        title={
          <InsuranceWarningBadge
            kind="under_insured"
            label={`Over the ${formatDollars(limit)} limit: ${describeCounts(countKinds(members))}`}
          />
        }
        summary={`${formatDollars(short)} short`}
        open={open}
        onOpenChange={setOpen}
      >
        <table className="hd-mini-table hd-mini-table--over" role="table">
          <thead role="rowgroup">
            <tr role="row">
              <th scope="col" role="columnheader">
                {kindHeading(countKinds(over.map((unit) => unit.record)))}
              </th>
              <th scope="col" role="columnheader" className="hd-table__num">
                Value
              </th>
              <th scope="col" role="columnheader" className="hd-table__num">
                Short by
              </th>
            </tr>
          </thead>
          <tbody role="rowgroup">
            {over.map((unit) => {
              const label = named.get(refKey(unit.record));
              const mounted = others(unit);
              return (
                <tr key={refKey(unit.record)} role="row">
                  <td role="cell">
                    {label && <RecordLink label={label} />}
                    {mounted > 0 && (
                      <span className="hd-muted">
                        {" "}
                        with {plural(mounted, "accessory", "accessories")}
                      </span>
                    )}
                    {label?.serialNumber && (
                      <span className="hd-serial hd-mini-table__serial">{label.serialNumber}</span>
                    )}
                  </td>
                  <td role="cell" className="hd-table__num hd-num">
                    {formatDollars(unit.value)}
                  </td>
                  <td role="cell" className="hd-table__num hd-num">
                    {formatDollars(unit.short)}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </Disclosure>
    </div>
  );
}

const sameRecord = (a: RecordRef, b: RecordRef) => a.kind === b.kind && a.id === b.id;

/** The policy's state today. Which warnings show is the backend's call, so a
 * blanket policy that a successor has taken over from reads as history
 * rather than a lapse (001 FR-028). */
function TermBadge({ policy }: { policy: InsurancePolicy }) {
  if (policy.expiredWarning) {
    return <InsuranceWarningBadge kind="expired" label={expiryLabel(policy)} />;
  }
  if (policy.isExpired) {
    return <Badge tone="neutral">Ended {formatDate(policy.effectiveEndDate)}</Badge>;
  }
  if (policy.expiringWarning) {
    return <InsuranceWarningBadge kind="expiring_soon" label={expiryLabel(policy)} />;
  }
  if (!policy.isInForce) {
    return <Badge tone="info">Starts {formatDate(policy.effectiveStartDate)}</Badge>;
  }
  return <Badge tone="ok">In force</Badge>;
}

function Meter({ value, limit }: { value: number; limit: number }) {
  const over = value > limit;
  const fill = limit > 0 ? Math.min(value / limit, 1) : value > 0 ? 1 : 0;
  return (
    <div className={over ? "hd-meter hd-meter--over" : "hd-meter"} aria-hidden>
      <span className="hd-meter__fill" style={{ width: `${fill * 100}%` }} />
    </div>
  );
}

/** A record's name as a link to its page, back to the Insurance page. */
export function RecordLink({ label, onNavigate }: { label: RecordLabel; onNavigate?: () => void }) {
  const { open } = useNavigation();
  return (
    <button
      type="button"
      className="hd-link"
      onClick={() => {
        onNavigate?.();
        open({ page: label.record.kind, id: label.record.id, from: "insurance" });
      }}
    >
      <RecordName label={label} />
    </button>
  );
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

function ScheduledTable({
  records,
  amounts,
  expired,
}: {
  records: InsuranceRecord[];
  amounts: Map<string, { scheduledAmount: number; estimatedValue: number; underInsured: boolean }>;
  expired: boolean;
}) {
  return (
    // The roles are spelled out: on a narrow card the rows are laid out as a
    // grid (033 FR-008), and a table laid out otherwise can lose them.
    <table className="hd-mini-table hd-mini-table--scheduled" role="table">
      <thead role="rowgroup">
        <tr role="row">
          <th scope="col" role="columnheader">
            {kindHeading(countKinds(records.map((record) => record.label.record)))}
          </th>
          <th scope="col" role="columnheader" className="hd-table__num">
            Value
          </th>
          <th scope="col" role="columnheader" className="hd-table__num">
            Scheduled
          </th>
          <th scope="col" role="columnheader">
            <span className="hd-sr-only">Status</span>
          </th>
        </tr>
      </thead>
      <tbody role="rowgroup">
        {records.map((record) => {
          const key = refKey(record.label.record);
          const entry = amounts.get(key);
          const shortfall = entry ? entry.estimatedValue - entry.scheduledAmount : 0;
          return (
            <tr key={key} role="row">
              <td role="cell">
                <RecordLink label={record.label} />
                {record.label.serialNumber && (
                  <span className="hd-serial hd-mini-table__serial">
                    {record.label.serialNumber}
                  </span>
                )}
              </td>
              <td role="cell" className="hd-table__num hd-num">
                {formatDollars(record.estimatedValue)}
              </td>
              <td role="cell" className="hd-table__num hd-num">
                {formatDollars(entry?.scheduledAmount ?? null)}
              </td>
              <td role="cell" className="hd-mini-table__status">
                {!record.estimatedValue ? (
                  <span className="hd-muted">
                    {record.estimatedValue === 0 ? "Valued at $0" : "No value set"}
                  </span>
                ) : expired ? (
                  <InsuranceWarningBadge kind="uninsured" />
                ) : record.insuranceWarning === "under_insured" ? (
                  <InsuranceWarningBadge
                    kind="under_insured"
                    label={`${formatDollars(shortfall)} short`}
                  />
                ) : (
                  <Badge tone="ok">Covered</Badge>
                )}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

/** A list of records that link to their pages, with an optional title; the
 * Insurance page's "Uninsured" and "No estimated value" lists. */
export function RecordLinkList({
  records,
  title,
  note,
  showValue,
  inline,
  onNavigate,
}: {
  records: InsuranceRecord[];
  title?: string;
  note?: string;
  showValue?: boolean;
  inline?: boolean;
  onNavigate?: () => void;
}) {
  return (
    <div className={inline ? "hd-linklist hd-linklist--inline" : "hd-linklist"}>
      {title && (
        <h3 className="hd-linklist__title">
          {title} <span className="hd-muted hd-num">{records.length}</span>
        </h3>
      )}
      {note && <p className="hd-linklist__note">{note}</p>}
      <ul>
        {records.map((record) => (
          <li key={refKey(record.label.record)}>
            <RecordLink label={record.label} onNavigate={onNavigate} />
            {!inline && record.label.serialNumber && (
              <span className="hd-serial hd-linklist__serial">{record.label.serialNumber}</span>
            )}
            {showValue && (
              <span className="hd-linklist__value hd-num">
                {formatDollars(record.estimatedValue)}
              </span>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
