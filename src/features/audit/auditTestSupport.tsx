// What the audit's component tests share: a collection of a few firearms and an
// accessory, a navigation that records where it was asked to go, and a starter
// for a run (036 US1 to US5).

import { useMemo, type ReactNode } from "react";
import { vi } from "vitest";
import { ToastProvider } from "../../components";
import type { AccessorySummary } from "../accessories/types";
import { CollectionContext, type CollectionState } from "../app/collectionStore";
import { NavigationContext, type Navigation, type Route } from "../app/navigation";
import type { FirearmSummary } from "../browse/types";
import { render } from "../../test/sessionScope";
import { AuditStarter } from "./AuditStarter";
import { AuditProvider } from "./AuditProvider";
import type { AuditCandidate } from "./auditRun";

export function firearmSummary(id: number, over: Partial<FirearmSummary> = {}): FirearmSummary {
  return {
    id,
    make: "Colt",
    model: `Model ${id}`,
    nickname: null,
    status: "active",
    verifiedOn: null,
    mountedCounts: { firearms: 0, accessories: 0 },
    ...over,
  } as FirearmSummary;
}

export function accessorySummary(
  id: number,
  over: Partial<AccessorySummary> = {},
): AccessorySummary {
  return {
    id,
    make: "Leupold",
    model: `Scope ${id}`,
    kindName: "Optic",
    status: "active",
    verifiedOn: null,
    mountedCounts: { firearms: 0, accessories: 0 },
    ...over,
  } as AccessorySummary;
}

export function collectionOf(
  firearms: FirearmSummary[],
  accessories: AccessorySummary[] = [],
  refresh: () => Promise<void> = async () => {},
): CollectionState {
  return {
    firearms,
    firearmsById: new Map(firearms.map((f) => [f.id, f])),
    accessories,
    accessoriesById: new Map(accessories.map((a) => [a.id, a])),
    revision: 1,
    refresh,
    loaded: true,
    error: null,
  } as unknown as CollectionState;
}

export function candidatesOf(
  ...summaries: (FirearmSummary | AccessorySummary)[]
): AuditCandidate[] {
  return summaries.map((s) => ({
    record: { kind: "kindName" in s ? "accessory" : "firearm", id: s.id },
    active: s.status === "active",
    verifiedOn: s.verifiedOn,
  }));
}

export interface TestNavigation extends Navigation {
  goBack: ReturnType<typeof vi.fn>;
}

export function navigationFor(route: Route): TestNavigation {
  const goBack = vi.fn();
  return {
    route,
    navigate: vi.fn(),
    open: vi.fn(),
    back: { label: "Collection", go: goBack },
    openDialog: vi.fn(),
    goBack,
  };
}

/** Renders `children` inside the shell's providers with a run already started
 * over `candidates` (none started when `candidates` is null). */
export function renderInAudit(
  children: ReactNode,
  {
    kind = "firearm",
    candidates,
    collection,
    navigation = navigationFor({ page: "audit", kind }),
  }: {
    kind?: "firearm" | "accessory";
    candidates: AuditCandidate[] | null;
    collection: CollectionState;
    navigation?: Navigation;
  },
) {
  function Wrapper({ children: inner }: { children?: ReactNode }) {
    const value = useMemo(() => navigation, []);
    return (
      <ToastProvider>
        <CollectionContext.Provider value={collection}>
          <NavigationContext.Provider value={value}>
            <AuditProvider>{inner}</AuditProvider>
          </NavigationContext.Provider>
        </CollectionContext.Provider>
      </ToastProvider>
    );
  }
  return render(
    candidates ? (
      <AuditStarter kind={kind} candidates={candidates}>
        {children}
      </AuditStarter>
    ) : (
      <>{children}</>
    ),
    { wrapper: Wrapper },
  );
}
