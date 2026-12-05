import { readFileSync } from "node:fs";
import postcss from "postcss";
import { describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { GroupedTable } from "./GroupedTable";
import type { TableColumn, TableGroup } from "./GroupedTable";

interface Item {
  id: number;
  name: string;
  kind: string;
  amount: number;
  gone?: boolean;
}

const COLUMNS: TableColumn<Item>[] = [
  { id: "name", header: "Name", cell: (item) => item.name },
  { id: "kind", header: "Kind", width: "20%", narrowHidden: true, cell: (item) => item.kind },
  { id: "amount", header: "Amount", width: "15%", numeric: true, cell: (item) => item.amount },
];

const GROUPS: TableGroup<Item>[] = [
  {
    key: "a",
    title: "Alpha",
    rows: [
      { id: 1, name: "One", kind: "x", amount: 10 },
      { id: 2, name: "Two", kind: "x", amount: 20, gone: true },
    ],
  },
  { key: "b", title: "Beta", rows: [{ id: 3, name: "Three", kind: "y", amount: 30 }] },
  { key: "c", title: "Gamma", rows: [{ id: 4, name: "Four", kind: "z", amount: 40 }] },
];

function renderTable(
  props: Partial<Parameters<typeof GroupedTable<Item>>[0]> = {},
  groups = GROUPS,
) {
  return render(
    <GroupedTable<Item>
      columns={COLUMNS}
      groups={groups}
      grouped
      rowKey={(item) => item.id}
      isMuted={(item) => item.gone === true}
      onRowClick={() => {}}
      {...props}
    />,
  );
}

// Issue #51: one table for the whole page, so columns line up across groups.
describe("GroupedTable", () => {
  it("is one table with one heading row, however many groups there are", () => {
    renderTable();

    expect(screen.getAllByRole("table")).toHaveLength(1);
    expect(screen.getAllByRole("columnheader").map((h) => h.textContent)).toEqual([
      "Name",
      "Kind",
      "Amount",
    ]);
    // The heading row is visible: in a head, not hidden from view.
    const table = screen.getByRole("table");
    expect(table.querySelectorAll("thead")).toHaveLength(1);
    expect(table.querySelector("thead")).not.toHaveClass("hd-sr-only");
  });

  it("gives each group a row group named by its title, opening with the title row and count", () => {
    renderTable();

    const groups = screen.getAllByRole("rowgroup").filter((g) => g.tagName === "TBODY");
    expect(groups).toHaveLength(3);
    const alpha = screen.getByRole("rowgroup", { name: "Alpha" });
    const [titleRow, ...rows] = within(alpha).getAllByRole("row");
    expect(titleRow).toHaveTextContent("Alpha2");
    expect(within(titleRow).getByRole("heading", { level: 2 })).toHaveTextContent("Alpha2");
    // The title cell spans the columns that show below 900px; the spacer cell
    // (hidden from assistive technology) takes the narrow-hidden one's place.
    expect(within(titleRow).getByRole("cell")).toHaveAttribute("colspan", "2");
    // The count is the group's whole size.
    expect(rows).toHaveLength(2);
    expect(screen.getByRole("rowgroup", { name: "Beta" })).toBeInTheDocument();
    expect(screen.getByRole("rowgroup", { name: "Gamma" })).toBeInTheDocument();
  });

  it("has no title row, and no named row group, when not grouped", () => {
    renderTable({ grouped: false }, [{ key: "All", title: "All", rows: [GROUPS[0].rows[0]] }]);

    expect(screen.getAllByRole("table")).toHaveLength(1);
    expect(screen.queryByRole("heading")).not.toBeInTheDocument();
    expect(screen.getAllByRole("row")).toHaveLength(2); // heading row, one item
    expect(screen.queryByRole("rowgroup", { name: /./ })).not.toBeInTheDocument();
    expect(screen.getAllByRole("columnheader")).toHaveLength(3);
  });

  it("sets the same column widths whatever the number of groups", () => {
    const widths = (groups: TableGroup<Item>[]) => {
      const { container, unmount } = renderTable({}, groups);
      const result = [...container.querySelectorAll<HTMLElement>("col")].map((col) => [
        col.className,
        col.style.width,
      ]);
      unmount();
      return result;
    };

    const one = widths([GROUPS[0]]);
    expect(one).toEqual([
      ["hd-col--name", ""],
      ["hd-col--kind hd-col--narrow-hidden", "20%"],
      ["hd-col--amount", "15%"],
    ]);
    expect(widths(GROUPS)).toEqual(one);
  });

  it("marks a narrow-hidden column in its heading, cells and <col>, and only that one", () => {
    const { container } = renderTable();

    const hidden = [...container.querySelectorAll(".hd-col--narrow-hidden")].filter(
      (el) => !el.closest(".hd-group-row"),
    );
    expect(hidden.map((el) => el.tagName).sort()).toEqual(["COL", "TD", "TD", "TD", "TD", "TH"]);
    expect(hidden.every((el) => el.classList.contains("hd-col--kind"))).toBe(true);
    // The title cell is never one of them.
    expect(container.querySelector(".hd-group-row td")).not.toHaveClass("hd-col--narrow-hidden");
  });

  // #108: a title cell spanning every column, hidden ones included, made the
  // table add a column of its own below 900px, so the real columns shrank to
  // part of the table's width. The title spans the columns that show, and an
  // empty cell takes the hidden ones' place, hiding with them.
  it("spans a title row over the columns that show, with a cell for the hidden ones", () => {
    const { container } = renderTable();

    for (const row of container.querySelectorAll(".hd-group-row")) {
      const [title, spacer, ...rest] = row.querySelectorAll("td");
      expect(rest).toHaveLength(0);
      expect(title).toHaveAttribute("colspan", "2");
      expect(title).not.toHaveClass("hd-col--narrow-hidden");
      expect(spacer).toHaveAttribute("colspan", "1");
      expect(spacer).toHaveClass("hd-col--narrow-hidden");
      expect(spacer).toHaveAttribute("aria-hidden", "true");
    }
  });

  // 033 FR-008: below 800 CSS px (from 110% zoom in the smallest window) the
  // list keeps fewer columns still; those it drops below 50em go as the narrow
  // ones do.
  it("marks a narrowest-hidden column, and gives it a title row cell of its own", () => {
    const columns: TableColumn<Item>[] = [
      ...COLUMNS,
      { id: "note", header: "Note", narrowestHidden: true, cell: (item) => item.name },
    ];
    const { container } = renderTable({ columns });

    const marked = [...container.querySelectorAll(".hd-col--narrowest-hidden")].filter(
      (el) => !el.closest(".hd-group-row"),
    );
    expect(marked.map((el) => el.tagName).sort()).toEqual(["COL", "TD", "TD", "TD", "TD", "TH"]);
    expect(marked.every((el) => el.classList.contains("hd-col--note"))).toBe(true);
    for (const row of container.querySelectorAll(".hd-group-row")) {
      const [title, narrow, narrowest, ...rest] = row.querySelectorAll("td");
      expect(rest).toHaveLength(0);
      expect(title).toHaveAttribute("colspan", "2");
      expect(narrow).toHaveClass("hd-col--narrow-hidden");
      expect(narrowest).toHaveAttribute("colspan", "1");
      expect(narrowest).toHaveClass("hd-col--narrowest-hidden");
      expect(narrowest).toHaveAttribute("aria-hidden", "true");
    }
  });

  it("gives a title row one cell when no column hides", () => {
    const { container } = renderTable({ columns: COLUMNS.filter((c) => !c.narrowHidden) });

    const cells = container.querySelectorAll(".hd-group-row")[0].querySelectorAll("td");
    expect(cells).toHaveLength(1);
    expect(cells[0]).toHaveAttribute("colspan", "2");
  });

  it("hides the narrow column in CSS by its class, not by its position", () => {
    const css = postcss.parse(readFileSync("src/features/browse/collection.css", "utf8"));

    // The old rule hid the third column, which was a different column for
    // each grouping.
    const positional: string[] = [];
    css.walkRules((rule) => {
      if (rule.selector.includes("nth-child")) positional.push(rule.selector);
    });
    expect(positional).toEqual([]);
    const narrowDisplay: string[] = [];
    css.walkAtRules("media", (media) => {
      if (media.params !== "(max-width: 56.25em)") return;
      media.walkRules((rule) => {
        if (!rule.selectors.includes(".hd-table .hd-col--narrow-hidden")) return;
        rule.walkDecls("display", (decl) => void narrowDisplay.push(decl.value));
      });
    });
    expect(narrowDisplay).toEqual(["none"]);

    const narrowestDisplay: string[] = [];
    css.walkAtRules("media", (media) => {
      if (media.params !== "(width < 50em)") return;
      media.walkRules((rule) => {
        if (!rule.selectors.includes(".hd-table .hd-col--narrowest-hidden")) return;
        rule.walkDecls("display", (decl) => void narrowestDisplay.push(decl.value));
      });
    });
    expect(narrowestDisplay).toEqual(["none"]);
  });

  it("right-aligns a numeric column and mutes a muted row", () => {
    renderTable();

    expect(screen.getByRole("columnheader", { name: "Amount" })).toHaveClass("hd-table__num");
    expect(screen.getByText("10")).toHaveClass("hd-table__num", "hd-num");
    expect(screen.getByText("Two").closest("tr")).toHaveClass("hd-row", "hd-row--disposed");
    expect(screen.getByText("One").closest("tr")).not.toHaveClass("hd-row--disposed");
  });

  it("reports a clicked row", async () => {
    const onRowClick = vi.fn();
    renderTable({ onRowClick });

    await userEvent.setup().click(screen.getByText("Three"));

    expect(onRowClick).toHaveBeenCalledWith(GROUPS[1].rows[0]);
  });

  // Issue #51: every batch of rows used to render every row already mounted
  // (about 400 ms of React commit at 5,000 to 10,000 rows).
  describe("rendering more rows", () => {
    const items = (from: number, to: number): Item[] =>
      Array.from({ length: to - from }, (_, i) => ({
        id: from + i,
        name: `Item ${from + i}`,
        kind: "x",
        amount: from + i,
      }));
    const group = (rows: Item[]): TableGroup<Item>[] => [{ key: "All", title: "All", rows }];
    const rowKey = (item: Item) => item.id;
    const onRowClick = () => {};

    function countedColumns() {
      const cell = vi.fn((item: Item) => item.name);
      const columns: TableColumn<Item>[] = [
        { id: "name", header: "Name", cell },
        { id: "amount", header: "Amount", numeric: true, cell: (item) => item.amount },
      ];
      return { cell, columns };
    }

    it("renders a row again when its own row object, its muting or the columns change", () => {
      const { cell, columns } = countedColumns();
      const rows = items(0, 3);
      const table = (props: {
        columns?: TableColumn<Item>[];
        rows?: Item[];
        isMuted?: (item: Item) => boolean;
      }) => (
        <GroupedTable<Item>
          columns={props.columns ?? columns}
          groups={group(props.rows ?? rows)}
          grouped
          rowKey={rowKey}
          isMuted={props.isMuted}
          onRowClick={onRowClick}
        />
      );
      const { rerender } = render(table({}));
      cell.mockClear();

      rerender(table({ rows: [rows[0], { ...rows[1], name: "Renamed" }, rows[2]] }));
      expect(cell.mock.calls.map(([item]) => item.id)).toEqual([1]);
      expect(screen.getByText("Renamed")).toBeInTheDocument();
      cell.mockClear();

      rerender(table({ rows, isMuted: (item) => item.id === 2 }));
      expect(screen.getByText("Item 2").closest("tr")).toHaveClass("hd-row--disposed");
      cell.mockClear();

      // A regrouping hands over new columns: every row is drawn against them.
      rerender(table({ rows, columns: [...columns], isMuted: (item) => item.id === 2 }));
      expect(cell).toHaveBeenCalledTimes(3);
    });
  });
});
