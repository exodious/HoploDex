import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import type { RecordLabel } from "../mounts/types";
import { BrowseList } from "./BrowseList";
import { GROUP_BY_OPTIONS } from "./types";
import type { FirearmSummary, GroupBy, FirearmGroup } from "./types";
import { render } from "../../test/sessionScope";

// The thumbnail talks to Tauri; it isn't under test.
vi.mock("./FirearmThumbnail", () => ({ FirearmThumbnail: () => null }));

function summary(overrides: Partial<FirearmSummary>): FirearmSummary {
  return {
    storageLocationId: null,
    id: 1,
    make: "Glock",
    model: "17",
    nickname: null,
    serialNumber: "G-1",
    caliber: "9mm",
    cartridge: null,
    firearmTypeName: "Handgun",
    actionTypeName: null,
    registeredAs: null,
    status: "active",
    thumbnailPhotoId: null,
    genericThumbnailKey: "handgun",
    estimatedValue: 500,
    valueUpdatedOn: null,
    verifiedOn: null,
    valueOverdue: false,
    verificationDue: false,
    insuranceWarning: "none",
    insurancePolicyId: null,
    scheduledCoverageAmount: null,
    // 006 US2: not mounted, nothing mounted on it.
    mountedOn: null,
    mountedCounts: { firearms: 0, accessories: 0 },
    ...overrides,
  };
}

const LONG_CARTRIDGE =
  "Extremely Long Wildcat Cartridge Name Improved by a Custom Gunsmith in 1987";

const firearms = [
  summary({ id: 1, model: "17", cartridge: "9x19mm Parabellum", caliber: "9mm" }),
  summary({ id: 2, make: "Hawken", model: "Plains", cartridge: null, caliber: ".50" }),
  summary({ id: 3, make: "Custom", model: "Rifle", cartridge: LONG_CARTRIDGE, caliber: ".30" }),
];

function renderList(groupBy: GroupBy | undefined) {
  const groups: FirearmGroup[] = [{ key: "All", firearms }];
  render(<BrowseList groups={groups} groupBy={groupBy} onSelect={vi.fn()} />);
}

// 004 FR-027, US1-10, contracts/ui-entry.md §6.
describe("BrowseList cartridge and caliber", () => {
  it("shows the cartridge with its caliber, or the caliber alone", () => {
    renderList(undefined);

    const glock = screen.getByRole("row", { name: /Glock 17/ });
    expect(within(glock).getByText("9x19mm Parabellum (9mm)")).toBeInTheDocument();
    const hawken = screen.getByRole("row", { name: /Hawken Plains/ });
    expect(within(hawken).getByText(".50")).toBeInTheDocument();
    expect(within(hawken).queryByText(/\(/)).not.toBeInTheDocument();
  });

  // #363: the cell holds the whole text, not an ellipsis; the e2e check at the
  // window's minimum width (browse-search.e2e.ts) shows it isn't clipped.
  it("shows a long cartridge whole in its cell and in the row's name", () => {
    renderList(undefined);

    const cell = screen.getByRole("cell", { name: `${LONG_CARTRIDGE} (.30)` });
    expect(cell).toHaveClass("hd-col--caliber");
    expect(cell).toHaveTextContent(`${LONG_CARTRIDGE} (.30)`);
    expect(
      screen.getByRole("row", { name: new RegExp(`${LONG_CARTRIDGE} \\(\\.30\\)`) }),
    ).toBeInTheDocument();
  });

  it.each([["caliber"], ["cartridge"]] as const)(
    "hides the Caliber column when grouped by %s",
    (groupBy) => {
      renderList(groupBy);
      expect(screen.queryByRole("columnheader", { name: "Caliber" })).not.toBeInTheDocument();
      expect(screen.queryByText("9x19mm Parabellum (9mm)")).not.toBeInTheDocument();
    },
  );

  it("shows the Caliber column otherwise", () => {
    renderList("make");
    expect(screen.getByRole("columnheader", { name: "Caliber" })).toBeInTheDocument();
  });

  // 004 US1-6
  it("offers Cartridge in the Group by control, after Caliber", () => {
    const values = GROUP_BY_OPTIONS.map((option) => option.value);
    expect(values).toContain("cartridge");
    expect(values.indexOf("cartridge")).toBe(values.indexOf("caliber") + 1);
    expect(GROUP_BY_OPTIONS.find((option) => option.value === "cartridge")?.label).toBe(
      "Cartridge",
    );
  });
});

// Issue #51: one table, the same columns in every group, the same one dropped
// in a narrow window whatever the grouping.
describe("BrowseList as one table", () => {
  const groups: FirearmGroup[] = [
    { key: "Handgun", firearms: [firearms[0]] },
    { key: "Rifle", firearms: [firearms[1], firearms[2]] },
  ];

  it("is one table with one heading row, and a labeled row group per group", () => {
    render(<BrowseList groups={groups} groupBy="type" onSelect={vi.fn()} />);

    expect(screen.getAllByRole("table")).toHaveLength(1);
    expect(screen.getAllByRole("columnheader").map((h) => h.textContent)).toEqual([
      "Firearm",
      "Caliber",
      "Action",
      "Est. value",
      "Coverage",
    ]);
    const rifles = screen.getByRole("rowgroup", { name: "Rifle" });
    // The title row, then the two firearms.
    expect(within(rifles).getAllByRole("row")).toHaveLength(3);
    expect(screen.getByRole("rowgroup", { name: "Handgun" })).toBeInTheDocument();
  });

  it("has no title row when not grouped", () => {
    render(<BrowseList groups={groups.slice(1)} groupBy={undefined} onSelect={vi.fn()} />);

    expect(screen.queryByRole("heading", { level: 2 })).not.toBeInTheDocument();
    expect(screen.getAllByRole("row")).toHaveLength(3); // heading row, two firearms
  });

  it.each([undefined, "type", "action_type", "caliber", "cartridge", "make"] as const)(
    "drops only Type in a narrow window, grouped by %s",
    (groupBy) => {
      render(<BrowseList groups={groups} groupBy={groupBy} onSelect={vi.fn()} />);

      const narrowHidden = screen
        .queryAllByRole("columnheader")
        .filter((header) => header.classList.contains("hd-col--narrow-hidden"))
        .map((header) => header.textContent);
      expect(narrowHidden).toEqual(groupBy === "type" ? [] : ["Type"]);
    },
  );

  it("gives the same column the same width however it is grouped", () => {
    const widthOf = (groupBy: GroupBy | undefined) => {
      const { container, unmount } = render(
        <BrowseList groups={groups} groupBy={groupBy} onSelect={vi.fn()} />,
      );
      const width = container.querySelector<HTMLElement>("col.hd-col--value")?.style.width;
      unmount();
      return width;
    };

    expect(widthOf(undefined)).toBe("14%");
    expect(widthOf("make")).toBe("14%");
    expect(widthOf("caliber")).toBe("14%");
  });
});

// 004 US3-8, contracts/ui-entry.md §6.
describe("BrowseList action", () => {
  const withActions = [
    summary({ id: 1, model: "17", actionTypeName: "Semi-automatic" }),
    summary({ id: 2, make: "Hawken", model: "Plains", actionTypeName: null }),
  ];

  function renderActions(groupBy: GroupBy | undefined) {
    const groups: FirearmGroup[] = [{ key: "All", firearms: withActions }];
    render(<BrowseList groups={groups} groupBy={groupBy} onSelect={vi.fn()} />);
  }

  it("shows an Action column after Type, with the name or blank", () => {
    renderActions(undefined);

    const headers = screen.getAllByRole("columnheader").map((header) => header.textContent);
    expect(headers.indexOf("Action")).toBe(headers.indexOf("Type") + 1);
    const glock = screen.getByRole("row", { name: /Glock 17/ });
    expect(within(glock).getByText("Semi-automatic")).toBeInTheDocument();
    const hawken = screen.getByRole("row", { name: /Hawken Plains/ });
    const cells = within(hawken).getAllByRole("cell");
    expect(cells[headers.indexOf("Action")]).toHaveTextContent("");
  });

  it("hides the Action column when grouped by action type, and only then", () => {
    renderActions("action_type");
    expect(screen.queryByRole("columnheader", { name: "Action" })).not.toBeInTheDocument();
    expect(screen.queryByText("Semi-automatic")).not.toBeInTheDocument();
  });

  it("keeps the Type column when grouped by action type", () => {
    renderActions("action_type");
    expect(screen.getByRole("columnheader", { name: "Type" })).toBeInTheDocument();
  });

  it("offers Group by in the order Type, Action, Caliber, Cartridge, Make, Origin, Registered as, Registered to, How acquired, Acquired from, Storage location", () => {
    expect(GROUP_BY_OPTIONS.map((option) => option.label)).toEqual([
      "Type",
      "Action",
      "Caliber",
      "Cartridge",
      "Make",
      "Origin",
      "Registered as",
      "Registered to",
      "How acquired",
      "Acquired from",
      "Storage location",
    ]);
    expect(GROUP_BY_OPTIONS.find((option) => option.label === "Action")?.value).toBe("action_type");
  });
});

// 006 US2-11, FR-016a, contracts/ui-accessories.md §9:
// a mounted firearm names its host under its name; a firearm with records
// mounted on it counts them.
describe("BrowseList mount details (006 US2-11)", () => {
  const upper: RecordLabel = {
    record: { kind: "accessory", id: 11 },
    make: "BCM",
    model: "upper",
    nickname: null,
    typeName: "Upper receiver",
    serialNumber: null,
    status: "active",
  };
  const deerRifle: RecordLabel = {
    record: { kind: "firearm", id: 7 },
    make: "Winchester",
    model: "Model 70",
    nickname: "Deer rifle",
    typeName: "Rifle",
    serialNumber: null,
    status: "active",
  };

  const open = vi.fn();
  const onSelect = vi.fn();

  function renderMounts(items: FirearmSummary[]) {
    const navigation: Navigation = {
      route: { page: "collection" },
      navigate: () => {},
      open,
      back: null,
      openDialog: () => {},
    };
    const groups: FirearmGroup[] = [{ key: "All", firearms: items }];
    render(
      <NavigationContext.Provider value={navigation}>
        <BrowseList groups={groups} groupBy={undefined} onSelect={onSelect} />
      </NavigationContext.Provider>,
    );
  }

  const mounted = summary({ id: 1, make: "Gemtech", model: "GM-45", mountedOn: deerRifle });
  const carrying = summary({
    id: 2,
    make: "Ruger",
    model: "10/22",
    mountedCounts: { firearms: 1, accessories: 2 },
  });
  const both = summary({
    id: 3,
    make: "Springfield",
    model: "Saint",
    mountedOn: upper,
    mountedCounts: { firearms: 0, accessories: 2 },
  });
  const neither = summary({ id: 4, make: "Hawken", model: "Plains" });

  /** The cell holding the firearm's name. */
  const nameCell = (name: RegExp) =>
    within(screen.getByRole("row", { name })).getAllByRole("cell")[0];

  beforeEach(() => {
    open.mockReset();
    onSelect.mockReset();
  });

  it("shows 'Mounted on {host's name}' under a mounted firearm's name, the host a link", async () => {
    const user = userEvent.setup();
    renderMounts([mounted, carrying, both, neither]);

    const cell = nameCell(/Gemtech GM-45/);
    expect(cell).toHaveTextContent(/Mounted on\s*Winchester Model 70 “Deer rifle”/);
    const link =
      within(cell).queryByRole("link", { name: "Winchester Model 70 “Deer rifle”" }) ??
      within(cell).getByRole("button", { name: "Winchester Model 70 “Deer rifle”" });

    await user.click(link);

    expect(open).toHaveBeenCalledWith(expect.objectContaining({ page: "firearm", id: 7 }));
    // Following the host's link does not also open this row's firearm.
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("names an accessory host by its name and kind, and links it to the accessory", async () => {
    const user = userEvent.setup();
    renderMounts([both]);

    const cell = nameCell(/Springfield Saint/);
    expect(cell).toHaveTextContent(/Mounted on\s*BCM upper · Upper receiver/);
    const link =
      within(cell).queryByRole("link", { name: "BCM upper · Upper receiver" }) ??
      within(cell).getByRole("button", { name: "BCM upper · Upper receiver" });
    await user.click(link);

    expect(open).toHaveBeenCalledWith(expect.objectContaining({ page: "accessory", id: 11 }));
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("shows what is mounted under a firearm's name by kind, not linked", () => {
    renderMounts([carrying]);

    const cell = nameCell(/Ruger 10\/22/);
    const text = within(cell).getByText("1 firearm and 2 accessories mounted");
    expect(text.closest("a, button")).toBeNull();
    expect(cell).not.toHaveTextContent(/Mounted on/);
  });

  it("shows both lines, 'Mounted on …' first, for a firearm that is mounted and carrying", () => {
    renderMounts([both]);

    const cell = nameCell(/Springfield Saint/);
    const hostLine = within(cell).getByText(/Mounted on/);
    const countLine = within(cell).getByText("2 accessories mounted");
    expect(
      Boolean(hostLine.compareDocumentPosition(countLine) & Node.DOCUMENT_POSITION_FOLLOWING),
    ).toBe(true);
  });

  it("shows neither line for a firearm that is neither", () => {
    renderMounts([neither]);

    const cell = nameCell(/Hawken Plains/);
    expect(cell).not.toHaveTextContent(/Mounted on|\bmounted\b/);
  });

  it("puts the lines under the name, with the serial number still shown", () => {
    renderMounts([both]);

    const cell = nameCell(/Springfield Saint/);
    const name = within(cell).getByRole("button", { name: /Springfield Saint/ });
    const hostLine = within(cell).getByText(/Mounted on/);
    expect(Boolean(name.compareDocumentPosition(hostLine) & Node.DOCUMENT_POSITION_FOLLOWING)).toBe(
      true,
    );
    expect(cell).toHaveTextContent("G-1");
  });
});

// 020 US2-2, US3-1, FR-007: the coverage cell the Collection and Accessories
// lists share tells a value left unset from a value of $0.
describe("BrowseList coverage cell for a record with no value or $0 (020 US2-2)", () => {
  it("reads No value set when unset and Valued at $0 at $0, never as a warning", () => {
    const groups: FirearmGroup[] = [
      {
        key: "All",
        firearms: [
          summary({ id: 1, model: "Unset", estimatedValue: null }),
          summary({ id: 2, model: "Zero", estimatedValue: 0 }),
        ],
      },
    ];
    render(<BrowseList groups={groups} groupBy={undefined} onSelect={vi.fn()} />);

    const row = (model: string) => screen.getByText(`Glock ${model}`).closest("tr")!;
    expect(within(row("Unset")).getByText("No value set")).toHaveClass("hd-muted");
    expect(within(row("Zero")).getByText("Valued at $0")).toHaveClass("hd-muted");
    expect(within(row("Zero")).queryByText("No value set")).toBeNull();
  });
});

// 022 FR-011, contracts/ui-sort.md §4: the sorted value's line under the serial.
describe("BrowseList sorted value line", () => {
  const sorted = [
    summary({ id: 1, sortValue: "2024-11-15" }),
    summary({ id: 2, make: "Ruger", model: "SR9", serialNumber: "R-1" }),
  ];
  const groups: FirearmGroup[] = [{ key: "All", firearms: sorted }];

  it("shows the line under the serial of a firearm that has the value", () => {
    render(
      <BrowseList
        groups={groups}
        groupBy={undefined}
        sortBy="acquisition_date"
        onSelect={vi.fn()}
      />,
    );
    const glock = screen.getByRole("row", { name: /Glock 17/ });
    expect(within(glock).getByText("Acquired Nov 15, 2024")).toHaveClass("hd-mountline");
    const ruger = screen.getByRole("row", { name: /Ruger SR9/ });
    expect(within(ruger).queryByText(/^Acquired/)).not.toBeInTheDocument();
  });

  it("shows no line for a sort the list already shows, or with no sort", () => {
    for (const sortBy of ["estimated_value", "make_model", undefined] as const) {
      const view = render(
        <BrowseList groups={groups} groupBy={undefined} sortBy={sortBy} onSelect={vi.fn()} />,
      );
      expect(screen.queryByText(/^Acquired/)).not.toBeInTheDocument();
      view.unmount();
    }
  });
});
