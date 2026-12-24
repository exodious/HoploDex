import { beforeEach, describe, expect, it, vi } from "vitest";
import { render as plainRender, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { formatDateTime } from "../../lib/dates";
import { render, TEST_SESSION_ID } from "../../test/sessionScope";
import { ToastProvider } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { loadDocumentOpening } from "../media/documentOpening";
import * as mediaService from "../media/mediaService";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { DatabaseGuide } from "./DatabaseGuide";
import { DatabaseSettingsDialog } from "./DatabaseSettingsDialog";
import * as databasesService from "./databasesService";
import type { DatabaseStatus, PassphraseTerm } from "./types";

// 044 US2, US3: the period under Locking, and what Database settings and the
// guide say about a saved passphrase.

vi.mock("./databasesService");
vi.mock("../media/mediaService");

const SCOPE = expect.objectContaining({ id: TEST_SESSION_ID });
const FOLDER = "/home/sam/Documents/HoploDex";
const LABEL = "Ask for a saved passphrase again after";
const HINT =
  "Counted from when you last typed the passphrase to open the database, or from when you turn this on.";
const FUTURE = "2099-01-08T12:00:00Z";
const PAST = "2026-01-08T12:00:00Z";
const REOPEN =
  "Because the passphrase is saved on this computer, anyone using this computer account can reopen the database after it locks.";
const REMEMBERED =
  "The passphrase is remembered on this computer: the database opens without asking for it";

function status(extra: Partial<DatabaseStatus> = {}): DatabaseStatus {
  return {
    sessionId: 1,
    path: `${FOLDER}/Main collection.hoplodex`,
    name: "Main collection",
    passphraseSaved: true,
    keyringAvailable: true,
    screenLockSupported: true,
    flatpak: false,
    passphrasePeriodDays: null,
    passphraseTerm: null,
    settings: {
      backups: {
        enabled: true,
        keepCount: 5,
        location: { kind: "default", path: `${FOLDER}/HoploDex backups`, available: true },
      },
      lock: { idleMinutes: 10, onScreenLock: true },
      review: { valueMonths: 12, verificationMonths: 12 },
      photos: { size: "full", details: "keep" },
    },
    pendingChanges: null,
    notes: {
      diskEncryption: false,
      openedBackup: null,
      restoredWithPassphraseOf: null,
      damagedFileKeptAt: null,
      upgraded: null,
    },
    ...extra,
  };
}

const withTerm = (passphraseTerm: PassphraseTerm) =>
  status({ passphrasePeriodDays: passphraseTerm.days, passphraseTerm });

function renderSettings(current: DatabaseStatus = status()) {
  render(
    <ToastProvider>
      <DatabaseSettingsDialog
        open
        status={current}
        onOpenChange={vi.fn()}
        onSaved={vi.fn()}
        onRestore={vi.fn()}
        onPassphraseSavedChange={vi.fn()}
      />
    </ToastProvider>,
  );
}

const locking = () => screen.getByRole("group", { name: "Locking" });
const thisComputer = () => screen.getByRole("group", { name: "This computer" });
const periodSelect = () => within(locking()).getByRole("combobox", { name: LABEL });

beforeEach(async () => {
  vi.mocked(mediaService.getDocumentOpening).mockReset().mockResolvedValue("preview");
  await loadDocumentOpening();
  vi.mocked(databasesService.listBackups)
    .mockReset()
    .mockResolvedValue({ folder: FOLDER, available: true, backups: [] });
  vi.mocked(databasesService.onBackupsDeleteProgress)
    .mockReset()
    .mockReturnValue(() => {});
  vi.mocked(databasesService.updatePassphrasePeriod).mockReset();
});

describe("044 US2 - Choose the Period", () => {
  // 044 US2-1, US2-2, FR-001, FR-002.
  it("offers the six choices under Locking, reading Never, and saves each as chosen", async () => {
    const user = userEvent.setup();
    renderSettings();

    expect(periodSelect()).toHaveTextContent("Never");
    expect(locking()).toHaveTextContent(HINT);
    await user.click(periodSelect());
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "1 day",
      "3 days",
      "1 week",
      "2 weeks",
      "1 month",
      "Never",
    ]);
    await user.keyboard("{Escape}");

    for (const [label, days] of [
      ["1 day", 1],
      ["3 days", 3],
      ["1 week", 7],
      ["2 weeks", 14],
      ["1 month", 30],
      ["Never", null],
    ] as const) {
      vi.mocked(databasesService.updatePassphrasePeriod).mockResolvedValueOnce(
        status({ passphrasePeriodDays: days }),
      );
      await user.click(periodSelect());
      await user.click(screen.getByRole("option", { name: label }));
      expect(databasesService.updatePassphrasePeriod).toHaveBeenLastCalledWith(SCOPE, days);
    }
    expect(databasesService.updatePassphrasePeriod).toHaveBeenCalledTimes(6);
  });

  // 044 US2-2: the stored choice is the one shown.
  it.each([
    [1, "1 day"],
    [3, "3 days"],
    [7, "1 week"],
    [14, "2 weeks"],
    [30, "1 month"],
  ])("shows a stored period of %i days as %s", (days, label) => {
    renderSettings(status({ passphrasePeriodDays: days }));

    expect(periodSelect()).toHaveTextContent(label);
  });

  // 044 US2-2.
  it("says so and keeps the old value when a choice can't be saved", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updatePassphrasePeriod).mockRejectedValue(
      new CommandFailure({ code: "IO_ERROR", message: "The period couldn't be written." }),
    );
    renderSettings();

    await user.click(periodSelect());
    await user.click(screen.getByRole("option", { name: "1 week" }));

    expect(await screen.findByText("The period couldn't be written.")).toBeInTheDocument();
    expect(periodSelect()).toHaveTextContent("Never");
  });
});

describe("044 US3 - Know Beforehand", () => {
  // 044 US3-2, US3-4, FR-014.
  it("follows both statements about the saved passphrase with the date", () => {
    renderSettings(withTerm({ days: 7, until: FUTURE, runOut: false }));

    expect(locking()).toHaveTextContent(
      `${REOPEN} HoploDex asks for the passphrase again from ${formatDateTime(FUTURE)}.`,
    );
    expect(thisComputer()).toHaveTextContent(`${REMEMBERED} until ${formatDateTime(FUTURE)}.`);
  });

  // 044 US3-2, US3-4, US3-6, US1-9: run out while open, since the status was
  // read, or by the clock being set back.
  it.each([
    ["had run out when read", PAST, true],
    ["ran out after it was read", PAST, false],
    ["ran out by the clock being set back", FUTURE, true],
  ])("says it will be asked next time when the period %s", (_, until, runOut) => {
    renderSettings(withTerm({ days: 7, until, runOut }));

    expect(locking()).toHaveTextContent(
      "The passphrase is saved on this computer, but it will be asked for the next time this database is opened.",
    );
    expect(thisComputer()).toHaveTextContent(
      "The passphrase is remembered on this computer, but it will be asked for the next time this database is opened.",
    );
    expect(document.body).not.toHaveTextContent(REOPEN);
    expect(document.body).not.toHaveTextContent(REMEMBERED);
    expect(document.body).not.toHaveTextContent(formatDateTime(until));
  });

  // 044 US3-3, US3-4.
  it("says both as before with Never", () => {
    renderSettings();

    expect(locking()).toHaveTextContent(REOPEN);
    expect(locking()).not.toHaveTextContent(/HoploDex asks for the passphrase again/);
    expect(thisComputer()).toHaveTextContent(`${REMEMBERED}.`);
  });

  // 044 FR-014, the guide.
  it("has the guide say when the saved passphrase stops opening the database", () => {
    plainRender(
      <SessionContext.Provider value={{ status: status() } as SessionState}>
        <DatabaseGuide open onOpenChange={vi.fn()} />
      </SessionContext.Provider>,
    );
    const section = screen.getByRole("region", {
      name: "Remembering the passphrase on this computer",
    });

    expect(section).toHaveTextContent(
      "and the database then opens here without asking for it, unless you have chosen a time after which HoploDex asks again and that time has passed.",
    );
    expect(section).toHaveTextContent(
      "Unless that time has passed, unlocking after a lock doesn't need the passphrase here either, though locking still does everything else described under Locking. You choose the time under Locking in Database settings, and it applies to opening and unlocking alike.",
    );
    expect(section).not.toHaveTextContent("and the database opens here without asking for it.");
    expect(section).not.toHaveTextContent("Locking no longer needs the passphrase here either");
  });
});
