import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AuditButton } from "./AuditButton";
import { useAudit } from "./auditContext";
import {
  candidatesOf,
  collectionOf,
  firearmSummary,
  navigationFor,
  renderInAudit,
} from "./auditTestSupport";
import type { AuditCandidate } from "./auditRun";
import { usePendingAuditStart } from "./usePendingAuditStart";

// 036 US1-1, US1-4, FR-001 to FR-004, FR-005: the toolbar's Audit button.
const F1 = firearmSummary(1);
const F2 = firearmSummary(2);

function Pending({ candidates }: { candidates: AuditCandidate[] }) {
  usePendingAuditStart("firearm", candidates);
  const audit = useAudit();
  return <button onClick={() => audit.requestStart("firearm")}>ask</button>;
}

describe("the Audit button", () => {
  it("starts a run over the list and opens it", async () => {
    const navigation = navigationFor({ page: "collection" });
    const user = userEvent.setup();
    renderInAudit(<AuditButton kind="firearm" candidates={candidatesOf(F1, F2)} />, {
      candidates: null,
      collection: collectionOf([F1, F2]),
      navigation,
    });
    await user.click(screen.getByRole("button", { name: "Audit" }));
    expect(navigation.open).toHaveBeenCalledWith({ page: "audit", kind: "firearm" });
  });

  it("is unavailable, saying why, when the list has no active record", () => {
    const disposed = firearmSummary(3, { status: "disposed" });
    renderInAudit(<AuditButton kind="firearm" candidates={candidatesOf(disposed)} />, {
      candidates: null,
      collection: collectionOf([disposed]),
    });
    const button = screen.getByRole("button", { name: /Audit/ });
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveAccessibleDescription("No active records to audit");
  });

  it("reads Resume audit with Start over while a run is held", async () => {
    const navigation = navigationFor({ page: "collection" });
    const user = userEvent.setup();
    renderInAudit(<AuditButton kind="firearm" candidates={candidatesOf(F1, F2)} />, {
      candidates: candidatesOf(F1, F2),
      collection: collectionOf([F1, F2]),
      navigation,
    });
    expect(await screen.findByRole("button", { name: "Resume audit" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Start over" }));
    expect(navigation.open).toHaveBeenCalledWith({ page: "audit", kind: "firearm" });
  });

  // 036 FR-004: Start over with nothing to start from lets nothing go.
  it("keeps the held run when the list has nothing to start over from", async () => {
    const navigation = navigationFor({ page: "collection" });
    const user = userEvent.setup();
    renderInAudit(<AuditButton kind="firearm" candidates={[]} />, {
      candidates: candidatesOf(F1),
      collection: collectionOf([F1]),
      navigation,
    });
    await user.click(await screen.findByRole("button", { name: "Start over" }));
    expect(screen.getByRole("button", { name: "Resume audit" })).toBeInTheDocument();
    expect(navigation.open).not.toHaveBeenCalled();
  });

  it("starts the run another page asked for once it has its list", async () => {
    const navigation = navigationFor({ page: "collection" });
    const user = userEvent.setup();
    renderInAudit(
      <>
        <Pending candidates={candidatesOf(F1)} />
        <AuditButton kind="firearm" candidates={candidatesOf(F1)} />
      </>,
      { candidates: null, collection: collectionOf([F1]), navigation },
    );
    await user.click(screen.getByRole("button", { name: "ask" }));
    expect(navigation.open).toHaveBeenCalledWith({ page: "audit", kind: "firearm" });
  });
});
