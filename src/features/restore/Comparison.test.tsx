import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { DEFAULT_SCOPE, SessionScopeWrapper } from "../../test/sessionScope";
import { canRestore } from "./canRestore";
import { Comparison } from "./Comparison";
import * as restoreService from "./restoreService";
import type { Difference, RestoreAnswers, RestoreComparison } from "./types";

vi.mock("./restoreService");

beforeEach(() => {
  vi.mocked(restoreService.getRestoreThumbnail).mockResolvedValue(new ArrayBuffer(4));
});

function difference(over: Partial<Difference>): Difference {
  return {
    key: "field:notes",
    section: "field",
    label: "Notes",
    now: "overwritten",
    backup: "original",
    chosenAtFirst: false,
    backupId: null,
    sizeBytes: null,
    ...over,
  };
}

function comparison(over: Partial<RestoreComparison> = {}): RestoreComparison {
  return {
    kind: "firearm",
    mode: "changed",
    heldInBackup: true,
    label: "Colt Python",
    differences: [
      difference({}),
      difference({ key: "field:nickname", label: "Nickname", now: "Snake", backup: "None" }),
    ],
    staying: [],
    insuranceQuestion: null,
    notes: [],
    fields: [],
    nicknameTaken: false,
    refusal: null,
    ...over,
  };
}

function Harness({ value, initial }: { value: RestoreComparison; initial?: string[] }) {
  const [chosen, setChosen] = useState(new Set(initial ?? []));
  const [answers, setAnswers] = useState<RestoreAnswers>({});
  return (
    <SessionScopeWrapper>
      <Comparison
        scope={DEFAULT_SCOPE}
        sourceId={1}
        comparison={value}
        chosen={chosen}
        onChosenChange={setChosen}
        answers={answers}
        onAnswersChange={setAnswers}
      />
      <output aria-label="chosen">{[...chosen].sort().join(",")}</output>
      <output aria-label="can">{String(canRestore(value, chosen, answers))}</output>
    </SessionScopeWrapper>
  );
}

describe("Comparison (031 US1-1, FR-010, FR-011)", () => {
  it("lists only what differs as Field, Now, In the backup, with nothing chosen", () => {
    render(<Harness value={comparison()} />);

    const table = screen.getByRole("table");
    expect(table).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "Field" })).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "Now" })).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "In the backup" })).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Restore Notes" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Restore Nickname" })).not.toBeChecked();
    expect(screen.getByLabelText("can")).toHaveTextContent("false");
  });

  it("chooses one row, or every difference with Choose all", async () => {
    const user = userEvent.setup();
    render(<Harness value={comparison()} />);

    await user.click(screen.getByRole("checkbox", { name: "Restore Notes" }));
    expect(screen.getByLabelText("chosen")).toHaveTextContent("field:notes");
    expect(screen.getByLabelText("can")).toHaveTextContent("true");
    await user.click(screen.getByRole("button", { name: "Choose all" }));
    expect(screen.getByLabelText("chosen")).toHaveTextContent("field:nickname,field:notes");
    expect(screen.getByRole("button", { name: "Choose all" })).toBeDisabled();
  });

  it("says when the backup doesn't hold the record or nothing differs", () => {
    const { rerender } = render(<Harness value={comparison({ heldInBackup: false })} />);
    expect(screen.getByText(/The backup doesn’t hold Colt Python/)).toBeInTheDocument();
    rerender(<Harness value={comparison({ differences: [] })} />);
    expect(screen.getByText(/Nothing differs/)).toBeInTheDocument();
  });
});

describe("Comparison, the insurance question (031 US4-1, US4-5, FR-021, FR-023)", () => {
  const asking = comparison({
    differences: [
      difference({
        key: "coverage",
        section: "coverage",
        label: "Coverage",
        now: "Not scheduled",
        backup: "Home, $750",
      }),
    ],
    insuranceQuestion: { policyName: "Home", canRestorePolicy: true, reason: null },
  });

  it("asks in the comparison, with neither answer chosen, and holds Restore back until answered", async () => {
    const user = userEvent.setup();
    render(<Harness value={asking} initial={["coverage"]} />);

    const without = screen.getByRole("radio", { name: /Restore it and ignore the policy/ });
    const also = screen.getByRole("radio", { name: /Also restore the policy/ });
    expect(without).not.toBeChecked();
    expect(also).not.toBeChecked();
    expect(screen.getByLabelText("can")).toHaveTextContent("false");
    await user.click(also);
    expect(screen.getByLabelText("can")).toHaveTextContent("true");
  });

  it("doesn't ask while the coverage isn't chosen", () => {
    render(<Harness value={asking} />);
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  });

  it("makes the second answer unavailable, with the reason", () => {
    const blocked = {
      ...asking,
      insuranceQuestion: {
        policyName: "Home",
        canRestorePolicy: false,
        reason: "That name is in use.",
      },
    };
    render(<Harness value={blocked} initial={["coverage"]} />);

    expect(screen.getByRole("radio", { name: /Also restore the policy/ })).toBeDisabled();
    expect(screen.getByText(/That name is in use\./)).toBeInTheDocument();
  });
});

describe("Comparison, a deleted record (031 US2, FR-016, FR-017)", () => {
  it("shows the record as it comes back and asks for another nickname when it is taken", () => {
    render(
      <Harness
        value={comparison({
          mode: "deleted",
          differences: [
            difference({
              key: "photo:3",
              section: "photo",
              label: "Photo",
              backup: "a.png, 1 KB",
              chosenAtFirst: true,
              backupId: 3,
            }),
          ],
          fields: [{ label: "Notes", value: "kept notes" }],
          nicknameTaken: true,
        })}
        initial={["photo:3"]}
      />,
    );

    expect(screen.getByText("kept notes")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nickname" })).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /Restore a\.png/ })).toBeChecked();
    expect(screen.getByLabelText("can")).toHaveTextContent("true");
  });

  it("is refused, naming the record in the way", () => {
    render(
      <Harness
        value={comparison({
          mode: "deleted",
          differences: [],
          refusal: "Colt Python is in the collection.",
        })}
      />,
    );

    expect(screen.getByRole("alert")).toHaveTextContent("Colt Python is in the collection.");
    expect(screen.getByLabelText("can")).toHaveTextContent("false");
  });
});
