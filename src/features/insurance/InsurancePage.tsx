import "../../components/coverageBar.css";
import { useEffect, useRef, useState } from "react";
import { Button, Icon } from "../../components";
import { formatDollars } from "../../lib/money";
import { CommandFailure } from "../../services/tauriClient";
import { BackLink } from "../app/BackLink";
import { useCollection } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { PolicyFilterMenu, ResetAllButton } from "../browse/FilterMenu";
import { SearchBar } from "../browse/SearchBar";
import { SEARCH_DEBOUNCE_MS, useDebounced, useSearchShortcut } from "../browse/searchHooks";
import { blanketOf, coverageShortfall } from "./coverage";
import * as insuranceService from "./insuranceService";
import { PolicyCard, RecordLinkList } from "./PolicyCard";
import { usePolicyEditors } from "./PolicyEditors";
import { staleValuesText } from "../browse/reviewWords";
import type { DocumentFilter } from "../browse/types";
import { countKinds, describeCounts, type RecordCounts } from "../mounts/recordCounts";
import { useSessionScope } from "../session/sessionScope";
import { accessoryRecord, firearmRecord, type InsuranceRecord } from "./records";
import type { InsurancePolicy } from "./types";
import "../browse/collection.css";
import "./insurance.css";

const kinds = (records: InsuranceRecord[]) =>
  countKinds(records.map((record) => record.label.record));

/** Value and coverage across the collection (001 US3): the collection-wide
 * total with its firearms and accessories subtotals (006 FR-008), every
 * policy with its blanket usage and the firearms and accessories scheduled
 * on it (001 FR-015, FR-017, 006 FR-009), expiry warnings (001 FR-028), and whatever
 * isn't covered. Policies can be added, edited, and deleted here (001 FR-027),
 * and searched, which filters only the policy cards (024 FR-006), as does
 * the documents filter (034 FR-014 to FR-017). */
export function InsurancePage({
  search,
  onSearchChange,
  documents,
  onDocumentsChange,
}: {
  /** What is typed in the search box, held by the app shell so it lasts while
   * the database is open (024 FR-009). */
  search: string;
  onSearchChange: (search: string) => void;
  /** The documents filter, held there too (034 FR-011). */
  documents: DocumentFilter;
  onDocumentsChange: (documents: DocumentFilter) => void;
}) {
  const { firearms, accessories, summary, policies, revision, reviewPeriods } = useCollection();
  const { back, open } = useNavigation();

  const activeFirearms = firearms.filter((f) => f.status === "active");
  const activeAccessories = accessories.filter((a) => a.status === "active");
  // Firearms and accessories are covered and warned about alike (006 FR-009).
  const active: InsuranceRecord[] = [
    ...activeFirearms.map(firearmRecord),
    ...activeAccessories.map(accessoryRecord),
  ];
  const valued = active.filter((r) => (r.estimatedValue ?? 0) > 0);
  const sum = (list: InsuranceRecord[]) => list.reduce((n, r) => n + (r.estimatedValue ?? 0), 0);
  const covered = valued.filter((r) => r.insuranceWarning === "none");
  const under = valued.filter((r) => r.insuranceWarning === "under_insured");
  const uninsured = valued.filter((r) => r.insuranceWarning === "uninsured");
  // 026 FR-018, 029 FR-014: never counted as covered.
  const unrecorded = valued.filter((r) => r.insuranceWarning === "limit_not_recorded");
  const placeless = valued.filter((r) => r.insuranceWarning === "locations_not_recorded");
  // 026 FR-006: the unattached accessories the coverage in force leaves out
  // are the only unscheduled records uninsured while it is in force.
  // The policies that leave unattached accessories out (029 FR-010).
  const excluders = (summary?.unscheduled ?? []).filter((b) => !b.coversUnattachedAccessories);
  const excludes = excluders.length > 0 && (summary?.uninsured.length ?? 0) > 0;
  // 020 FR-001: only an unset value is missing; $0 is a value.
  const unvalued = active.filter((r) => r.estimatedValue == null);
  // 023 FR-017: values older than the database's period, or with no date.
  const stale: RecordCounts = {
    firearms: activeFirearms.filter((f) => f.valueOverdue).length,
    accessories: activeAccessories.filter((a) => a.valueOverdue).length,
  };

  const { add, edit, remove, dialogs } = usePolicyEditors();
  const searchRef = useRef<HTMLInputElement>(null);
  useSearchShortcut(searchRef);
  const { query, match, fetching, error, pending } = usePolicySearch(search, documents, revision);
  // The cards stay the store's, so an edit or a delete shows at once.
  const shown = match ? policies.filter((p) => match.ids.has(p.id)) : pending ? [] : policies;
  const firearmsOn = (policy: InsurancePolicy) =>
    activeFirearms.filter((f) => f.insurancePolicyId === policy.id);
  const accessoriesOn = (policy: InsurancePolicy) =>
    activeAccessories.filter((a) => a.insurancePolicyId === policy.id);

  return (
    <>
      {back && (
        <div className="hd-page-back">
          <BackLink target={back} />
        </div>
      )}
      <header className="hd-page-head">
        <div>
          <h1 className="hd-page-title">Insurance</h1>
          <p className="hd-page-sub">
            <strong className="hd-num">{formatDollars(summary?.collectionTotal ?? 0)}</strong>{" "}
            estimated replacement value across{" "}
            <span className="hd-num">{activeFirearms.length}</span> active{" "}
            {activeFirearms.length === 1 ? "firearm" : "firearms"} and{" "}
            <span className="hd-num">{activeAccessories.length}</span>{" "}
            {activeAccessories.length === 1 ? "accessory" : "accessories"}
          </p>
          <p className="hd-page-sub hd-value-split">
            <span>
              Firearms{" "}
              <strong className="hd-num">{formatDollars(summary?.firearmsTotal ?? 0)}</strong>
            </span>
            <span>
              Accessories{" "}
              <strong className="hd-num">{formatDollars(summary?.accessoriesTotal ?? 0)}</strong>
            </span>
          </p>
        </div>
        <Button variant="primary" icon="plus" onClick={() => add()}>
          Add policy
        </Button>
      </header>

      <CoverageOverview
        covered={sum(covered)}
        under={sum(under)}
        underMissing={coverageShortfall(summary)}
        uninsured={sum(uninsured)}
        unrecorded={sum(unrecorded)}
        placeless={sum(placeless)}
        counts={{
          covered: kinds(covered),
          under: kinds(under),
          uninsured: kinds(uninsured),
          unrecorded: kinds(unrecorded),
          placeless: kinds(placeless),
        }}
        unvalued={kinds(unvalued)}
        stale={stale}
        valueMonths={reviewPeriods?.valueMonths ?? 12}
      />

      <section className="hd-insurance-section" aria-labelledby="policies-title">
        <h2 className="hd-section-title" id="policies-title">
          Policies
          <span className="hd-section-title__count hd-num">
            {match ? `${shown.length} of ${policies.length}` : policies.length}
          </span>
        </h2>
        {policies.length > 0 && (
          <div className="hd-toolbar" role="search">
            <SearchBar
              ref={searchRef}
              value={search}
              onChange={onSearchChange}
              busy={fetching}
              label="Search policies"
              placeholder="Search policies…"
            />
            <PolicyFilterMenu documents={documents} onChange={onDocumentsChange} />
            <ResetAllButton
              visible={search.trim() !== "" || documents !== "any"}
              onReset={() => {
                onSearchChange("");
                onDocumentsChange("any");
              }}
            />
          </div>
        )}
        {error && (query || documents !== "any") && (
          <p className="hd-banner hd-banner--error" role="alert">
            <Icon name="alert" />
            <span className="hd-banner__text">{error}</span>
          </p>
        )}
        {match?.query && policies.length > 0 && (
          <p className="hd-results-note" aria-live="polite">
            {shown.length === 0
              ? "No policies match"
              : `${shown.length} ${shown.length === 1 ? "policy matches" : "policies match"}`}{" "}
            “{match.query}”.{" "}
            <button type="button" className="hd-link" onClick={() => onSearchChange("")}>
              Clear search
            </button>
          </p>
        )}
        {match && policies.length > 0 && shown.length === 0 && (
          <div className="hd-empty hd-empty--compact">
            <p className="hd-empty__text">
              {match.query
                ? "Search looks through every policy detail and the names of its documents. Try a shorter or different term."
                : "No policies match the filter."}
            </p>
            {documents !== "any" && (
              <button type="button" className="hd-link" onClick={() => onDocumentsChange("any")}>
                Reset filters
              </button>
            )}
          </div>
        )}
        {policies.length === 0 ? (
          <div className="hd-empty hd-empty--compact">
            <Icon name="shield" size={28} />
            <p className="hd-empty__text">
              Add each policy that covers your firearms and accessories. A policy with unscheduled
              coverage takes in every firearm and accessory you haven't scheduled, up to its limits,
              with nothing to assign. A policy without it covers only the firearms and accessories
              you schedule on it from their records.
            </p>
            <Button variant="primary" icon="plus" onClick={() => add()}>
              Add policy
            </Button>
          </div>
        ) : (
          <div className="hd-policies">
            {shown.map((policy) => (
              <PolicyCard
                key={policy.id}
                policy={policy}
                blanket={blanketOf(summary, policy.id)}
                summary={summary?.byPolicy.find((p) => p.policyId === policy.id)}
                firearms={firearmsOn(policy)}
                accessories={accessoriesOn(policy)}
                activeRecords={active}
                onOpen={() => open({ page: "policy", id: policy.id })}
                onEdit={() => edit(policy)}
                onDelete={() => remove(policy)}
              />
            ))}
          </div>
        )}
      </section>

      {uninsured.length > 0 && (
        <section className="hd-insurance-section" aria-labelledby="gaps-title">
          <h2 className="hd-section-title" id="gaps-title">
            Not covered
          </h2>
          <div className="hd-gaps">
            <RecordLinkList
              title="Uninsured"
              note={
                excludes
                  ? `No unscheduled coverage takes them in, or the policy they're scheduled on has expired. ${excluders.map((b) => b.policyName).join(" and ")} ${excluders.length === 1 ? "doesn't" : "don't"} cover accessories that aren't mounted on a firearm.`
                  : "No unscheduled coverage is in force for them, or the policy they're scheduled on has expired."
              }
              records={uninsured}
              showValue
            />
          </div>
        </section>
      )}

      {/* 020 FR-003: its own section, since some are on a policy or unscheduled. */}
      {unvalued.length > 0 && (
        <section className="hd-insurance-section" aria-labelledby="unvalued-title">
          <h2 className="hd-section-title" id="unvalued-title">
            No estimated value
            <span className="hd-section-title__count hd-num">{unvalued.length}</span>
          </h2>
          <RecordLinkList
            note="Coverage can't be checked until a value is set."
            records={unvalued}
          />
        </section>
      )}

      {dialogs}
    </>
  );
}

/** The policies matching what is typed (024 FR-003, FR-005, FR-008) and the
 * documents choice (034 FR-014), asked again whenever the collection changes.
 * `match` carries the search it answers, so the count and the results line
 * describe the cards shown (024 FR-006). */
function usePolicySearch(search: string, documents: DocumentFilter, revision: number) {
  const scope = useSessionScope();
  const query = useDebounced(search.trim(), SEARCH_DEBOUNCE_MS);
  const narrowed = query !== "" || documents !== "any";
  // What the page was opened with: until its matches arrive, no card is
  // listed, so the whole list doesn't flash (024 research.md §5).
  const [openedWith] = useState(`${query}\n${documents}`);
  const [answer, setAnswer] = useState<{ query: string; ids: Set<number> } | null>(null);
  const [fetching, setFetching] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!narrowed) {
      setAnswer(null);
      setFetching(false);
      return;
    }
    let canceled = false;
    setFetching(true);
    insuranceService
      .listInsurancePolicies(scope, query || undefined, documents)
      .then((found) => {
        if (canceled) return;
        setAnswer({ query, ids: new Set(found.map((policy) => policy.id)) });
        setError(null);
      })
      .catch((e) => {
        if (!canceled) {
          setError(e instanceof CommandFailure ? e.message : "The policies couldn't be searched.");
        }
      })
      .finally(() => {
        if (!canceled) setFetching(false);
      });
    return () => {
      canceled = true;
    };
  }, [scope, query, narrowed, documents, revision]);

  const match = narrowed ? answer : null;
  const pending = !match && narrowed && `${query}\n${documents}` === openedWith;
  return { query, match, fetching, error, pending };
}

function CoverageOverview({
  covered,
  under,
  underMissing,
  uninsured,
  unrecorded,
  placeless,
  counts,
  unvalued,
  stale,
  valueMonths,
}: {
  covered: number;
  /** Combined value of the under-insured records — sizes the bar. */
  under: number;
  /** How much coverage those records are short by — what the legend shows. */
  underMissing: number;
  uninsured: number;
  /** Value whose coverage can't be confirmed (026 FR-018). */
  unrecorded: number;
  /** Value whose coverage can't be confirmed since the policy doesn't say where
   * it applies (029 FR-014). */
  placeless: number;
  counts: {
    covered: RecordCounts;
    under: RecordCounts;
    uninsured: RecordCounts;
    unrecorded: RecordCounts;
    placeless: RecordCounts;
  };
  /** Current records with no estimated value, which the totals leave out (020 FR-002). */
  unvalued: RecordCounts;
  /** 023 FR-017: current records whose value is older than the value period. */
  stale: RecordCounts;
  valueMonths: number;
}) {
  const unvaluedCount = unvalued.firearms + unvalued.accessories;
  const total = covered + under + uninsured + unrecorded + placeless;
  if (total === 0) {
    return (
      <p className="hd-overview-note">
        {unvaluedCount > 0
          ? "Set estimated replacement values on your firearms and accessories to see how much of the collection is covered."
          : "Add firearms or accessories with estimated values to see how much of the collection is covered."}
      </p>
    );
  }
  const pct = (n: number) => `${(n / total) * 100}%`;
  // The bar shows where the collection's value sits; the legend shows the
  // gap for under-insured firearms (the part of their value that isn't
  // covered) and the whole value for uninsured ones.
  const segments = [
    { key: "covered", label: "Covered", value: covered, shown: covered, count: counts.covered },
    {
      key: "under",
      label: "Under-insured",
      value: under,
      shown: underMissing,
      suffix: "short",
      count: counts.under,
    },
    {
      key: "uninsured",
      label: "Uninsured",
      value: uninsured,
      shown: uninsured,
      count: counts.uninsured,
    },
    {
      key: "unrecorded",
      label: "Limit not recorded",
      value: unrecorded,
      shown: unrecorded,
      count: counts.unrecorded,
    },
    {
      key: "placeless",
      label: "Locations not recorded",
      value: placeless,
      shown: placeless,
      count: counts.placeless,
    },
  ].filter((s) => s.value > 0);

  return (
    <section className="hd-overview" aria-label="Coverage of the collection's value">
      <div className="hd-coverbar" aria-hidden>
        {segments.map((s) => (
          <span
            key={s.key}
            className={`hd-overview__seg hd-coverbar__seg hd-coverbar__seg--${s.key}`}
            style={{ width: pct(s.value) }}
          />
        ))}
      </div>
      <ul className="hd-overview__legend">
        {segments.map((s) => (
          <li key={s.key}>
            <span className={`hd-coverbar__swatch hd-coverbar__seg--${s.key}`} aria-hidden />
            <span className="hd-overview__label">{s.label}</span>
            <strong className="hd-num">{formatDollars(s.shown)}</strong>
            {s.suffix && <span className="hd-muted">{s.suffix}</span>}
            <span className="hd-muted hd-num">{describeCounts(s.count)}</span>
          </li>
        ))}
      </ul>
      {unvaluedCount > 0 && (
        <p className="hd-overview__unvalued">
          {describeCounts(unvalued)} {unvaluedCount === 1 ? "has" : "have"} no estimated value, so
          these totals leave {unvaluedCount === 1 ? "it" : "them"} out.
        </p>
      )}
      {stale.firearms + stale.accessories > 0 && (
        <p className="hd-overview__stale">{staleValuesText(stale, valueMonths)}</p>
      )}
    </section>
  );
}
