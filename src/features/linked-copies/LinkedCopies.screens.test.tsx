import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { LinkedCopies } from "./LinkedCopies";
import * as service from "./linkedCopiesService";
import { says, doesNotSay } from "./says";
import { conflict, linkState } from "./testData";
import type { LinkState } from "./types";

vi.mock("./linkedCopiesService");

// 042 FR-005, FR-019, FR-022: what the screens do together (issues #452, #454).

const line = (label: string, groups: string[] = []) => ({ label, groups, from: "Study laptop" });

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(service.onLinkStatus).mockReturnValue(() => {});
  vi.mocked(service.onCollectionChanged).mockReturnValue(() => {});
  vi.mocked(service.onCompareEnded).mockReturnValue(() => {});
});

const stateIs = (over: Partial<LinkState>) =>
  vi.mocked(service.getLinkState).mockResolvedValue(linkState(over));

const page = (open = false) =>
  render(
    <>
      <LinkedCopies open={open} onOpenChange={vi.fn()} />
      <main tabIndex={-1} />
    </>,
  );

describe("042 US2 - the strip's actions", () => {
  it("leaves focus on the page's main area after × removes the strip", async () => {
    stateIs({
      status: "changed",
      hasSummary: true,
      applied: { from: "Study laptop", new: 1, changed: 0, deleted: 0 },
    });
    vi.mocked(service.dismissChangesSummary).mockImplementation(async () => {
      stateIs({ status: "none" });
    });
    page();
    await userEvent.click(await screen.findByRole("button", { name: "Dismiss" }));
    await vi.waitFor(() => expect(screen.getByRole("main")).toHaveFocus());
  });

  it("tries an unreachable folder again, and still offers Linked copies", async () => {
    stateIs({ status: "folderUnreachable" });
    page();
    await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
    expect(service.exchangeNow).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: "Linked copies…" })).toBeInTheDocument();
  });
});

async function settleWith(over: Partial<LinkState>) {
  stateIs({ status: "conflicts", conflictCount: 1, ...over });
  vi.mocked(service.listConflicts).mockResolvedValue([conflict()]);
  page();
  await userEvent.click(await screen.findByRole("button", { name: "Settle…" }));
  return await screen.findByRole("dialog");
}

describe("042 US3 - Settle conflicts: what applies along with them", () => {
  it("says how many, and shows them with their deletes", async () => {
    const dialog = await settleWith({
      otherChanges: {
        new: [line("Mossberg 500")],
        changed: ["A", "B", "C", "D", "E"].map((n) => line(`Ruger ${n}`, ["Notes"])),
        deleted: [line("Marlin 336")],
      },
    });
    says(dialog, "7 other changes from other copies apply with these.");
    const show = within(dialog).getByRole("button", { name: "Show them" });
    expect(show).toHaveAttribute("aria-expanded", "false");
    expect(within(dialog).queryByText("Marlin 336")).toBeNull();

    await userEvent.click(show);

    expect(within(dialog).getByRole("button", { name: "Hide them" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    for (const heading of [/^New/, /^Changed/, /^Deleted/])
      expect(within(dialog).getByRole("heading", { name: heading })).toBeInTheDocument();
    const changed = within(dialog).getByText("Ruger A").closest("li")!;
    says(changed, "Notes");
    says(changed, "Study laptop");
    expect(within(dialog).getByText("Marlin 336")).toBeInTheDocument();
  });

  it("says one in the singular", async () => {
    const dialog = await settleWith({
      otherChanges: { new: [line("Mossberg 500")], changed: [], deleted: [] },
    });
    says(dialog, "1 other change from other copies applies with these.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Show it" }));
    expect(within(dialog).getByRole("button", { name: "Hide it" })).toBeInTheDocument();
  });

  it("says nothing when there is none", async () => {
    const dialog = await settleWith({ otherChanges: { new: [], changed: [], deleted: [] } });
    doesNotSay(dialog, "other change");
    expect(within(dialog).queryByRole("button", { name: /^Show/ })).toBeNull();
  });

  it("keeps the choices on unchanged rows when more changes arrived", async () => {
    const same = conflict({ key: "k1", label: "Glock 19" });
    const before = conflict({ key: "k2", uid: "u2", label: "Colt", theirs: "First" });
    stateIs({ status: "conflicts", conflictCount: 2 });
    vi.mocked(service.listConflicts)
      .mockResolvedValueOnce([same, before])
      .mockResolvedValueOnce([same, { ...before, theirs: "Second" }]);
    vi.mocked(service.settleConflicts).mockResolvedValue({ result: "conflicts", written: 0 });
    page();
    await userEvent.click(await screen.findByRole("button", { name: "Settle…" }));
    for (const radio of await screen.findAllByRole("radio", { name: "Take theirs" }))
      await userEvent.click(radio);

    await userEvent.click(screen.getByRole("button", { name: "Apply choices" }));

    await screen.findByText("Second");
    says(
      screen.getByRole("dialog"),
      "More changes arrived, and nothing was applied. Check the list, then apply again.",
    );
    const [kept, changed] = screen.getAllByRole("radio", { name: "Take theirs" });
    expect(kept).toBeChecked();
    expect(changed).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Apply choices" })).toBeDisabled();
  });
});

describe("042 US7 - Compare: what happened", () => {
  const SECOND =
    "You can compare this collection with the other copy's file and choose what to keep from each. Nothing is deleted from this copy.";

  async function compareFrom(problems: LinkState["problems"]) {
    stateIs({ problems });
    page(true);
    await userEvent.click(
      await screen.findByRole("button", { name: "Compare with another copy…" }),
    );
    return await screen.findByRole("dialog", { name: "Compare with another copy" });
  }

  it.each([
    [
      "mismatch",
      "“Study laptop” and this copy no longer hold the same records. Sending changes can't fix that.",
    ],
    ["numbering", "“Study laptop” has files out of order."],
    ["tampering", "“Study laptop” sent changes that don't add up."],
  ] as const)("says it for %s", async (kind, first) => {
    const dialog = await compareFrom([{ kind, copy: "Study laptop", copyId: "c2" }]);
    says(dialog, first);
    says(dialog, SECOND);
  });

  it("says only what can be done when no copy is named", async () => {
    const dialog = await compareFrom([{ kind: "leftOut" }]);
    says(dialog, SECOND);
    doesNotSay(dialog, "no longer");
  });
});
