import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { says } from "./says";
import { linkState } from "./testData";
import type { LinkCopy, LinkState } from "./types";

// 042 FR-001: the list of copies and the words of the dialog (issues #450,
// #454).

function renderDialog(state: LinkState) {
  render(
    <LinkedCopiesDialog
      open
      state={state}
      onOpenChange={vi.fn()}
      onExchangeNow={vi.fn()}
      onChangeFolder={vi.fn()}
      onMakeCopy={vi.fn()}
      onRemove={vi.fn()}
      onGiveUp={vi.fn()}
      onUnlink={vi.fn()}
      onCompare={vi.fn()}
    />,
  );
  return screen.getByRole("dialog");
}

const copy = (over: Partial<LinkCopy>): LinkCopy => ({
  id: "x",
  name: "Spare",
  madeAt: "2026-12-12T12:00:00Z",
  state: "linked",
  isThisCopy: false,
  ...over,
});

const COPIES = [
  copy({
    id: "c1",
    name: "Home desktop",
    firstOpenedAt: "2026-12-12T12:00:00Z",
    isThisCopy: true,
  }),
  copy({
    id: "c2",
    name: "Study laptop",
    madeBy: "Home desktop",
    firstOpenedAt: "2026-12-13T12:00:00Z",
    movedAt: "2026-12-15T12:00:00Z",
    heardAt: "2026-12-17T12:00:00Z",
  }),
  copy({ id: "c3", name: "Old netbook", madeBy: "Home desktop", state: "left" }),
  copy({ id: "c4", name: "Garage laptop", madeBy: "Home desktop", state: "removed" }),
];

/** The day in December 2026, however the locale orders it. */
const day = (n: number) => new RegExp(`${n} Dec(ember)?,? 2026|Dec(ember)? ${n}, 2026`);

const rowOf = (name: string) =>
  screen.getByRole("rowheader", { name: new RegExp(`^${name}`) }).closest("tr")!;

/** What a copy's row shows under a column. */
function under(name: string, column: string) {
  const headings = screen.getAllByRole("columnheader").map((h) => h.textContent);
  expect(headings).toContain(column);
  return rowOf(name).children[headings.indexOf(column)].textContent;
}

describe("042 US1 - LinkedCopiesDialog list of copies", () => {
  it("shows who made each copy and when, first opened, last moved and last heard from", () => {
    renderDialog(linkState({ copies: COPIES }));
    expect(under("Study laptop", "Made")).toMatch(/by Home desktop, /);
    expect(under("Study laptop", "Made")).toMatch(day(12));
    expect(under("Study laptop", "First opened")).toMatch(day(13));
    expect(under("Study laptop", "Last moved")).toMatch(day(15));
    expect(under("Study laptop", "Last heard from")).toMatch(day(17));
    // The copy linking started on has that date as its first opening.
    expect(under("Home desktop", "First opened")).toMatch(day(12));
    expect(under("Home desktop", "Made")).toContain("—");
    expect(under("Home desktop", "Last moved")).toContain("—");
    expect(under("Old netbook", "First opened")).toContain("—");
  });

  it("badges a left or removed copy, which has no Remove…", () => {
    renderDialog(linkState({ copies: COPIES }));
    for (const [name, badge] of [
      ["Old netbook", "Left"],
      ["Garage laptop", "Removed"],
    ]) {
      expect(within(rowOf(name)).getByText(badge)).toBeInTheDocument();
      expect(within(rowOf(name)).queryByRole("button", { name: "Remove…" })).toBeNull();
    }
    expect(within(rowOf("Study laptop")).queryByText(/^(Left|Removed)$/)).toBeNull();
    expect(within(rowOf("Home desktop")).getByText("This copy")).toBeInTheDocument();
  });
});

describe("042 US1 - LinkedCopiesDialog words", () => {
  it("says what linking is, and what it isn't, for an unlinked collection", () => {
    const dialog = renderDialog(linkState({ linked: false, copies: [] }));
    says(
      dialog,
      "This collection is not linked. Link it to work on a copy on another computer: each computer keeps its own copy, and they pass their changes to each other through a folder both can reach. Nobody opens the database over a network or a slow connection.",
    );
    says(
      dialog,
      "If you only share one file between computers, nothing here changes: it still opens on one computer at a time.",
    );
    expect(screen.getByRole("button", { name: "Make a linked copy…" })).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Close" }).map((b) => b.textContent)).toContain(
      "Close",
    );
  });

  it("says what a copy that stays away keeps, that nothing is missing, and closes", () => {
    const dialog = renderDialog(linkState());
    says(
      dialog,
      "A copy that stays away keeps its waiting files in the folder until it returns or you remove it.",
    );
    says(dialog, "Files that haven't arrived — None.");
    for (const words of ["This copy", "Exchange folder", "Last exchange", "Copies"])
      says(dialog, words);
    expect(screen.getAllByRole("button", { name: "Close" }).map((b) => b.textContent)).toContain(
      "Close",
    );
  });
});
