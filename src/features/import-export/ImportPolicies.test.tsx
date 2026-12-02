import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ImportPolicies } from "./ImportPolicies";
import type { ImportPolicyAnswer, ImportPolicyQuestion } from "./types";

const COPYABLE: ImportPolicyQuestion = {
  policyBackupId: 7,
  policyName: "Home cover",
  startDate: "2026-01-01",
  endDate: "2027-01-01",
  records: ["Colt Python", "Glock 19"],
  canCopyPolicy: true,
  reason: null,
};
const BLOCKED: ImportPolicyQuestion = {
  ...COPYABLE,
  policyBackupId: 8,
  policyName: "Safe cover",
  records: ["Ruger 10/22"],
  canCopyPolicy: false,
  reason: "a policy named Safe cover is already here",
};

function setup(
  questions: ImportPolicyQuestion[],
  answers: Record<number, ImportPolicyAnswer> = {},
  extra: { notes?: string[]; count?: number } = {},
) {
  const onAnswer = vi.fn();
  const onBack = vi.fn();
  const onImport = vi.fn();
  render(
    <ImportPolicies
      questions={questions}
      answers={answers}
      notes={extra.notes ?? []}
      count={extra.count ?? 3}
      busy={false}
      onAnswer={onAnswer}
      onBack={onBack}
      onImport={onImport}
    />,
  );
  return { onAnswer, onBack, onImport };
}

describe("ImportPolicies (032 FR-011)", () => {
  it("asks once per policy with two radios and neither chosen (Q5)", () => {
    setup([COPYABLE, BLOCKED]);

    const first = screen.getByRole("group", { name: /Home cover/ });
    expect(within(first).getByText(/Colt Python, Glock 19/)).toBeInTheDocument();
    const radios = within(first).getAllByRole("radio");
    expect(radios.map((radio) => (radio as HTMLInputElement).checked)).toEqual([false, false]);
    expect(
      within(first).getByRole("radio", { name: "Copy those records unscheduled" }),
    ).toBeEnabled();
    expect(
      within(first).getByRole("radio", {
        name: "Also copy the policy and its documents, and schedule them on it",
      }),
    ).toBeEnabled();
  });

  it("disables 'also copy' with the reason where the policy can't be copied (031 FR-023)", () => {
    setup([BLOCKED]);

    const group = screen.getByRole("group", { name: /Safe cover/ });
    expect(
      within(group).getByRole("radio", {
        name: "Also copy the policy and its documents, and schedule them on it",
      }),
    ).toBeDisabled();
    expect(within(group).getByText(/a policy named Safe cover is already here/)).toBeVisible();
  });

  it("holds Import back until every policy is answered, and reports an answer", async () => {
    const user = userEvent.setup();
    const { onAnswer, onImport } = setup([COPYABLE, BLOCKED], { 7: "withoutPolicy" });
    expect(screen.getByRole("button", { name: "Import 3 records" })).toBeDisabled();

    await user.click(
      within(screen.getByRole("group", { name: /Safe cover/ })).getByRole("radio", {
        name: "Copy those records unscheduled",
      }),
    );
    expect(onAnswer).toHaveBeenCalledWith(8, "withoutPolicy");
    expect(onImport).not.toHaveBeenCalled();
  });

  it("imports when every policy is answered, by the button and by Enter in the form", async () => {
    const user = userEvent.setup();
    const { onImport } = setup([COPYABLE], { 7: "alsoCopyPolicy" });
    const button = screen.getByRole("button", { name: "Import 3 records" });
    expect(button).toBeEnabled();

    await user.click(button);
    expect(onImport).toHaveBeenCalledTimes(1);

    // Enter on a radio only operates the radio (the One Enter rule, #44).
    const radio = screen.getByRole("radio", { name: "Copy those records unscheduled" });
    radio.focus();
    await user.keyboard("{Enter}");
    expect(onImport).toHaveBeenCalledTimes(1);
  });

  it("goes Back without answering", async () => {
    const user = userEvent.setup();
    const { onBack, onImport } = setup([COPYABLE]);

    await user.click(screen.getByRole("button", { name: "Back" }));

    expect(onBack).toHaveBeenCalled();
    expect(onImport).not.toHaveBeenCalled();
  });

  it("says in a line what arrives unscheduled or unmounted (an ended policy)", () => {
    setup([COPYABLE], {}, { notes: ["Old cover has ended, so Colt Python arrives unscheduled."] });

    expect(
      screen.getByText("Old cover has ended, so Colt Python arrives unscheduled."),
    ).toBeInTheDocument();
  });
});
