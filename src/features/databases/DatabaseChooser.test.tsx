import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { formatBytes } from "../../lib/bytes";
import { formatDateTime, formatRecentDay, formatRecentMoment } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { DatabaseChooser } from "./DatabaseChooser";
import * as databasesService from "./databasesService";
import * as sessionService from "../session/sessionService";
import { setTroubleshootingLog } from "../app/troubleshootingLog";
import type { ChooserState, RecentDatabase, UpgradeProgress } from "./types";

vi.mock("./databasesService");
vi.mock("../session/sessionService");
vi.mock("../app/troubleshootingLog");

/** The backend's events, sent by the test. */
const events = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  return {
    listen: (name: string, handler: (event: { payload: unknown }) => void) => {
      const forName = listeners.get(name) ?? new Set();
      forName.add(handler);
      listeners.set(name, forName);
      return Promise.resolve(() => forName.delete(handler));
    },
    send: (name: string) => listeners.get(name)?.forEach((handler) => handler({ payload: {} })),
  };
});
vi.mock("@tauri-apps/api/event", () => ({ listen: events.listen }));

function recent(name: string, folder: string, lastOpenedAt: string): RecentDatabase {
  return {
    path: `${folder}/${name}.hoplodex`,
    name,
    lastOpenedAt,
    available: true,
    passphraseSaved: false,
    backups: null,
    changedSinceLeftAt: null,
  };
}

const main = recent("Main collection", "/home/sam/Documents/HoploDex", "2026-09-25T10:00:00Z");
const shared = recent("Shared collection", "/mnt/nas/family", "2026-09-20T10:00:00Z");

function chooserState(overrides: Partial<ChooserState> = {}): ChooserState {
  return {
    recent: [main, shared],
    selectedPath: main.path,
    keyringAvailable: false,
    screenLockSupported: false,
    flatpak: false,
    suggested: { folder: "/home/sam/Documents/HoploDex", name: "My collection" },
    notices: [],
    ...overrides,
  };
}

function renderChooser(session: Partial<SessionState> = {}, selectPath?: string) {
  const value: SessionState = {
    status: null,
    openDatabase: vi.fn().mockResolvedValue(undefined),
    createDatabase: vi.fn().mockResolvedValue(undefined),
    closeDatabase: vi.fn().mockResolvedValue(undefined),
    lockDatabase: vi.fn().mockResolvedValue(undefined),
    refreshStatus: vi.fn().mockResolvedValue(undefined),
    dismissNote: vi.fn().mockResolvedValue(undefined),
    restoreBackup: vi.fn().mockResolvedValue(undefined),
    upgradeDatabase: vi.fn().mockResolvedValue(undefined),
    settingsRequested: false,
    requestSettings: vi.fn(),
    clearSettingsRequest: vi.fn(),
    showAbout: vi.fn(),
    ...session,
  };
  render(
    <SessionContext.Provider value={value}>
      <DatabaseChooser selectPath={selectPath} />
    </SessionContext.Provider>,
  );
  return value;
}

/** Sent when the screen locks or the computer is going to sleep. */
const CLEAR_PASSPHRASE_FIELDS = "system:clear-passphrase-fields";

/** The selected row of `name`, or `null`. */
function selectedRow(name: string): HTMLElement | null {
  return (
    [...document.querySelectorAll<HTMLElement>(".hd-db-row--selected")].find(
      (row) => row.querySelector(".hd-db-row__name")?.textContent === name,
    ) ?? null
  );
}

/** The selected row's Open… (Open with a saved passphrase, Opening… while it
 * opens). The passphrase is asked for in the native dialog the open shows,
 * never in the page (amended 2026-11-04 to 003 contracts/ui-databases.md §1). */
function openOf(name: string): HTMLElement {
  const row = selectedRow(name);
  if (!row) throw new Error(`“${name}” isn't selected`);
  // `hidden`: a modal question over the chooser hides the row from the tree.
  return within(row).getByRole("button", { name: /^(Open…|Open|Opening…)$/, hidden: true });
}

const findOpen = (name: string) => waitFor(() => openOf(name));

describe("DatabaseChooser (003 contracts/ui-databases.md §1)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset();
  });

  // 003 US1-1
  it("welcomes a first run with the two page actions as large buttons", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [], selectedPath: null }),
    );
    renderChooser();

    expect(
      await screen.findByText(
        "HoploDex keeps your collection in an encrypted database file that only your passphrase opens.",
      ),
    ).toBeInTheDocument();
    const create = screen.getByRole("button", { name: "Create a new database…" });
    const openOther = screen.getByRole("button", { name: "Open another database file…" });
    expect(create).toHaveClass("hd-chooser__action--large");
    expect(openOther).toHaveClass("hd-chooser__action--large");
    expect(screen.queryByRole("list", { name: "Recent databases" })).not.toBeInTheDocument();
  });

  it("selects the most recent database and focuses its Open…", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    renderChooser();

    const open = await findOpen("Main collection");
    await waitFor(() => expect(open).toHaveFocus());
    expect(open).toHaveTextContent("Open…");
    // The passphrase is typed in the native dialog, never in the page.
    expect(screen.queryByLabelText(/passphrase/i)).not.toBeInTheDocument();

    const list = screen.getByRole("list", { name: "Recent databases" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("Main collection");
    expect(rows[1]).toHaveTextContent("Shared collection");
    // The other row names its full folder for screen readers and in its tooltip.
    const other = within(rows[1]).getByRole("button", {
      name: "Shared collection, /mnt/nas/family",
    });
    expect(within(other).getByTitle("/mnt/nas/family")).toBeInTheDocument();
  });

  it("opens the selected database, whose passphrase the native dialog asks for", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    const session = renderChooser();

    await user.click(await findOpen("Main collection"));

    expect(session.openDatabase).toHaveBeenCalledExactlyOnceWith(main.path);
  });

  it("opens with Enter on the focused Open… (One Enter rule)", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    const session = renderChooser();

    await waitFor(async () => expect(await findOpen("Main collection")).toHaveFocus());
    await user.keyboard("{Enter}");

    expect(session.openDatabase).toHaveBeenCalledExactlyOnceWith(main.path);
  });

  it("goes back to Open… with nothing said when the passphrase dialog is canceled", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    renderChooser({
      openDatabase: vi.fn().mockRejectedValue(
        new CommandFailure({
          code: "PASSPHRASE_CANCELED",
          message: "No passphrase was entered.",
        }),
      ),
    });

    await user.click(await findOpen("Main collection"));

    await waitFor(() => expect(openOf("Main collection")).toHaveTextContent("Open…"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await waitFor(() => expect(openOf("Main collection")).toHaveFocus());
  });

  it("selecting another row asks for that database's passphrase", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    renderChooser();

    await user.click(
      await screen.findByRole("button", { name: "Shared collection, /mnt/nas/family" }),
    );

    const open = openOf("Shared collection");
    await waitFor(() => expect(open).toHaveFocus());
    expect(selectedRow("Main collection")).toBeNull();
  });

  // 003 US1-6
  it("says a wrong passphrase didn't open it once the dialog is canceled, and Open… stays for another try (003 FR-006)", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    const session = renderChooser({
      openDatabase: vi.fn().mockRejectedValue(
        new CommandFailure({
          code: "PASSPHRASE_INCORRECT",
          message:
            "The passphrase is incorrect, or this file is not a HoploDex database or is damaged.",
        }),
      ),
    });

    await user.click(await findOpen("Main collection"));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "That passphrase didn't open “Main collection”. Either the passphrase is wrong, or the file isn't a HoploDex database or is damaged.",
    );
    expect(session.openDatabase).toHaveBeenCalledTimes(1);
    expect(openOf("Main collection")).toBeEnabled();
  });

  it("shows the opening state at once, before the open returns (003 SC-003)", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    let finish: () => void = () => {};
    renderChooser({
      openDatabase: vi.fn(() => new Promise<void>((resolve) => (finish = resolve))),
    });

    await user.click(await findOpen("Main collection"));

    const opening = screen.getByRole("button", { name: "Opening…" });
    expect(opening).toHaveAttribute("aria-busy", "true");
    expect(opening).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Shared collection, /mnt/nas/family" }),
    ).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("Opening “Main collection”…");

    finish();
    await waitFor(() => expect(screen.getByRole("status")).not.toHaveTextContent("Opening"));
  });

  it("shows no collection data", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    renderChooser();

    await findOpen("Main collection");
    expect(screen.queryByRole("navigation", { name: "Sections" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Open a database" })).toBeInTheDocument();
  });

  it("opens the create dialog with the suggested location", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(chooserState());
    renderChooser();

    await user.click(await screen.findByRole("button", { name: "Create a new database…" }));

    const dialog = screen.getByRole("dialog", { name: "Create a database" });
    expect(within(dialog).getByLabelText("Folder")).toHaveValue("/home/sam/Documents/HoploDex");
  });
});

describe("DatabaseChooser (003 US2)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(chooserState());
    vi.mocked(databasesService.removeRecentDatabase)
      .mockReset()
      .mockResolvedValue({ removed: true });
    vi.mocked(databasesService.locateDatabase).mockReset();
    vi.mocked(databasesService.chooseDatabaseFile).mockReset();
  });

  function failing(code: string, details?: Record<string, unknown>) {
    return vi
      .fn()
      .mockRejectedValue(new CommandFailure({ code, message: `backend ${code}`, details }));
  }

  async function openMain(user: ReturnType<typeof userEvent.setup>) {
    await user.click(await findOpen("Main collection"));
  }

  // 042 FR-014
  it("offers to move a linked copy that belongs to another computer here", async () => {
    const user = userEvent.setup();
    renderChooser({ openDatabase: failing("DATABASE_LINKED_ELSEWHERE") });
    await openMain(user);

    expect(await screen.findByRole("button", { name: "Move this copy here…" })).toBeInTheDocument();
  });

  // 003 US2-3
  it("lists the recent databases, most recent first, with their folders", async () => {
    renderChooser();

    const list = await screen.findByRole("list", { name: "Recent databases" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map((row) => row.querySelector(".hd-db-row__name")?.textContent)).toEqual([
      "Main collection",
      "Shared collection",
    ]);
    expect(within(rows[0]).getByTitle("/home/sam/Documents/HoploDex")).toBeInTheDocument();
    expect(within(rows[1]).getByTitle("/mnt/nas/family")).toBeInTheDocument();
  });

  // 003 US2-4, US6-1
  it("selects the database just closed", async () => {
    renderChooser({}, shared.path);

    expect(await findOpen("Shared collection")).toBeInTheDocument();
    expect(selectedRow("Main collection")).toBeNull();
  });

  it("dims a database whose file is missing and offers Locate… and Remove from list", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [main, { ...shared, available: false }] }),
    );
    renderChooser();

    const list = await screen.findByRole("list", { name: "Recent databases" });
    const row = within(list).getAllByRole("listitem")[1];
    expect(row).toHaveClass("hd-db-row--unavailable");
    expect(row).toHaveTextContent("Not found at this location");
    expect(within(row).getByRole("button", { name: "Locate…" })).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Remove from list" })).toBeInTheDocument();
    expect(within(row).queryByLabelText(/Passphrase/)).not.toBeInTheDocument();
  });

  // 011 US1-8, 011 FR-004: inside a Flatpak, a folder out of reach isn't "not found".
  it("says this copy of HoploDex can't reach a database's folder, with the fix, instead of 'not found'", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({
        recent: [main, { ...shared, available: false, unavailableReason: "outOfReach" }],
      }),
    );
    renderChooser();

    const list = await screen.findByRole("list", { name: "Recent databases" });
    const row = within(list).getAllByRole("listitem")[1];
    expect(row).toHaveClass("hd-db-row--unavailable");
    expect(row).toHaveTextContent("This copy of HoploDex can't reach this database's folder.");
    expect(row).toHaveTextContent(
      "give HoploDex access to /mnt/nas/family by running: flatpak override --user --filesystem=/mnt/nas/family io.github.exodious.HoploDex and then restarting HoploDex.",
    );
    expect(row).not.toHaveTextContent("Not found at this location");
    expect(within(row).getByRole("button", { name: "Locate…" })).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Remove from list" })).toBeInTheDocument();
    expect(within(row).queryByLabelText(/Passphrase/)).not.toBeInTheDocument();
  });

  // 011 US1-8, 011 FR-004, contracts/tauri-commands.md "Commands that check reach": the
  // open-failure line shows the backend's message (its `default` case).
  it("shows an open refused as out of reach in the open-failure line, and Open… stays", async () => {
    const user = userEvent.setup();
    const message =
      "This copy of HoploDex is a Flatpak, and it can only reach the HoploDex folder in your Documents folder (/home/sam/Documents/HoploDex) and removable drives, so it can't use /home/sam/Documents/HoploDex/Main collection.hoplodex. Move the file into /home/sam/Documents/HoploDex or onto a removable drive, or give HoploDex access to /home/sam/Documents/HoploDex by running: flatpak override --user --filesystem=/home/sam/Documents/HoploDex io.github.exodious.HoploDex and then restarting HoploDex.";
    renderChooser({
      openDatabase: vi.fn().mockRejectedValue(
        new CommandFailure({
          code: "LOCATION_OUT_OF_REACH",
          message,
          details: {
            path: main.path,
            folder: "/home/sam/Documents/HoploDex",
            grants: ["/home/sam/Documents/HoploDex", "/media", "/run/media"],
          },
        }),
      ),
    });

    await openMain(user);

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(openOf("Main collection")).toBeEnabled();
  });

  it("locating a missing database points its entry at the file found and selects it", async () => {
    const user = userEvent.setup();
    const found = "/media/usb/Shared collection.hoplodex";
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [main, { ...shared, available: false }] }),
    );
    vi.mocked(databasesService.chooseDatabaseFile).mockResolvedValue({ token: "t1", path: found });
    vi.mocked(databasesService.locateDatabase).mockResolvedValue({ ...shared, path: found });
    renderChooser();

    await user.click(await screen.findByRole("button", { name: "Locate…" }));

    expect(databasesService.locateDatabase).toHaveBeenCalledWith(shared.path, found);
    const field = await findOpen("Shared collection");
    await waitFor(() => expect(field).toHaveFocus());
    expect(screen.queryByText("Not found at this location")).not.toBeInTheDocument();
  });

  // 011 T098, 011 US1-8, 011 FR-004: a Locate the backend refuses (the file chosen is out of
  // reach) says so in the row's line, not as an unhandled rejection, and leaves the row as it was.
  it("shows a refused Locate's message in the row and leaves the entry where it was", async () => {
    const user = userEvent.setup();
    const found = "/srv/guns/Shared collection.hoplodex";
    const message =
      "This copy of HoploDex is a Flatpak, and it can only reach the HoploDex folder in your Documents folder (/home/sam/Documents/HoploDex) and removable drives, so it can't use /srv/guns/Shared collection.hoplodex. Move the file into /home/sam/Documents/HoploDex or onto a removable drive, or give HoploDex access to /srv/guns by running: flatpak override --user --filesystem=/srv/guns io.github.exodious.HoploDex and then restarting HoploDex.";
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [main, { ...shared, available: false }] }),
    );
    vi.mocked(databasesService.chooseDatabaseFile).mockResolvedValue({ token: "t1", path: found });
    vi.mocked(databasesService.locateDatabase).mockRejectedValue(
      new CommandFailure({
        code: "LOCATION_OUT_OF_REACH",
        message,
        details: { path: found, folder: "/srv/guns", grants: ["/home/sam"] },
      }),
    );
    renderChooser();

    await user.click(await screen.findByRole("button", { name: "Locate…" }));

    const list = await screen.findByRole("list", { name: "Recent databases" });
    const row = within(list).getAllByRole("listitem")[1];
    expect(await within(row).findByText(message)).toBeInTheDocument();
    expect(row).toHaveClass("hd-db-row--unavailable");
    expect(within(row).getByRole("button", { name: "Locate…" })).toBeEnabled();
    expect(selectedRow("Shared collection")).toBeNull();
  });

  // 011 T098: the row is selected at the path the backend located, which may not be the one picked.
  it("selects the path the backend located, not the one that was picked", async () => {
    const user = userEvent.setup();
    const picked = "/media/usb/link/Shared collection.hoplodex";
    const located = "/media/usb/Shared collection.hoplodex";
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [main, { ...shared, available: false }] }),
    );
    vi.mocked(databasesService.chooseDatabaseFile).mockResolvedValue({ token: "t1", path: picked });
    vi.mocked(databasesService.locateDatabase).mockResolvedValue({ ...shared, path: located });
    renderChooser();

    await user.click(await screen.findByRole("button", { name: "Locate…" }));

    const field = await findOpen("Shared collection");
    await waitFor(() => expect(field).toHaveFocus());
    const row = field.closest("li")!;
    expect(row).toHaveAttribute("aria-current", "true");
    expect(row).toHaveTextContent("/media/usb");
    expect(row).not.toHaveTextContent("/link");
  });

  it("removing a missing database takes it off the list", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [main, { ...shared, available: false }] }),
    );
    renderChooser();

    await user.click(await screen.findByRole("button", { name: "Remove from list" }));

    expect(databasesService.removeRecentDatabase).toHaveBeenCalledWith(shared.path);
    await waitFor(() => expect(screen.queryByText("Shared collection")).not.toBeInTheDocument());
  });

  // 003 US2-5
  it("every row can be removed from the list, which leaves the file alone", async () => {
    const user = userEvent.setup();
    renderChooser();

    await user.click(
      await screen.findByRole("button", { name: "More actions for Shared collection" }),
    );
    const item = await screen.findByRole("menuitem", { name: /Remove from list/ });
    expect(item).toHaveTextContent("The database file is not deleted.");
    await user.click(item);

    expect(databasesService.removeRecentDatabase).toHaveBeenCalledWith(shared.path);
    await waitFor(() => expect(screen.queryByText("Shared collection")).not.toBeInTheDocument());
    expect(openOf("Main collection")).toBeInTheDocument();
  });

  it("opens another database file chosen with the native dialog (003 US2-2)", async () => {
    const user = userEvent.setup();
    const other = "/media/usb/Club armory.hoplodex";
    // The backend opens the chooser and keeps the answer.
    vi.mocked(databasesService.chooseDatabaseFile).mockResolvedValue({ token: "t1", path: other });
    const session = renderChooser();

    await user.click(await screen.findByRole("button", { name: "Open another database file…" }));

    expect(databasesService.chooseDatabaseFile).toHaveBeenCalledOnce();
    const field = await findOpen("Club armory");
    await waitFor(() => expect(field).toHaveFocus());
    // Nothing is known about a file this computer hasn't opened (003 FR-040).
    expect(screen.queryByText("Last opened here")).not.toBeInTheDocument();
    await user.click(field);
    expect(session.openDatabase).toHaveBeenCalledWith(other);
  });

  it("a canceled file dialog changes nothing", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.chooseDatabaseFile).mockResolvedValue(null);
    renderChooser();

    await user.click(await screen.findByRole("button", { name: "Open another database file…" }));

    await waitFor(() => expect(databasesService.chooseDatabaseFile).toHaveBeenCalled());
    expect(openOf("Main collection")).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Recent databases" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
  });

  it.each([
    [
      "DATABASE_IN_USE",
      "“Main collection” is open in another copy of HoploDex, on this computer or another one. Close it there first.",
    ],
    [
      "DATABASE_NEWER_VERSION",
      "“Main collection” was last used by a newer version of HoploDex, which upgraded it. Update HoploDex to open it. The file has not been changed. A backup saved before that upgrade opens in this version: look for one whose name ends in “before” and a version number, in the “HoploDex backups” folder next to the database, or the backup location you chose for it.",
    ],
    [
      "DATABASE_UNREADABLE",
      "HoploDex can't read “Main collection”: it doesn't have permission to open the file, or the drive or network holding it isn't available. The file has not been changed.",
    ],
    ["DATABASE_DAMAGED", "“Main collection” is damaged and can't be opened."],
    [
      "DISK_FULL",
      "The disk is full, so HoploDex couldn't open “Main collection”. Free some space on the drive that holds it, then try again. The file has not been changed.",
    ],
  ])("explains %s below Open…, which stays for another try", async (code, text) => {
    const user = userEvent.setup();
    renderChooser({ openDatabase: failing(code) });

    await openMain(user);

    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    expect(openOf("Main collection")).toBeEnabled();
  });

  it("says a database no longer at its location can be located or removed", async () => {
    const user = userEvent.setup();
    renderChooser({ openDatabase: failing("DATABASE_NOT_FOUND", { path: main.path }) });

    await openMain(user);

    expect(
      await screen.findByText("“Main collection” is no longer at this location."),
    ).toBeInTheDocument();
    const row = within(screen.getByRole("list", { name: "Recent databases" })).getAllByRole(
      "listitem",
    )[0];
    expect(within(row).getByRole("button", { name: "Locate…" })).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Remove from list" })).toBeInTheDocument();
  });

  const since = "2026-09-25T14:30:05Z";

  it("names the other computer and when, for a database open elsewhere (003 FR-032)", async () => {
    const user = userEvent.setup();
    renderChooser({
      openDatabase: failing("DATABASE_OPEN_ELSEWHERE", { machineName: "Workshop PC", since }),
    });

    await openMain(user);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      `“Main collection” is marked as open on Workshop PC since ${formatDateTime(since)}. It may still be open there, may not have been closed properly, or its latest changes may not have synced to this computer yet.`,
    );
    expect(within(alert).getByText("Workshop PC").tagName).toBe("STRONG");
    expect(within(alert).getByRole("button", { name: "Go back" })).toBeInTheDocument();
    expect(within(alert).getByRole("button", { name: "Take over…" })).toBeInTheDocument();
  });

  it("goes back to the passphrase from the open-elsewhere message", async () => {
    const user = userEvent.setup();
    renderChooser({
      openDatabase: failing("DATABASE_OPEN_ELSEWHERE", { machineName: "Workshop PC", since }),
    });
    await openMain(user);

    await user.click(await screen.findByRole("button", { name: "Go back" }));

    const field = await findOpen("Main collection");
    await waitFor(() => expect(field).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Take over…" })).not.toBeInTheDocument();
  });

  // 003 FR-032: typing the passphrase again in the native dialog the take-over
  // shows is its confirmation, as the dialog says (amended 2026-11-04).
  it("takes over through the native dialog, showing the opening state meanwhile", async () => {
    const user = userEvent.setup();
    let finish: () => void = () => {};
    const openDatabase = vi
      .fn()
      .mockRejectedValueOnce(
        new CommandFailure({
          code: "DATABASE_OPEN_ELSEWHERE",
          message: "open elsewhere",
          details: { machineName: "Workshop PC", since },
        }),
      )
      .mockImplementationOnce(() => new Promise<void>((resolve) => (finish = resolve)));
    renderChooser({ openDatabase });
    await openMain(user);

    await user.click(await screen.findByRole("button", { name: "Take over…" }));

    expect(openDatabase).toHaveBeenLastCalledWith(main.path, { takeOver: true });
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    const opening = await screen.findByRole("button", { name: "Opening…" });
    expect(opening).toHaveAttribute("aria-busy", "true");
    expect(screen.getByRole("status")).toHaveTextContent("Opening “Main collection”…");
    finish();
    await waitFor(() => expect(screen.getByRole("status")).not.toHaveTextContent("Opening"));
  });

  it("a take-over whose dialog ends in a wrong passphrase is refused like any other", async () => {
    const user = userEvent.setup();
    const openDatabase = vi
      .fn()
      .mockRejectedValueOnce(
        new CommandFailure({
          code: "DATABASE_OPEN_ELSEWHERE",
          message: "open elsewhere",
          details: { machineName: "Workshop PC", since },
        }),
      )
      .mockRejectedValueOnce(new CommandFailure({ code: "PASSPHRASE_INCORRECT", message: "no" }));
    renderChooser({ openDatabase });
    await openMain(user);
    await user.click(await screen.findByRole("button", { name: "Take over…" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "That passphrase didn't open “Main collection”. Either the passphrase is wrong, or the file isn't a HoploDex database or is damaged.",
    );
    expect(openOf("Main collection")).toBeEnabled();
  });

  it("canceling the take-over's dialog leaves the choice open", async () => {
    const user = userEvent.setup();
    const openDatabase = vi
      .fn()
      .mockRejectedValueOnce(
        new CommandFailure({
          code: "DATABASE_OPEN_ELSEWHERE",
          message: "open elsewhere",
          details: { machineName: "Workshop PC", since },
        }),
      )
      .mockRejectedValueOnce(
        new CommandFailure({ code: "PASSPHRASE_CANCELED", message: "No passphrase was entered." }),
      );
    renderChooser({ openDatabase });
    await openMain(user);

    await user.click(await screen.findByRole("button", { name: "Take over…" }));

    expect(openDatabase).toHaveBeenCalledTimes(2);
    expect(await screen.findByRole("button", { name: "Take over…" })).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("is marked as open on Workshop PC");
  });

  it.each([
    [
      { kind: "changesNotSent", databasePath: main.path } as const,
      "“Main collection” was closed, but some changes were not sent to the exchange folder. They are kept.",
    ],
    [
      { kind: "takenOver", databasePath: main.path } as const,
      "“Main collection” was taken over on another computer, so HoploDex stopped saving to it here and closed it.",
    ],
    [
      { kind: "rebuildFailed", databasePath: main.path, diskNearlyFull: true } as const,
      "“Main collection” was closed, but deleted items couldn't be cleared from its file because the disk is nearly full. HoploDex will try again at the next close.",
    ],
    [
      { kind: "backupFailed", databasePath: main.path, reason: "databaseUnreachable" } as const,
      "“Main collection” was not backed up: its file could not be reached. Its changes will be backed up at the next close.",
    ],
    [
      { kind: "backupFailed", databasePath: main.path, reason: "insufficientSpace" } as const,
      "“Main collection” was not backed up: there isn't enough free space on the drive that holds the backups. Free some space on it, or change the backup location. Its changes will be backed up at the next close.",
    ],
    [
      { kind: "closed", databasePath: main.path, reason: "lockedByUser" } as const,
      "HoploDex locked “Main collection”.",
    ],
  ])("shows the %o notice until dismissed", async (notice, text) => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ notices: [notice] }),
    );
    renderChooser();

    expect(await screen.findByText(text)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(text)).not.toBeInTheDocument();
  });

  it("013 US3-1, US3-2, FR-021: tells a user about the log and turns it off", async () => {
    const user = userEvent.setup();
    vi.mocked(setTroubleshootingLog).mockResolvedValue({
      state: "off",
      path: null,
      exists: false,
      failed: false,
    });
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ notices: [{ kind: "troubleshootingLog" }] }),
    );
    renderChooser();

    expect(
      await screen.findByText(
        "While HoploDex is before version 1.0, it keeps a troubleshooting log on this computer, up to 4 MiB and for up to 14 days. It is designed to leave out your records, file names, passphrases and how many items you have. Nothing is sent anywhere, and you can read it before you share it. You can turn it off in About.",
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Turn off" }));

    expect(setTroubleshootingLog).toHaveBeenCalledWith("off");
    expect(
      await screen.findByText("The troubleshooting log is off, and its files are deleted."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Turn off" })).toBeNull();
  });

  it("says nothing about an ordinary close", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ notices: [{ kind: "closed", databasePath: main.path, reason: "closed" }] }),
    );
    renderChooser();

    await findOpen("Main collection");
    expect(screen.queryByRole("button", { name: "Dismiss" })).not.toBeInTheDocument();
  });
});

describe("DatabaseChooser (003 US3)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(chooserState());
    vi.mocked(databasesService.listBackups).mockReset().mockResolvedValue({
      folder: "/home/sam/Documents/HoploDex/HoploDex backups",
      available: true,
      backups: [],
    });
    vi.mocked(databasesService.onRestoreProgress)
      .mockReset()
      .mockReturnValue(() => {});
  });

  async function openFailing(failure: CommandFailure) {
    const user = userEvent.setup();
    renderChooser({ openDatabase: vi.fn().mockRejectedValue(failure) });
    await user.click(await findOpen("Main collection"));
    return user;
  }

  it("offers restoring a damaged database when it has backups (003 US3-6)", async () => {
    const user = await openFailing(
      new CommandFailure({
        code: "DATABASE_DAMAGED",
        message: "This database is damaged and can't be opened.",
        details: { backupsAvailable: true },
      }),
    );

    expect(
      await screen.findByText("“Main collection” is damaged and can't be opened."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Restore from a backup…" }));

    expect(
      await screen.findByRole("dialog", { name: "Restore “Main collection” from a backup" }),
    ).toBeInTheDocument();
    expect(databasesService.listBackups).toHaveBeenCalledWith(null, main.path);
  });

  it("offers no restore for a damaged database without backups", async () => {
    await openFailing(
      new CommandFailure({
        code: "DATABASE_DAMAGED",
        message: "This database is damaged and can't be opened.",
        details: { backupsAvailable: false },
      }),
    );

    expect(
      await screen.findByText("“Main collection” is damaged and can't be opened."),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Restore from a backup…" }),
    ).not.toBeInTheDocument();
  });

  it("offers no more restore once a damaged one is restored and locked at once", async () => {
    const at = "2026-09-25T14:30:05";
    vi.mocked(databasesService.listBackups).mockResolvedValue({
      folder: "/home/sam/Documents/HoploDex/HoploDex backups",
      available: true,
      backups: [
        {
          path: "/home/sam/Documents/HoploDex/HoploDex backups/Main collection.hoplodex",
          fileName: "Main collection.hoplodex",
          madeAt: at,
          sizeBytes: 1000,
          beforeUpgradeTo: null,
        },
      ],
    });
    vi.mocked(databasesService.checkBackup).mockResolvedValue({ checkId: 7, upgradeTo: null });
    const locked =
      "The database opened, and HoploDex locked it at once because the screen locked meanwhile.";
    const user = userEvent.setup();
    renderChooser({
      openDatabase: vi.fn().mockRejectedValue(
        new CommandFailure({
          code: "DATABASE_DAMAGED",
          message: "This database is damaged and can't be opened.",
          details: { backupsAvailable: true },
        }),
      ),
      restoreBackup: vi
        .fn()
        .mockRejectedValue(new CommandFailure({ code: "DATABASE_CLOSED", message: locked })),
    });
    await user.click(await findOpen("Main collection"));
    await user.click(await screen.findByRole("button", { name: "Restore from a backup…" }));
    await user.click(await screen.findByRole("button", { name: "Restore…" }));
    const confirm = await screen.findByRole("alertdialog");
    await user.click(within(confirm).getByRole("button", { name: "Restore" }));

    expect(await screen.findByText(locked)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(
      screen.queryByRole("button", { name: "Restore from a backup…" }),
    ).not.toBeInTheDocument();
  });

  it("offers restoring when the passphrase didn't open a database that has backups", async () => {
    await openFailing(
      new CommandFailure({
        code: "PASSPHRASE_INCORRECT",
        message: "The passphrase is incorrect.",
        details: { backupsAvailable: true },
      }),
    );

    expect(
      await screen.findByText(/That passphrase didn't open “Main collection”\./),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Restore from a backup…" })).toBeInTheDocument();
  });

  it("opens the backup settings after the next open from a failed-backup notice", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({
        notices: [{ kind: "backupFailed", databasePath: main.path, reason: "locationUnavailable" }],
      }),
    );
    const session = renderChooser();

    expect(
      await screen.findByText(
        "“Main collection” was not backed up: the backup location is not available. Its changes will be backed up at the next close.",
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Change backup location…" }));

    expect(session.requestSettings).toHaveBeenCalledTimes(1);
    expect(
      screen.getByText("Its backup settings will open when you open “Main collection”."),
    ).toBeInTheDocument();
  });

  // 011 FR-004, data-model.md "Backup location availability"
  it("says when this copy of HoploDex can't reach the backup location, and offers a new one", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({
        notices: [{ kind: "backupFailed", databasePath: main.path, reason: "outOfReach" }],
      }),
    );
    const session = renderChooser();

    expect(
      await screen.findByText(
        "“Main collection” was not backed up: this copy of HoploDex (a Flatpak) can't reach the backup location. Its changes will be backed up at the next close.",
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Change backup location…" }));
    expect(session.requestSettings).toHaveBeenCalledTimes(1);
  });

  it("says when the last backup did not finish", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({
        notices: [{ kind: "backupFailed", databasePath: main.path, reason: "interrupted" }],
      }),
    );
    renderChooser();

    expect(
      await screen.findByText(
        "“Main collection” was not backed up: the backup was interrupted. Its changes will be backed up at the next close.",
      ),
    ).toBeInTheDocument();
  });
});

describe("DatabaseChooser (003 US5)", () => {
  const saved: RecentDatabase = { ...main, passphraseSaved: true };

  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset();
  });

  it("offers remembering the passphrase, off by default", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ keyringAvailable: true }),
    );
    renderChooser();

    const remember = await screen.findByRole("checkbox", { name: "Remember on this computer" });
    expect(remember).not.toBeChecked();
    expect(remember).toBeEnabled();
  });

  it("asks Open to remember the passphrase, which the native dialog explains (003 FR-017)", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ keyringAvailable: true }),
    );
    const session = renderChooser();

    const remember = await screen.findByRole("checkbox", { name: "Remember on this computer" });
    await user.click(remember);
    // Nothing asked in the page: the native dialog says what it gives away.
    expect(remember).toBeChecked();
    expect(screen.queryByRole("alertdialog")).toBeNull();

    await user.click(openOf("Main collection"));
    expect(session.openDatabase).toHaveBeenCalledWith(main.path, { rememberPassphrase: true });
  });

  it("opens a database whose passphrase is saved with Open alone", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [saved, shared], keyringAvailable: true }),
    );
    const session = renderChooser();

    const open = await screen.findByRole("button", { name: "Open" });
    await waitFor(() => expect(open).toHaveFocus());
    const rows = within(screen.getByRole("list", { name: "Recent databases" })).getAllByRole(
      "listitem",
    );
    expect(rows[0]).toHaveTextContent("Opens without a passphrase on this computer");
    expect(rows[1]).not.toHaveTextContent("Opens without a passphrase on this computer");
    expect(screen.queryByRole("button", { name: "Open…" })).not.toBeInTheDocument();
    expect(
      screen.queryByRole("checkbox", { name: "Remember on this computer" }),
    ).not.toBeInTheDocument();

    await user.click(open);
    expect(session.openDatabase).toHaveBeenCalledWith(saved.path, { useSavedPassphrase: true });
  });

  it("asks for the passphrase when the saved one no longer opens it (003 US5-5)", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [saved, shared], keyringAvailable: true }),
    );
    const session = renderChooser({
      openDatabase: vi
        .fn()
        .mockRejectedValueOnce(
          new CommandFailure({
            code: "PASSPHRASE_INCORRECT",
            message: "The passphrase is incorrect.",
            details: { savedPassphraseFailed: true },
          }),
        )
        .mockResolvedValue(undefined),
    });

    await user.click(await screen.findByRole("button", { name: "Open" }));

    await waitFor(() => expect(openOf("Main collection")).toHaveTextContent("Open…"));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "The saved passphrase no longer opens “Main collection”. Choose Open… to enter its passphrase; the saved copy will be updated.",
    );
    await waitFor(() => expect(openOf("Main collection")).toHaveFocus());
    await user.click(openOf("Main collection"));
    expect(session.openDatabase).toHaveBeenLastCalledWith(saved.path);
  });

  // 003 US5-4
  it("disables remembering on a computer with no keyring (003 FR-019)", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ keyringAvailable: false }),
    );
    renderChooser();

    const remember = await screen.findByRole("checkbox", { name: "Remember on this computer" });
    expect(remember).toBeDisabled();
    expect(
      screen.getByText("Not available: this computer has no keyring service."),
    ).toBeInTheDocument();
  });
});

// 003 US6-1, US6-4a, US6-5 and US6-8: the notice a lock leaves in the chooser (the "lockedByUser" notice, for Ctrl+L, is checked above).
describe("DatabaseChooser after a lock (003 US6, contracts/ui-databases.md §1, §3, §14)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(chooserState());
    vi.mocked(databasesService.onChooserNotices)
      .mockReset()
      .mockReturnValue(() => {});
  });

  it.each([
    [
      { kind: "closed", databasePath: main.path, reason: "sleep" } as const,
      "HoploDex locked “Main collection”.",
    ],
    [
      { kind: "closed", databasePath: main.path, reason: "screenLocked" } as const,
      "HoploDex locked “Main collection”.",
    ],
    [
      { kind: "closed", databasePath: main.path, reason: "idle", idleMinutes: 10 } as const,
      "HoploDex locked “Main collection” after 10 minutes without use.",
    ],
    [
      { kind: "operationStopped", databasePath: main.path, operation: "passphraseChange" } as const,
      "The computer went to sleep while the passphrase change was running, so it was stopped. “Main collection” is as it was before it started.",
    ],
    [
      { kind: "operationStopped", databasePath: main.path, operation: "backup" } as const,
      "The computer went to sleep while a backup was running, so it was stopped. “Main collection” is as it was before it started.",
    ],
    [
      {
        kind: "operationStopped",
        databasePath: main.path,
        operation: "import",
        importedCount: 12,
      } as const,
      "The computer went to sleep while an import was running, so it was stopped. 12 rows were imported before it stopped. You can import the file again; rows already imported will be found as matches.",
    ],
    [
      {
        kind: "operationStopped",
        databasePath: main.path,
        operation: "import",
        importedCount: 1,
        undecidedCount: 3,
      } as const,
      "The computer went to sleep while an import was running, so it was stopped. 1 row was imported before it stopped, and 3 matching rows weren't decided. Import the file again to decide them; rows already imported will be found as matches.",
    ],
    [
      {
        kind: "operationStopped",
        databasePath: main.path,
        operation: "import",
        importedCount: 3,
        undecidedCount: 1,
        unmountedCount: 2,
      } as const,
      "The computer went to sleep while an import was running, so it was stopped. 3 rows were imported before it stopped, and 1 matching row wasn't decided. Import the file again to decide them; rows already imported will be found as matches. 2 mounted-on cells couldn't be applied, so those rows were imported unmounted; import the file again to see why.",
    ],
    [
      { kind: "operationStopped", databasePath: main.path, operation: "checkImport" } as const,
      "The check of an import was stopped. Nothing was imported, and “Main collection” is unchanged.",
    ],
    [
      {
        kind: "operationStopped",
        databasePath: main.path,
        operation: "deleteBackups",
        deletedCount: 2,
      } as const,
      "The computer went to sleep while the backups of “Main collection” were being deleted, so it was stopped. 2 were deleted; the rest are still there. You can delete them in its Database settings.",
    ],
    [
      {
        kind: "operationStopped",
        databasePath: main.path,
        operation: "moveBackups",
        leftBehindCount: 2,
        folder: "/home/sam/Documents/HoploDex/HoploDex backups",
      } as const,
      "The computer went to sleep while the backups of “Main collection” were being moved, so it was stopped. 2 are still in /home/sam/Documents/HoploDex/HoploDex backups, and HoploDex no longer manages them there. The new backup location is kept.",
    ],
    [
      {
        kind: "backupsLeftBehind",
        databasePath: main.path,
        folder: "/home/sam/Documents/HoploDex/HoploDex backups",
        count: 1,
      } as const,
      "The backups of “Main collection” were not all moved. 1 is still in /home/sam/Documents/HoploDex/HoploDex backups, and HoploDex no longer manages it there.",
    ],
    [
      { kind: "pendingChangesLost", databasePath: main.path } as const,
      "Unsaved changes could not be kept when “Main collection” locked.",
    ],
  ])("says %o", async (notice, text) => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ notices: [notice] }),
    );
    renderChooser();

    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("adds notices that come after it shows, such as what a sleep stopped", async () => {
    let noticesCame = () => {};
    vi.mocked(databasesService.onChooserNotices).mockImplementation((handler) => {
      noticesCame = handler;
      return () => {};
    });
    vi.mocked(databasesService.getChooserState)
      .mockResolvedValueOnce(
        chooserState({ notices: [{ kind: "closed", databasePath: main.path, reason: "sleep" }] }),
      )
      .mockResolvedValueOnce(
        chooserState({
          notices: [{ kind: "operationStopped", databasePath: main.path, operation: "export" }],
        }),
      );
    renderChooser(undefined, main.path);
    await screen.findByText("HoploDex locked “Main collection”.");

    noticesCame();

    expect(
      await screen.findByText(
        "The computer went to sleep while an export was running, so it was stopped. “Main collection” is as it was before it started.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("HoploDex locked “Main collection”.")).toBeInTheDocument();
  });

  it("lists a sentence once when one read holds it twice, the first read and later ones", async () => {
    let noticesCame = () => {};
    vi.mocked(databasesService.onChooserNotices).mockImplementation((handler) => {
      noticesCame = handler;
      return () => {};
    });
    const locked = { kind: "closed", databasePath: main.path, reason: "screenLocked" } as const;
    const stopped = {
      kind: "operationStopped",
      databasePath: main.path,
      operation: "export",
    } as const;
    vi.mocked(databasesService.getChooserState)
      .mockResolvedValueOnce(chooserState({ notices: [locked, locked] }))
      .mockResolvedValueOnce(chooserState({ notices: [stopped, stopped] }));
    renderChooser(undefined, main.path);
    await screen.findByRole("button", { name: "Shared collection, /mnt/nas/family" });
    expect(screen.getAllByText("HoploDex locked “Main collection”.")).toHaveLength(1);

    await act(async () => noticesCame());

    expect(screen.getAllByText(/while an export was running/)).toHaveLength(1);
  });

  it("lists a sentence for each of two databases of one name in different folders", async () => {
    const twin = recent("Main collection", "/mnt/nas/family", "2026-09-20T10:00:00Z");
    const locked = (databasePath: string) =>
      ({ kind: "closed", databasePath, reason: "screenLocked" }) as const;
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({
        recent: [main, twin],
        notices: [locked(main.path), locked(twin.path), locked(twin.path)],
      }),
    );
    renderChooser(undefined, main.path);

    await waitFor(() =>
      expect(screen.getAllByText("HoploDex locked “Main collection”.")).toHaveLength(2),
    );
  });

  // 003 US6-1: the chooser shows the locked database selected, its passphrase prompt open.
  it("selects the locked database with its passphrase field focused", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ notices: [{ kind: "closed", databasePath: shared.path, reason: "idle" }] }),
    );
    renderChooser(undefined, shared.path);

    const field = await findOpen("Shared collection");
    await waitFor(() => expect(field).toHaveFocus());
  });

  it("focuses Open after a lock when the passphrase is saved", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [main, { ...shared, passphraseSaved: true }] }),
    );
    renderChooser(undefined, shared.path);

    const open = await screen.findByRole("button", { name: "Open" });
    await waitFor(() => expect(open).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Open…" })).not.toBeInTheDocument();
  });
});

describe("What the chooser knows about the selected database (003 FR-040)", () => {
  /** A moment `days` ago, at 09:12 local time. */
  function daysAgo(days: number, hours = 9, minutes = 12): Date {
    const now = new Date();
    return new Date(now.getFullYear(), now.getMonth(), now.getDate() - days, hours, minutes);
  }

  /** As the backend names backups: local time, without a zone. */
  function local(date: Date): string {
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(
      date.getHours(),
    )}:${pad(date.getMinutes())}:00`;
  }

  function fact(label: string): HTMLElement {
    const term = screen.getByText(label, { selector: "dt" });
    return term.nextElementSibling as HTMLElement;
  }

  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset();
  });

  // 003 FR-040
  it("shows the selected database's last open here and its backups, and no other row's", async () => {
    const opened = daysAgo(0);
    const latest = daysAgo(1, 17, 40);
    const oldest = daysAgo(15, 20, 45);
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({
        recent: [
          {
            ...main,
            lastOpenedAt: opened.toISOString(),
            backups: { count: 5, latestMadeAt: local(latest), oldestMadeAt: local(oldest) },
          },
          { ...shared, backups: { count: 2, latestMadeAt: local(latest), oldestMadeAt: null } },
        ],
      }),
    );
    renderChooser();

    await findOpen("Main collection");
    expect(fact("Last opened here")).toHaveTextContent(formatRecentMoment(opened.toISOString()));
    expect(fact("Last opened here")).toHaveTextContent(/^Today at /);
    const backup = fact("Last backup");
    expect(backup).toHaveTextContent(/^Yesterday at /);
    expect(backup).toHaveTextContent(
      new RegExp(`5 kept, the oldest from ${formatRecentDay(local(oldest))}$`),
    );
    expect(screen.getAllByText("Last opened here")).toHaveLength(1);
    expect(screen.queryByText(/after it was last closed here/)).not.toBeInTheDocument();
  });

  it("says Never for a database that has not been opened here (037 FR-012)", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [{ ...main, lastOpenedAt: undefined }] }),
    );
    renderChooser();

    await findOpen("Main collection");
    expect(fact("Last opened here")).toHaveTextContent(/^Never$/);
  });

  it("says when the file changed after it was last closed here", async () => {
    const changed = daysAgo(2, 16, 20);
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [{ ...main, changedSinceLeftAt: changed.toISOString() }] }),
    );
    renderChooser();

    await findOpen("Main collection");
    expect(fact("Last opened here")).toHaveTextContent(
      `Changed on ${formatRecentDay(changed.toISOString())}, after it was last closed here.`,
    );
  });

  it("says a change made today without a date", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [{ ...main, changedSinceLeftAt: daysAgo(0).toISOString() }] }),
    );
    renderChooser();

    expect(
      await screen.findByText("Changed today, after it was last closed here."),
    ).toBeInTheDocument();
  });

  // 003 FR-040
  it("says there are no backups, or one, without an oldest", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({
        recent: [
          { ...main, backups: { count: 0, latestMadeAt: null, oldestMadeAt: null } },
          {
            ...shared,
            backups: { count: 1, latestMadeAt: local(daysAgo(3)), oldestMadeAt: local(daysAgo(3)) },
          },
        ],
      }),
    );
    renderChooser();

    await findOpen("Main collection");
    expect(fact("Last backup")).toHaveTextContent(/^None$/);

    await user.click(screen.getByRole("button", { name: "Shared collection, /mnt/nas/family" }));

    await findOpen("Shared collection");
    expect(fact("Last backup")).toHaveTextContent(/1 kept$/);
    expect(fact("Last backup")).not.toHaveTextContent("oldest");
  });

  it("leaves out the backups when their folder can't be read", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [{ ...main, backups: null }] }),
    );
    renderChooser();

    await findOpen("Main collection");
    expect(screen.getByText("Last opened here")).toBeInTheDocument();
    expect(screen.queryByText("Last backup")).not.toBeInTheDocument();
  });

  it("shows the details above Open when the passphrase is saved", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [{ ...main, passphraseSaved: true }], keyringAvailable: true }),
    );
    renderChooser();

    const open = await screen.findByRole("button", { name: "Open" });
    const details = screen.getByText("Last opened here").closest("dl") as HTMLElement;
    expect(details.compareDocumentPosition(open) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

// 009 contracts/ui.md §1-§4 and §8. The chooser asks the question and shows
// the progress; the session (`SessionState.upgradeDatabase`, like
// `openDatabase`) sends `upgrade_database` and, once it answers, opens the
// database. Canceling is `databasesService.cancelUpgrade`, which needs no
// session.
describe("DatabaseChooser and an upgrade (009 US3)", () => {
  const BACKUPS = "/home/sam/Documents/HoploDex/HoploDex backups";
  const WAITING = { awaitingId: 7, version: "0.2.0", backupFolder: BACKUPS };
  const QUESTION = "Upgrade “Main collection” for HoploDex 0.2.0?";

  let sendProgress: (progress: UpgradeProgress) => void = () => {};

  function upgradeNeeded() {
    return new CommandFailure({
      code: "UPGRADE_NEEDED",
      message: "The database needs to be upgraded.",
      details: WAITING,
    });
  }

  function refusal(code: string, details: Record<string, unknown>) {
    return new CommandFailure({ code, message: `backend ${code}`, details });
  }

  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(chooserState());
    vi.mocked(databasesService.cancelUpgrade).mockReset().mockResolvedValue(null);
    vi.mocked(databasesService.onUpgradeProgress)
      .mockReset()
      .mockImplementation((handler) => {
        sendProgress = handler;
        return () => {};
      });
    vi.mocked(databasesService.chooseDatabaseFile).mockReset();
  });

  /** Opens "Main collection" with a database that waits for its upgrade. */
  async function openUpgrading(session: Partial<SessionState> = {}) {
    const user = userEvent.setup();
    const value = renderChooser({
      openDatabase: vi.fn().mockRejectedValue(upgradeNeeded()),
      ...session,
    });
    await user.click(await findOpen("Main collection"));
    return { user, session: value };
  }

  async function question() {
    return screen.findByRole("alertdialog", { name: QUESTION });
  }

  async function pressUpgrade(user: ReturnType<typeof userEvent.setup>) {
    await user.click(within(await question()).getByRole("button", { name: "Upgrade" }));
  }

  /** Opens it and chooses Upgrade, whose request `upgradeDatabase` answers. */
  async function upgradeRefusedWith(failure: CommandFailure) {
    const upgradeDatabase = vi.fn().mockRejectedValueOnce(failure);
    const opened = await openUpgrading({ upgradeDatabase });
    await pressUpgrade(opened.user);
    return { ...opened, upgradeDatabase };
  }

  // 009 FR-010
  it("asks before upgrading, in the words of the contract, with Upgrade focused", async () => {
    const { session } = await openUpgrading();

    const asked = await question();
    expect(asked).toHaveTextContent(
      "“Main collection” was made by an earlier version of HoploDex. To open it, this version needs to upgrade it.",
    );
    expect(asked).toHaveTextContent(
      `First, HoploDex saves a backup of it as it is now, in ${BACKUPS}.`,
    );
    expect(asked).toHaveTextContent(
      "After the upgrade, earlier versions of HoploDex can open that backup, but not “Main collection” itself.",
    );
    const upgrade = within(asked).getByRole("button", { name: "Upgrade" });
    expect(upgrade).toHaveClass("hd-button--primary");
    await waitFor(() => expect(upgrade).toHaveFocus());
    expect(within(asked).getByRole("button", { name: "Cancel" })).toBeInTheDocument();
    expect(session.openDatabase).toHaveBeenCalledTimes(1);
    expect(databasesService.cancelUpgrade).not.toHaveBeenCalled();
  });

  it("keeps the row busy while the question is up", async () => {
    await openUpgrading();
    await question();

    // The question is modal, so the page behind it is hidden from the tree.
    const busy = screen.getByRole("button", { name: "Opening…", hidden: true });
    expect(busy).toHaveAttribute("aria-busy", "true");
    expect(openOf("Main collection")).toBeDisabled();
  });

  // Issue #44: Enter on the focused Upgrade presses it.
  it("upgrades when Enter is pressed", async () => {
    const { user, session } = await openUpgrading();
    const upgrade = within(await question()).getByRole("button", { name: "Upgrade" });
    await waitFor(() => expect(upgrade).toHaveFocus());

    await user.keyboard("{Enter}");

    expect(session.upgradeDatabase).toHaveBeenCalledExactlyOnceWith(7);
    expect(databasesService.cancelUpgrade).not.toHaveBeenCalled();
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog", { name: QUESTION })).not.toBeInTheDocument(),
    );
  });

  it("resumes the upgrade question after a take-over of a database open elsewhere", async () => {
    const user = userEvent.setup();
    const openDatabase = vi
      .fn()
      .mockRejectedValueOnce(
        refusal("DATABASE_OPEN_ELSEWHERE", {
          machineName: "Workshop PC",
          since: "2026-09-25T14:30:05Z",
        }),
      )
      .mockRejectedValueOnce(upgradeNeeded());
    const session = renderChooser({ openDatabase });
    await user.click(await findOpen("Main collection"));
    await user.click(await screen.findByRole("button", { name: "Take over…" }));

    expect(openDatabase).toHaveBeenLastCalledWith(main.path, { takeOver: true });
    await pressUpgrade(user);
    expect(session.upgradeDatabase).toHaveBeenCalledExactlyOnceWith(7);
  });

  // 009 FR-010: nothing was written, so canceling leaves no trace.
  it.each([
    [
      "Cancel",
      async (user: ReturnType<typeof userEvent.setup>) =>
        user.click(within(await question()).getByRole("button", { name: "Cancel" })),
    ],
    ["Escape", async (user: ReturnType<typeof userEvent.setup>) => user.keyboard("{Escape}")],
    [
      "a sleep or screen lock",
      async () => {
        // Subscribed once the effects have run.
        await act(async () => {});
        await act(async () => events.send(CLEAR_PASSPHRASE_FIELDS));
      },
    ],
  ])("closes the question as Cancel on %s, with no message", async (_how, close) => {
    const { user, session } = await openUpgrading();
    await question();

    await close(user);

    await waitFor(() =>
      expect(screen.queryByRole("alertdialog", { name: QUESTION })).not.toBeInTheDocument(),
    );
    expect(databasesService.cancelUpgrade).toHaveBeenCalledExactlyOnceWith(7);
    expect(session.upgradeDatabase).not.toHaveBeenCalled();
    // Back to the chooser with the row selected, ready for another try.
    expect(openOf("Main collection")).toBeEnabled();
    expect(openOf("Main collection")).toHaveTextContent("Open…");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  // 009 FR-010 (amended 2026-12-20): input to the window keeps the question.
  it("reports input while the question is up, and not once it is closed", async () => {
    const { user } = await openUpgrading();
    const asked = await question();
    vi.mocked(sessionService.noteActivity).mockClear();

    await user.keyboard("{Shift}");
    expect(sessionService.noteActivity).toHaveBeenCalled();

    await user.click(within(asked).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    vi.mocked(sessionService.noteActivity).mockClear();
    await user.keyboard("{Shift}");
    expect(sessionService.noteActivity).not.toHaveBeenCalled();
  });

  // 009 FR-010: the backend dropped the database just before Upgrade reached it.
  it("closes quietly when Upgrade arrives after the question was dismissed", async () => {
    const { upgradeDatabase } = await upgradeRefusedWith(refusal("DATABASE_CLOSED", {}));

    expect(upgradeDatabase).toHaveBeenCalledExactlyOnceWith(7);
    await waitFor(() => expect(openOf("Main collection")).toBeEnabled());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  // 009 FR-010
  it("closes the question with no message when the backend dismisses it", async () => {
    await openUpgrading();
    await question();

    act(() => events.send(CLEAR_PASSPHRASE_FIELDS));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(openOf("Main collection")).toBeEnabled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  // 009 FR-016
  it("shows the progress dialog once the backup's first progress says showNow", async () => {
    const upgradeDatabase = vi.fn(() => new Promise<void>(() => {}));
    const { user } = await openUpgrading({ upgradeDatabase });
    await pressUpgrade(user);
    expect(screen.queryByRole("dialog", { name: "Upgrading “Main collection”" })).toBeNull();

    act(() => sendProgress({ phase: "backingUp", processed: 0, total: 212, showNow: true }));

    const progress = await screen.findByRole("dialog", { name: "Upgrading “Main collection”" });
    expect(progress).toHaveTextContent("Saving a backup of “Main collection”…");
    expect(upgradeDatabase).toHaveBeenCalledExactlyOnceWith(7);
  });

  it("Cancel in the progress dialog stops the backup and returns to the chooser without a message", async () => {
    let stopped: (failure: CommandFailure) => void = () => {};
    const upgradeDatabase = vi.fn(
      () => new Promise<void>((_resolve, reject) => (stopped = reject)),
    );
    const { user } = await openUpgrading({ upgradeDatabase });
    await pressUpgrade(user);
    act(() => sendProgress({ phase: "backingUp", processed: 10, total: 100, showNow: true }));
    const progress = await screen.findByRole("dialog", { name: "Upgrading “Main collection”" });

    await user.click(within(progress).getByRole("button", { name: "Cancel" }));

    expect(databasesService.cancelUpgrade).toHaveBeenCalledExactlyOnceWith(7);
    expect(progress).toHaveTextContent("Stopping…");

    await act(async () => stopped(refusal("OPERATION_STOPPED", { operation: "upgrade" })));

    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Upgrading “Main collection”" }),
      ).not.toBeInTheDocument(),
    );
    expect(openOf("Main collection")).toBeEnabled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByText(/stopped/i)).not.toBeInTheDocument();
  });

  // 009 FR-015
  it("says in the row that the upgrade failed, that nothing changed, and where the backup is", async () => {
    const backupPath = `${BACKUPS}/Main collection 2026-10-17 101500 3fa2c9d1 before 0.2.0.hoplodex`;
    await upgradeRefusedWith(refusal("UPGRADE_FAILED", { backupPath, atBackupLocation: true }));

    const text = `HoploDex couldn't upgrade “Main collection”. It is as it was before, and hasn't been opened. The backup saved before the upgrade is ${backupPath}.`;
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    expect(openOf("Main collection")).toBeEnabled();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  // 009 FR-015
  it("adds where the backup is to the disk-full text when the upgrade ran out of room", async () => {
    const backupPath = `${BACKUPS}/Main collection 2026-10-17 101500 3fa2c9d1 before 0.2.0.hoplodex`;
    await upgradeRefusedWith(
      refusal("DISK_FULL", { path: main.path, backupPath, atBackupLocation: true }),
    );

    const text = `The disk is full, so HoploDex couldn't open “Main collection”. Free some space on the drive that holds it, then try again. The file has not been changed. The upgrade didn't happen; the backup made before it is at ${backupPath}.`;
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
  });

  it("uses the plain disk-full text when the full disk is not the upgrade's", async () => {
    await upgradeRefusedWith(refusal("DISK_FULL", { path: main.path }));

    expect(
      await screen.findByText(
        "The disk is full, so HoploDex couldn't open “Main collection”. Free some space on the drive that holds it, then try again. The file has not been changed.",
      ),
    ).toBeInTheDocument();
  });

  // 009 FR-018
  it("says where to look for the backup from before a newer version's upgrade", async () => {
    const user = userEvent.setup();
    renderChooser({
      openDatabase: vi
        .fn()
        .mockRejectedValue(refusal("DATABASE_NEWER_VERSION", { backupFolder: BACKUPS })),
    });

    await user.click(await findOpen("Main collection"));

    expect(
      await screen.findByText(
        `“Main collection” was last used by a newer version of HoploDex, which upgraded it. Update HoploDex to open it. The file has not been changed. A backup saved before that upgrade opens in this version: look for one whose name ends in “before” and a version number, in ${BACKUPS}.`,
      ),
    ).toBeInTheDocument();
  });

  // 009 FR-012
  describe("when the backup can't be saved at its location", () => {
    const needed = 420_000_000;
    const free = 100_000_000;

    it.each([
      [
        "missing",
        refusal("BACKUP_LOCATION_UNAVAILABLE", { path: BACKUPS, reason: "missing" }),
        BACKUPS,
        "the folder isn't there; it may be on a drive that isn't connected",
      ],
      [
        "notWritable",
        refusal("BACKUP_LOCATION_UNAVAILABLE", { path: BACKUPS, reason: "notWritable" }),
        BACKUPS,
        "HoploDex isn't allowed to save files there",
      ],
      [
        "INSUFFICIENT_SPACE",
        refusal("INSUFFICIENT_SPACE", {
          bytesNeeded: needed,
          bytesAvailable: free,
          path: BACKUPS,
        }),
        BACKUPS,
        `there isn't enough free space (it needs ${formatBytes(needed)}; ${formatBytes(free)} is free)`,
      ],
      [
        "UPGRADE_BACKUP_FAILED",
        refusal("UPGRADE_BACKUP_FAILED", { folder: BACKUPS }),
        BACKUPS,
        "saving it failed part way",
      ],
    ])("%s: offers a folder of the user's choosing", async (_name, failure, folder, reason) => {
      await upgradeRefusedWith(failure);

      const asked = await screen.findByRole("dialog", { name: "Save the backup somewhere else?" });
      expect(asked).toHaveTextContent(
        `HoploDex couldn't save the backup it makes before upgrading “Main collection” in ${folder}: ${reason}. You can save this one backup in a folder you choose instead, or cancel. “Main collection” isn't upgraded without a backup.`,
      );
      const choose = within(asked).getByRole("button", { name: "Choose a folder…" });
      expect(choose).toHaveClass("hd-button--primary");
      await waitFor(() => expect(choose).toHaveFocus());
      expect(within(asked).getByRole("button", { name: "Cancel" })).toBeInTheDocument();
    });

    // 011 T100, 011 FR-004: names the folder and gives the override command, as the other
    // refusals do, and still offers a folder of the user's choosing.
    it("outOfReach: says the folder is out of reach, with the override command, and offers a folder", async () => {
      await upgradeRefusedWith(
        refusal("BACKUP_LOCATION_UNAVAILABLE", { path: BACKUPS, reason: "outOfReach" }),
      );

      const asked = await screen.findByRole("dialog", { name: "Save the backup somewhere else?" });
      expect(asked).toHaveTextContent(
        `HoploDex couldn't save the backup it makes before upgrading “Main collection” in ${BACKUPS}. This copy of HoploDex can't reach this folder. It is a Flatpak, and by default it can reach only the HoploDex folder in your Documents folder and removable drives. Choose a folder in the HoploDex folder in your Documents folder or on a removable drive, or give HoploDex access to ${BACKUPS} by running: flatpak override --user --filesystem='${BACKUPS}' io.github.exodious.HoploDex and then restarting HoploDex. You can save this one backup in a folder you choose instead, or cancel. “Main collection” isn't upgraded without a backup.`,
      );
      expect(within(asked).getByRole("button", { name: "Choose a folder…" })).toBeInTheDocument();
    });

    async function askedForAFolder() {
      const upgradeDatabase = vi
        .fn()
        .mockRejectedValueOnce(
          refusal("BACKUP_LOCATION_UNAVAILABLE", { path: BACKUPS, reason: "missing" }),
        )
        .mockResolvedValue(undefined);
      const opened = await openUpgrading({ upgradeDatabase });
      await pressUpgrade(opened.user);
      const asked = await screen.findByRole("dialog", { name: "Save the backup somewhere else?" });
      return { ...opened, upgradeDatabase, asked };
    }

    it("upgrades with the folder picked in the chooser the backend opens, by its token", async () => {
      vi.mocked(databasesService.chooseUpgradeBackupFolder).mockResolvedValue({
        token: "t1",
        path: "/mnt/usb/Backups",
      });
      const { user, upgradeDatabase, asked } = await askedForAFolder();

      await user.click(within(asked).getByRole("button", { name: "Choose a folder…" }));

      expect(databasesService.chooseUpgradeBackupFolder).toHaveBeenCalledWith(7);
      await waitFor(() => expect(upgradeDatabase).toHaveBeenCalledTimes(2));
      expect(upgradeDatabase).toHaveBeenLastCalledWith(7, "t1");
      expect(databasesService.cancelUpgrade).not.toHaveBeenCalled();
    });

    it("asks again, naming the chosen folder, when that one is refused too", async () => {
      vi.mocked(databasesService.chooseUpgradeBackupFolder).mockResolvedValue({
        token: "t1",
        path: "/mnt/usb/Backups",
      });
      const upgradeDatabase = vi
        .fn()
        .mockRejectedValueOnce(
          refusal("BACKUP_LOCATION_UNAVAILABLE", { path: BACKUPS, reason: "missing" }),
        )
        .mockRejectedValueOnce(
          refusal("BACKUP_LOCATION_UNAVAILABLE", {
            path: "/mnt/usb/Backups",
            reason: "notWritable",
          }),
        );
      const { user } = await openUpgrading({ upgradeDatabase });
      await pressUpgrade(user);
      const first = await screen.findByRole("dialog", { name: "Save the backup somewhere else?" });

      await user.click(within(first).getByRole("button", { name: "Choose a folder…" }));

      await waitFor(() =>
        expect(
          screen.getByRole("dialog", { name: "Save the backup somewhere else?" }),
        ).toHaveTextContent("in /mnt/usb/Backups: HoploDex isn't allowed to save files there."),
      );
    });

    it("stays up when the picker is dismissed", async () => {
      vi.mocked(databasesService.chooseUpgradeBackupFolder).mockResolvedValue(null);
      const { user, upgradeDatabase, asked } = await askedForAFolder();

      await user.click(within(asked).getByRole("button", { name: "Choose a folder…" }));

      await waitFor(() => expect(databasesService.chooseUpgradeBackupFolder).toHaveBeenCalled());
      expect(
        screen.getByRole("dialog", { name: "Save the backup somewhere else?" }),
      ).toBeInTheDocument();
      expect(upgradeDatabase).toHaveBeenCalledTimes(1);
      expect(databasesService.cancelUpgrade).not.toHaveBeenCalled();
    });

    // 009 FR-010
    it("reports input while the folder dialog is up", async () => {
      const { user } = await askedForAFolder();
      vi.mocked(sessionService.noteActivity).mockClear();

      await user.keyboard("{Shift}");

      await waitFor(() => expect(sessionService.noteActivity).toHaveBeenCalled(), {
        timeout: 1500,
      });
    });

    // 009 FR-010
    it("closes quietly when a folder choice arrives after the dismissal", async () => {
      vi.mocked(databasesService.chooseUpgradeBackupFolder).mockResolvedValue({
        token: "t1",
        path: "/mnt/usb/Backups",
      });
      const { user, upgradeDatabase, asked } = await askedForAFolder();
      upgradeDatabase.mockReset().mockRejectedValue(refusal("DATABASE_CLOSED", {}));

      await user.click(within(asked).getByRole("button", { name: "Choose a folder…" }));

      await waitFor(() => expect(upgradeDatabase).toHaveBeenCalledWith(7, "t1"));
      await waitFor(() => expect(openOf("Main collection")).toBeEnabled());
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    });

    // 009 FR-010
    it("closes the folder dialog with no message when the backend dismisses it", async () => {
      await askedForAFolder();

      act(() => events.send(CLEAR_PASSPHRASE_FIELDS));

      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(openOf("Main collection")).toBeEnabled();
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    });

    it("Cancel gives up on the upgrade and returns to the chooser with no message", async () => {
      const { user, upgradeDatabase, asked } = await askedForAFolder();

      await user.click(within(asked).getByRole("button", { name: "Cancel" }));

      expect(databasesService.cancelUpgrade).toHaveBeenCalledExactlyOnceWith(7);
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(upgradeDatabase).toHaveBeenCalledTimes(1);
      expect(openOf("Main collection")).toBeEnabled();
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    });
  });
});

describe("DatabaseChooser's About HoploDex button (010 US1-1, 010 FR-001)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(chooserState());
  });

  it("is a ghost button in the top bar, before the theme toggle", async () => {
    renderChooser();

    const button = await screen.findByRole("button", { name: "About HoploDex" });
    expect(button).toHaveClass("hd-button--ghost");
    const topBar = screen.getByRole("banner");
    expect(topBar).toContainElement(button);
    const colorMode = within(topBar).getByRole("radiogroup", { name: "Color mode" });
    expect(
      button.compareDocumentPosition(colorMode) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it("asks the session to show About, and nothing else", async () => {
    const user = userEvent.setup();
    const session = renderChooser();

    await user.click(await screen.findByRole("button", { name: "About HoploDex" }));

    expect(session.showAbout).toHaveBeenCalledTimes(1);
    expect(session.openDatabase).not.toHaveBeenCalled();
    expect(databasesService.openDatabase).not.toHaveBeenCalled();
  });

  it("is there on a first run too, with no database to choose", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue(
      chooserState({ recent: [], selectedPath: null }),
    );
    renderChooser();

    expect(await screen.findByRole("button", { name: "About HoploDex" })).toBeInTheDocument();
  });
});

describe("DatabaseChooser once a database is locked as it opens (003 FR-018)", () => {
  const saved = chooserState({
    keyringAvailable: true,
    recent: [{ ...main, passphraseSaved: true }, shared],
  });

  function failure(code: string, details?: Record<string, unknown>) {
    return new CommandFailure({ code, message: `backend ${code}`, details });
  }

  beforeEach(() => {
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(saved);
    vi.mocked(databasesService.getChooserState).mockResolvedValueOnce(
      chooserState({ keyringAvailable: true }),
    );
    vi.mocked(databasesService.onUpgradeProgress)
      .mockReset()
      .mockReturnValue(() => {});
  });

  /** The row as the save left it: it opens with no passphrase to type. */
  async function expectSaved() {
    await waitFor(() => expect(openOf("Main collection")).toHaveAccessibleName("Open"));
    expect(
      screen.queryByRole("checkbox", { name: "Remember on this computer" }),
    ).not.toBeInTheDocument();
  }

  it("shows the passphrase saved during the open", async () => {
    const user = userEvent.setup();
    renderChooser({ openDatabase: vi.fn().mockRejectedValue(failure("DATABASE_CLOSED")) });
    await user.click(await findOpen("Main collection"));

    await expectSaved();
    expect(screen.getByText("backend DATABASE_CLOSED")).toBeInTheDocument();
  });

  it("shows a saved passphrase that had failed as updated", async () => {
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(saved);
    const user = userEvent.setup();
    renderChooser({
      openDatabase: vi
        .fn()
        .mockRejectedValueOnce(failure("PASSPHRASE_INCORRECT", { savedPassphraseFailed: true }))
        .mockRejectedValueOnce(failure("DATABASE_CLOSED")),
    });
    await user.click(await findOpen("Main collection"));
    await waitFor(() => expect(openOf("Main collection")).toHaveAccessibleName("Open…"));
    await user.click(openOf("Main collection"));

    await expectSaved();
  });

  it("shows the passphrase saved during an upgrade", async () => {
    const user = userEvent.setup();
    renderChooser({
      openDatabase: vi.fn().mockRejectedValue(
        failure("UPGRADE_NEEDED", {
          awaitingId: 3,
          version: "0.1.0",
          backupFolder: "/home/sam/Documents/HoploDex/HoploDex backups",
        }),
      ),
      upgradeDatabase: vi.fn().mockRejectedValue(failure("OPERATION_STOPPED")),
    });
    await user.click(await findOpen("Main collection"));
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Upgrade" }),
    );

    await expectSaved();
  });

  it("lists the same lock sentence once when a second lock repeats it", async () => {
    const locked = chooserState({
      notices: [{ kind: "closed", databasePath: main.path, reason: "screenLocked" }],
    });
    vi.mocked(databasesService.getChooserState).mockReset().mockResolvedValue(locked);
    let noticesCame = () => {};
    vi.mocked(databasesService.onChooserNotices).mockImplementation((handler) => {
      noticesCame = handler;
      return () => {};
    });
    renderChooser();
    await screen.findByText("HoploDex locked “Main collection”.");

    await act(async () => noticesCame());

    expect(screen.getAllByText("HoploDex locked “Main collection”.")).toHaveLength(1);
  });
});
