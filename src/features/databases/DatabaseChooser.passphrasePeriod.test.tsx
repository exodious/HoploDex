import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { formatDateTime } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { DatabaseChooser } from "./DatabaseChooser";
import * as databasesService from "./databasesService";
import type { PassphraseTerm, RecentDatabase } from "./types";

// 044 US1, US3: what a database card says about a saved passphrase's period.

vi.mock("./databasesService");
vi.mock("../session/sessionService");
vi.mock("../app/troubleshootingLog");
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const NAME = "Main collection";
const FUTURE = "2099-01-08T12:00:00Z";
const PAST = "2026-01-08T12:00:00Z";
const WITHOUT = "Opens without a passphrase on this computer";
const RUN_OUT =
  "This computer asks for a saved passphrase again after 1 week. Enter it to open the database.";
const UNTIL = (until: string) =>
  `The saved passphrase works until ${formatDateTime(until)}. After that you'll be asked to type it again.`;

function recent(name: string, extra: Partial<RecentDatabase> = {}): RecentDatabase {
  return {
    path: `/home/sam/Documents/HoploDex/${name}.hoplodex`,
    name,
    lastOpenedAt: "2026-06-01T10:00:00Z",
    available: true,
    passphraseSaved: false,
    passphraseTerm: null,
    backups: null,
    changedSinceLeftAt: null,
    ...extra,
  };
}

const saved = (passphraseTerm: PassphraseTerm | null) =>
  recent(NAME, { passphraseSaved: true, passphraseTerm });

function renderChooser(main: RecentDatabase, openDatabase = vi.fn().mockResolvedValue(undefined)) {
  vi.mocked(databasesService.getChooserState).mockResolvedValue({
    recent: [main, recent("Shared collection")],
    selectedPath: main.path,
    keyringAvailable: true,
    screenLockSupported: false,
    flatpak: false,
    suggested: { folder: "/home/sam/Documents/HoploDex", name: "My collection" },
    notices: [],
  });
  render(
    <SessionContext.Provider value={{ status: null, openDatabase } as unknown as SessionState}>
      <DatabaseChooser />
    </SessionContext.Provider>,
  );
}

/** The selected card, once the list is in. */
async function card(): Promise<HTMLElement> {
  return waitFor(() => {
    const row = document.querySelector<HTMLElement>(".hd-db-row--selected");
    if (!row) throw new Error("no card is selected");
    return row;
  });
}

const openButton = (row: HTMLElement) => within(row).getByRole("button", { name: /^Open…?$/ });

beforeEach(() => {
  vi.mocked(databasesService.getChooserState).mockReset();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("044 US1 - Be Asked for the Passphrase Again Once the Period Has Run Out", () => {
  // 044 US1-2, US1-9, FR-012: with the clock set back the date is still ahead.
  it.each([
    ["past its date", PAST],
    ["by the clock being set back", FUTURE],
  ])("says why on a card run out %s, with Open… and nothing else", async (_, until) => {
    const user = userEvent.setup();
    renderChooser(saved({ days: 7, until, runOut: true }));
    const row = await card();

    expect(row).toHaveTextContent(RUN_OUT);
    expect(row).not.toHaveTextContent(/works until/);
    expect(openButton(row)).toHaveTextContent("Open…");
    expect(
      within(row).queryByRole("checkbox", { name: "Remember on this computer" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText(WITHOUT)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^Shared collection, / }));
    expect(screen.queryByText(WITHOUT)).not.toBeInTheDocument();
  });
});

describe("044 US3 - Know Beforehand", () => {
  // 044 US3-1.
  it("shows when a saved passphrase runs out, on a card that still opens with it", async () => {
    renderChooser(saved({ days: 7, until: FUTURE, runOut: false }));
    const row = await card();

    expect(openButton(row)).toHaveTextContent(/^Open$/);
    expect(row).toHaveTextContent(UNTIL(FUTURE));
    expect(row).toHaveTextContent(WITHOUT);
  });

  // 044 US3-3.
  it.each([
    ["the period is Never", saved(null)],
    ["nothing is saved", recent(NAME)],
  ])("shows no date when %s", async (_, main) => {
    renderChooser(main);
    const row = await card();

    expect(row).not.toHaveTextContent(/works until|asks for a saved passphrase/);
  });

  // 044 US3-7, FR-009.
  it.each([
    ["canceled", "PASSPHRASE_CANCELED"],
    ["failed", "IO_ERROR"],
  ])("shows the run-out state after an open that %s past the date", async (_, code) => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-06-08T11:00:00Z"));
    const user = userEvent.setup();
    const openDatabase = vi
      .fn()
      .mockRejectedValue(new CommandFailure({ code, message: "That didn't work." }));
    renderChooser(saved({ days: 7, until: "2026-06-08T12:00:00Z", runOut: false }), openDatabase);
    const row = await card();
    expect(row).toHaveTextContent(/works until/);

    vi.setSystemTime(new Date("2026-06-08T13:00:00Z"));
    await user.click(openButton(row));

    await waitFor(() => expect(openButton(row)).toHaveTextContent("Open…"));
    expect(row).toHaveTextContent(RUN_OUT);
    expect(row).not.toHaveTextContent(/works until/);
    expect(row).not.toHaveTextContent(WITHOUT);
  });
});
