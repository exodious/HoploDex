import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { GroupedTable } from "./GroupedTable";
import type { TableColumn, TableGroup } from "./GroupedTable";

// Issue #109: only the rows near the viewport are drawn. jsdom has no layout, so
// these tests give the table one: every row is ROW px tall, a title TITLE, the
// heading HEAD, and the table's top is wherever the page is scrolled to.

const ROW = 64;
const TITLE = 56;
const HEAD = 40;
const VIEWPORT = 768; // jsdom's window.innerHeight

interface Item {
  id: number;
  name: string;
}

const items = (from: number, to: number): Item[] =>
  Array.from({ length: to - from }, (_, i) => ({ id: from + i, name: `Item ${from + i}` }));

const columns: TableColumn<Item>[] = [
  {
    id: "name",
    header: "Name",
    cell: (item) => (
      <button type="button" onClick={() => {}}>
        {item.name}
      </button>
    ),
  },
];

let scrolled = 0;

function layOut() {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const el = this as HTMLElement;
    let top = 0;
    let height = 0;
    if (el.tagName === "TABLE") top = -scrolled;
    else if (el.tagName === "TR" && el.dataset.slot !== undefined) height = ROW;
    else if (el.classList.contains("hd-group-row")) height = TITLE;
    else if (el.tagName === "TBODY") top = -scrolled + HEAD;
    return {
      top,
      height,
      bottom: top + height,
      left: 0,
      right: 0,
      width: 0,
      x: 0,
      y: top,
    } as DOMRect;
  });
}

async function scrollTo(y: number) {
  scrolled = y;
  await act(async () => {
    window.dispatchEvent(new Event("scroll"));
    await new Promise((resolve) => requestAnimationFrame(() => resolve(null)));
  });
}

const rowsDrawn = () => document.querySelectorAll("tr.hd-row").length;
const names = () => [...document.querySelectorAll("tr.hd-row")].map((r) => r.textContent);

function table(groups: TableGroup<Item>[], grouped = true) {
  return (
    <GroupedTable<Item>
      columns={columns}
      groups={groups}
      grouped={grouped}
      rowKey={(item) => item.id}
      onRowClick={() => {}}
    />
  );
}

beforeEach(() => {
  scrolled = 0;
  layOut();
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("GroupedTable windowing (issue #109)", () => {
  it("draws a few dozen of a thousand rows, and says how many there are", () => {
    const groups = [{ key: "All", title: "All", rows: items(0, 1000) }];
    render(table(groups));

    expect(rowsDrawn()).toBeGreaterThan(0);
    expect(rowsDrawn()).toBeLessThanOrEqual(90);
    expect(names()[0]).toBe("Item 0");
    expect(screen.queryByText("Item 999")).not.toBeInTheDocument();
    // The heading row, one title row and the rows.
    expect(screen.getByRole("table")).toHaveAttribute("aria-rowcount", "1002");
    expect(screen.getByText("1000")).toBeInTheDocument();
  });

  it("is as tall as the whole list: the spacers and the rows drawn add up", () => {
    const groups = [{ key: "All", title: "All", rows: items(0, 1000) }];
    render(table(groups));

    const spacers = [...document.querySelectorAll<HTMLElement>(".hd-spacer td")];
    const blank = spacers.reduce((sum, td) => sum + parseFloat(td.style.height), 0);
    expect(blank + rowsDrawn() * ROW).toBeCloseTo(1000 * ROW, 0);
    expect(document.querySelectorAll(".hd-spacer")).toHaveLength(1);
    for (const spacer of document.querySelectorAll(".hd-spacer")) {
      expect(spacer).toHaveAttribute("aria-hidden", "true");
    }
  });

  it("draws the end of the list when it is scrolled to, and leaves the start", async () => {
    const groups = [{ key: "All", title: "All", rows: items(0, 1000) }];
    render(table(groups));

    await scrollTo(HEAD + TITLE + 1000 * ROW - VIEWPORT);

    await waitFor(() => expect(screen.getByText("Item 999")).toBeInTheDocument());
    expect(screen.queryByText("Item 0")).not.toBeInTheDocument();
    expect(rowsDrawn()).toBeLessThanOrEqual(120);
    expect(screen.getByText("Item 999").closest("tr")).toHaveAttribute("aria-rowindex", "1002");
  });

  it("numbers rows across groups, the heading row and the titles counted", async () => {
    const groups = [
      { key: "a", title: "Alpha", rows: items(0, 3) },
      { key: "b", title: "Beta", rows: items(3, 5) },
    ];
    render(table(groups));

    expect(screen.getByRole("table")).toHaveAttribute("aria-rowcount", "8");
    const indexes = [...document.querySelectorAll("tr[aria-rowindex]")].map((r) => [
      r.textContent,
      r.getAttribute("aria-rowindex"),
    ]);
    expect(indexes).toEqual([
      ["Name", "1"],
      ["Alpha3", "2"],
      ["Item 0", "3"],
      ["Item 1", "4"],
      ["Item 2", "5"],
      ["Beta2", "6"],
      ["Item 3", "7"],
      ["Item 4", "8"],
    ]);
  });

  it("numbers rows without titles from the heading row", () => {
    render(table([{ key: "All", title: "All", rows: items(0, 2) }], false));

    expect(screen.getByRole("table")).toHaveAttribute("aria-rowcount", "3");
    expect(screen.getByText("Item 1").closest("tr")).toHaveAttribute("aria-rowindex", "3");
  });

  it("keeps every group's title and spaces the groups the window is not in", async () => {
    const groups = Array.from({ length: 300 }, (_, g) => ({
      key: `g${g}`,
      title: `Group ${g}`,
      rows: items(g * 10, g * 10 + 10),
    }));
    render(table(groups));

    // Every group is a named row group with its title, drawn or not.
    expect(screen.getAllByRole("rowgroup").filter((g) => g.tagName === "TBODY")).toHaveLength(300);
    expect(document.querySelectorAll(".hd-group-row")).toHaveLength(300);
    expect(rowsDrawn()).toBeLessThanOrEqual(90);

    // Group 150 starts 1 heading + 150 titles + 1,500 rows down.
    await scrollTo(HEAD + 150 * (TITLE + 10 * ROW));
    await waitFor(() => expect(screen.getByText("Item 1500")).toBeInTheDocument());
    expect(screen.queryByText("Item 0")).not.toBeInTheDocument();
    expect(screen.getByRole("rowgroup", { name: "Group 150" })).toBeInTheDocument();
    expect(screen.getByRole("table")).toHaveAttribute("aria-rowcount", String(1 + 300 + 3000));
  });

  it("leaves a group that the window misses as one spacer under its title", () => {
    const groups = [
      { key: "a", title: "Alpha", rows: items(0, 200) },
      { key: "b", title: "Beta", rows: items(200, 400) },
    ];
    render(table(groups));

    const beta = screen.getByRole("rowgroup", { name: "Beta" });
    expect(beta.querySelectorAll("tr.hd-row")).toHaveLength(0);
    expect(beta.querySelectorAll(".hd-group-row")).toHaveLength(1);
    expect(beta.querySelectorAll(".hd-spacer")).toHaveLength(1);
  });

  it("draws rows again only when they come into the window", async () => {
    const cell = vi.fn((item: Item) => item.name);
    const counted: TableColumn<Item>[] = [{ id: "name", header: "Name", cell }];
    const groups = [{ key: "All", title: "All", rows: items(0, 1000) }];
    render(
      <GroupedTable<Item>
        columns={counted}
        groups={groups}
        grouped
        rowKey={(item) => item.id}
        onRowClick={() => {}}
      />,
    );
    const first = cell.mock.calls.length;
    expect(first).toBeLessThanOrEqual(90);
    cell.mockClear();

    // About a screen down: some rows join the window, none of those drawn already.
    await scrollTo(TITLE + HEAD + 12 * ROW);
    const ids = cell.mock.calls.map(([item]) => item.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids.every((id) => id >= first - 60)).toBe(true);
    expect(ids.length).toBeLessThan(first);
  });

  it("keeps the row that has the focus drawn when the window moves on", async () => {
    const groups = [{ key: "All", title: "All", rows: items(0, 1000) }];
    render(table(groups));
    const user = userEvent.setup();

    await user.click(screen.getByRole("button", { name: "Item 4" }));
    screen.getByRole("button", { name: "Item 4" }).focus();
    await scrollTo(HEAD + TITLE + 800 * ROW);

    await waitFor(() => expect(screen.getByText("Item 800")).toBeInTheDocument());
    const kept = screen.getByRole("button", { name: "Item 4" });
    expect(kept).toBeInTheDocument();
    expect(kept).toHaveFocus();
    // A few of its neighbours go with it, so Tab has somewhere to go.
    expect(screen.getByRole("button", { name: "Item 7" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Item 20" })).not.toBeInTheDocument();

    // Once the focus is gone it is let go.
    act(() => kept.blur());
    await scrollTo(HEAD + TITLE + 801 * ROW);
    await scrollTo(HEAD + TITLE + 20 * ROW);
    await waitFor(() => expect(screen.getByText("Item 20")).toBeInTheDocument());
    await scrollTo(HEAD + TITLE + 900 * ROW);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Item 4" })).toBeNull());
  });

  it("follows the rows when the list is replaced by a shorter one", async () => {
    const { rerender } = render(table([{ key: "All", title: "All", rows: items(0, 1000) }]));
    await scrollTo(HEAD + TITLE + 900 * ROW);
    await waitFor(() => expect(screen.getByText("Item 900")).toBeInTheDocument());

    // A search narrows the list while the page is still scrolled far down.
    rerender(table([{ key: "All", title: "All", rows: items(0, 5) }]));
    await scrollTo(0);

    await waitFor(() => expect(names()).toHaveLength(5));
    expect(document.querySelectorAll(".hd-spacer")).toHaveLength(0);
  });
});
