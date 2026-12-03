import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { GroupedTable } from "./GroupedTable";
import { captureAnchor, clearPendingAnchor, restoreAnchor } from "./scrollAnchor";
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
/** Whether the page keeps the scroll position within the page as it is drawn. */
let clamped = false;
/** What a row is tall, by its item's id: ROW unless a test says otherwise. */
let rowHeight: (id: number) => number = () => ROW;

const idOf = (row: HTMLElement) => Number(/Item (\d+)/.exec(row.textContent ?? "")?.[1]);

/** How tall a row of the table is, drawn or a spacer standing for rows. */
function heightOfTr(tr: HTMLElement): number {
  if (tr.dataset.slot !== undefined) return rowHeight(idOf(tr));
  if (tr.classList.contains("hd-group-row")) return TITLE;
  return parseFloat(tr.querySelector<HTMLElement>("td")?.style.height ?? "0") || 0;
}

/** Where a row is in the page, from what comes before it in the table. */
function docTop(tr: HTMLElement): number {
  let y = HEAD;
  for (const row of Array.from(tr.closest("table")!.querySelectorAll<HTMLElement>("tbody > tr"))) {
    if (row === tr) return y;
    y += heightOfTr(row);
  }
  return y;
}

/** The scroll position, held within the page as drawn when a test asks for it, as a
 * browser does when a page gets shorter. */
function scrollPosition(): number {
  if (clamped) {
    let page = HEAD;
    for (const tr of document.querySelectorAll<HTMLElement>("tbody > tr")) page += heightOfTr(tr);
    scrolled = Math.max(0, Math.min(scrolled, page - VIEWPORT));
  }
  return scrolled;
}

function layOut() {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const el = this as HTMLElement;
    let top = 0;
    let height = 0;
    if (el.tagName === "TABLE") top = -scrollPosition();
    else if (el.tagName === "TR" && el.dataset.slot !== undefined) {
      height = rowHeight(idOf(el));
      top = docTop(el) - scrolled;
    } else if (el.classList.contains("hd-group-row")) height = TITLE;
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
  clamped = false;
  rowHeight = () => ROW;
  Object.defineProperty(window, "scrollY", { get: scrollPosition, configurable: true });
  layOut();
  // A scroll the table makes itself moves the page, as in the browser.
  vi.spyOn(window, "scrollTo").mockImplementation(((_x: number, y: number) => {
    scrolled = y;
    scrollPosition();
  }) as typeof window.scrollTo);
});

afterEach(() => {
  clearPendingAnchor();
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

  it("keeps the row that has the focus drawn while the window is in the background", async () => {
    render(table([{ key: "All", title: "All", rows: items(0, 1000) }]));
    await waitFor(() => expect(screen.getByText("Item 4")).toBeInTheDocument());
    const kept = screen.getByRole("button", { name: "Item 4" });
    act(() => kept.focus());
    await scrollTo(HEAD + TITLE + 800 * ROW);
    await waitFor(() => expect(screen.getByText("Item 800")).toBeInTheDocument());

    // Switching to another app blurs the button with nowhere for the focus to go,
    // and the button stays the document's active element.
    act(() => {
      kept.dispatchEvent(new FocusEvent("blur", { relatedTarget: null }));
      kept.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: null }));
    });
    await scrollTo(HEAD + TITLE + 801 * ROW);

    expect(screen.getByRole("button", { name: "Item 4" })).toBe(kept);
    expect(kept).toHaveFocus();
  });

  it("keeps the row that has the focus drawn when rows before it are removed", async () => {
    const { rerender } = render(table([{ key: "All", title: "All", rows: items(0, 1000) }]));
    await scrollTo(HEAD + TITLE + 300 * ROW);
    await waitFor(() => expect(screen.getByText("Item 300")).toBeInTheDocument());
    act(() => screen.getByRole("button", { name: "Item 300" }).focus());
    await scrollTo(HEAD + TITLE + 800 * ROW);
    await waitFor(() => expect(screen.getByText("Item 800")).toBeInTheDocument());

    // A refresh drops the first hundred rows, so Item 300 is the group's 200th row.
    rerender(table([{ key: "All", title: "All", rows: items(100, 1000) }]));

    await waitFor(() => expect(screen.getByText("Item 800")).toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Item 300" })).toHaveFocus();
  });

  it("keeps the row at the top of the view in place when rows above it are removed", async () => {
    const before = [
      { key: "a", title: "Alpha", rows: items(0, 200) },
      { key: "b", title: "Beta", rows: items(200, 400) },
    ];
    const { rerender } = render(table(before));
    // 20px into row 300, the hundredth of Beta.
    await scrollTo(HEAD + 2 * TITLE + 300 * ROW + 20);
    await waitFor(() => expect(screen.getByText("Item 300")).toBeInTheDocument());

    // A refresh drops a hundred rows of Alpha, all of them above the view.
    rerender(
      table([
        { key: "a", title: "Alpha", rows: items(100, 200) },
        { key: "b", title: "Beta", rows: items(200, 400) },
      ]),
    );

    await waitFor(() => expect(scrolled).toBe(HEAD + 2 * TITLE + 200 * ROW + 20));
    const top = screen.getByText("Item 300").closest("tr")!.getBoundingClientRect().top;
    expect(top).toBeCloseTo(-20, 0);
  });

  it("stays at the end when rows above the view are removed there, since the page being shorter already moved it", async () => {
    clamped = true;
    const before = [
      { key: "a", title: "Alpha", rows: items(0, 200) },
      { key: "b", title: "Beta", rows: items(200, 400) },
    ];
    const { rerender } = render(table(before));
    await scrollTo(HEAD + 2 * TITLE + 400 * ROW - VIEWPORT);
    await waitFor(() => expect(screen.getByText("Item 399")).toBeInTheDocument());

    rerender(
      table([
        { key: "a", title: "Alpha", rows: items(100, 200) },
        { key: "b", title: "Beta", rows: items(200, 400) },
      ]),
    );

    // The end of the page, now a hundred rows shorter, and the last row in view.
    await act(async () => {});
    expect(scrolled).toBe(HEAD + 2 * TITLE + 300 * ROW - VIEWPORT);
    const last = screen.getByText("Item 399").closest("tr")!.getBoundingClientRect();
    expect(last.bottom).toBeLessThanOrEqual(VIEWPORT);
    expect(last.top).toBeGreaterThanOrEqual(0);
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

describe("GroupedTable measured heights (issue #109)", () => {
  // The first 100 rows are 200px tall, the rest 40: both unlike the 64px a row
  // is taken to be before it is measured.
  const tall = (id: number) => (id < 100 ? 200 : 40);
  const ungrouped = (render_: (item: Item) => string = (item) => item.name) => {
    const counted: TableColumn<Item>[] = [{ id: "name", header: "Name", cell: render_ }];
    return (
      <GroupedTable<Item>
        columns={counted}
        groups={[{ key: "All", title: "All", rows: items(0, 1000) }]}
        grouped={false}
        rowKey={(item) => item.id}
        onRowClick={() => {}}
      />
    );
  };

  it("moves the page by what the rows measured above the view change, so the row at the top stays", async () => {
    rowHeight = tall;
    render(ungrouped());
    // The rows drawn at first are measured tall, so the rest are taken as 200.
    await scrollTo(HEAD + 500 * 200);
    await waitFor(() => expect(screen.getByText("Item 500")).toBeInTheDocument());

    // Rows around 500 are 40, so the rows above the view are worth less than they
    // were taken for: the page moves up by as much to keep row 500 at the top.
    expect(scrolled).toBeLessThan(HEAD + 500 * 200);
    const top = screen.getByText("Item 500").closest("tr")!.getBoundingClientRect().top;
    expect(top).toBeCloseTo(0, 0);
  });

  it("moves the page once the taller list is drawn, since a browser stops a scroll at the end of the page as drawn", async () => {
    // The rows at the start are the 64px a row is taken to be, so nothing moves
    // until the end is drawn, where they are 200px.
    rowHeight = (id) => (id < 100 ? ROW : 200);
    clamped = true;
    render(ungrouped());

    // The end of the list as it is taken to be before it is measured.
    await scrollTo(HEAD + 1000 * 64 - VIEWPORT);
    await waitFor(() => expect(scrolled).toBeGreaterThan(HEAD + 1000 * 64));

    // The row that was at the top of the view still is, 200px a row further down.
    const atTop = [...document.querySelectorAll<HTMLElement>("tr.hd-row")].filter((tr) => {
      const { top } = tr.getBoundingClientRect();
      return top <= 0 && top + 200 > 0;
    });
    expect(atTop).toHaveLength(1);
    expect(idOf(atTop[0])).toBeGreaterThan(900);
  });

  it("stays at the end of a list whose rows are shorter than they were taken to be, since the page being shorter already moved it", async () => {
    rowHeight = (id) => (id < 100 ? ROW : 20);
    clamped = true;
    render(ungrouped());

    await scrollTo(HEAD + 1000 * 64 - VIEWPORT);
    await waitFor(() => expect(screen.getByText("Item 999")).toBeInTheDocument());

    // Moving by what the rows above the view lost, as well as the page being
    // shorter, would leave the end tens of thousands of px below the view.
    let page = HEAD;
    for (const tr of document.querySelectorAll<HTMLElement>("tbody > tr")) page += heightOfTr(tr);
    expect(page - VIEWPORT - scrolled).toBeLessThan(VIEWPORT);
  });

  it("keeps the heights of rows that were drawn once they are not", async () => {
    rowHeight = tall;
    const seen = new Set<number>();
    render(
      ungrouped((item) => {
        seen.add(item.id);
        return item.name;
      }),
    );
    await scrollTo(HEAD + 300 * 200);
    await waitFor(() => expect(names().some((n) => Number(n!.slice(5)) >= 200)).toBe(true));
    expect(screen.queryByText("Item 0")).not.toBeInTheDocument();

    // The first spacer stands for the rows above those drawn: each that was
    // drawn at its own height, the rest at one height, which is the mean of those
    // drawn (give or take the px the mean may drift before it is taken up).
    const first = Math.min(...names().map((n) => Number(n!.slice(5))));
    const measured = [...seen];
    const mean = measured.reduce((sum, id) => sum + tall(id), 0) / measured.length;
    const known = measured.filter((id) => id < first);
    const spacer = document.querySelector<HTMLElement>(".hd-spacer td")!;
    const rest =
      (parseFloat(spacer.style.height) - known.reduce((sum, id) => sum + tall(id), 0)) /
      (first - known.length);
    expect(Math.abs(rest - mean)).toBeLessThanOrEqual(1);
  });

  it("goes back to the row that was at the top of the view when the list is drawn again (#109)", async () => {
    rowHeight = tall;
    const first = render(ungrouped());
    // 50px into row 500, which the rows around it then make 40px tall: the page
    // is moved from the pixel it was scrolled to, and a pixel is not where it is.
    await scrollTo(HEAD + 500 * 200 + 50);
    await waitFor(() => expect(screen.getByText("Item 500")).toBeInTheDocument());
    const anchor = captureAnchor();
    // Row 500 is 40px, so 50px into it is 10px into the row after.
    expect(anchor?.key).toBe(501);
    expect(anchor?.offset).toBeCloseTo(-10, 0);
    first.unmount();
    expect(captureAnchor()).toBeNull();

    // Drawn again with nothing known of the heights, the page at the top.
    scrolled = 0;
    render(ungrouped());
    await act(async () => {
      expect(restoreAnchor(anchor!)).toBe(true);
    });
    await waitFor(() => expect(screen.getByText("Item 501")).toBeInTheDocument());
    const top = screen.getByText("Item 501").closest("tr")!.getBoundingClientRect().top;
    expect(top).toBeCloseTo(-10, 0);
  });

  it("goes back to the group whose title is at the top of the view, whatever the row above it measures (#109)", async () => {
    // Groups of a 64px row and a 20px one, so the rows not yet measured, taken as
    // the mean of those that are, are not what they measure.
    rowHeight = (id) => (id % 2 ? 20 : ROW);
    const pairs = () =>
      table(
        Array.from({ length: 300 }, (_, g) => ({
          key: `g${g}`,
          title: `Group ${g}`,
          rows: items(2 * g, 2 * g + 2),
        })),
      );
    const first = render(pairs());
    await scrollTo(HEAD + 100 * (TITLE + ROW + 20));
    await waitFor(() => expect(screen.getByText("Item 200")).toBeInTheDocument());
    // 10px into the title of the group of rows 200 and 201.
    await scrollTo(docTop(screen.getByText("Item 200").closest("tr")!) - TITLE + 10);
    const top = screen.getByText("Item 200").closest("tr")!.getBoundingClientRect().top;
    const anchor = captureAnchor();
    // The row above the title is out of view, so it is not what the view follows.
    expect(anchor?.key).toBe(200);
    first.unmount();

    scrolled = 0;
    render(pairs());
    await act(async () => {
      expect(restoreAnchor(anchor!)).toBe(true);
    });
    await waitFor(() =>
      expect(screen.getByText("Item 200").closest("tr")!.getBoundingClientRect().top).toBeCloseTo(
        top,
        0,
      ),
    );
  });

  it("goes back to the row when the list is drawn after the page asked for it", async () => {
    rowHeight = tall;
    let fellBack = 0;
    expect(restoreAnchor({ key: 500, offset: -50 }, () => (fellBack += 1))).toBe(true);
    scrolled = 0;
    render(ungrouped());
    await waitFor(() => expect(screen.getByText("Item 500")).toBeInTheDocument());
    const top = screen.getByText("Item 500").closest("tr")!.getBoundingClientRect().top;
    expect(top).toBeCloseTo(-50, 0);
    expect(fellBack).toBe(0);
  });

  it("goes to where the page was when the list drawn later has no such row", async () => {
    let fellBack = 0;
    expect(restoreAnchor({ key: 5000, offset: 0 }, () => (fellBack += 1))).toBe(true);
    render(ungrouped());
    expect(fellBack).toBe(1);
  });

  it("does not take the page back once the person has scrolled", async () => {
    rowHeight = tall;
    restoreAnchor({ key: 500, offset: 0 });
    window.dispatchEvent(new Event("wheel"));
    render(ungrouped());
    await act(async () => {});
    expect(screen.queryByText("Item 500")).not.toBeInTheDocument();
    expect(scrolled).toBe(0);
  });

  it("does not wait for a list once the page is left", async () => {
    rowHeight = tall;
    restoreAnchor({ key: 500, offset: 0 });
    clearPendingAnchor();
    render(ungrouped());
    await act(async () => {});
    expect(screen.queryByText("Item 500")).not.toBeInTheDocument();
  });

  it("does not go back to a row the list no longer has", async () => {
    render(ungrouped());
    await act(async () => {
      expect(restoreAnchor({ key: 5000, offset: 0 })).toBe(false);
    });
  });
});
