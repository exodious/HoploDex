import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render, TEST_SESSION_ID } from "../../test/sessionScope";
import { ToastProvider } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { loadDocumentOpening } from "../media/documentOpening";
import * as mediaService from "../media/mediaService";
import { DatabaseSettingsDialog } from "./DatabaseSettingsDialog";
import * as databasesService from "./databasesService";
import type { CollectionSettings, DatabaseStatus } from "./types";

// 043 US2: locking is a setting of this computer. Database settings shows it
// under "This computer", offers six idle times and no Off, and saves a choice
// as soon as it is made, without Save.

vi.mock("./databasesService");
vi.mock("../media/mediaService");

const SCOPE = expect.objectContaining({ id: TEST_SESSION_ID });
const FOLDER = "/home/sam/Documents/HoploDex";

function settings(): CollectionSettings {
  return {
    backups: {
      enabled: true,
      keepCount: 5,
      location: { kind: "default", path: `${FOLDER}/HoploDex backups`, available: true },
    },
    lock: { idleMinutes: 10, onScreenLock: true },
    review: { valueMonths: 12, verificationMonths: 12 },
    photos: { size: "full", details: "keep" },
  };
}

function status(extra: Partial<DatabaseStatus> = {}): DatabaseStatus {
  return {
    sessionId: 1,
    path: `${FOLDER}/Main collection.hoplodex`,
    name: "Main collection",
    passphraseSaved: false,
    keyringAvailable: false,
    screenLockSupported: true,
    flatpak: false,
    settings: settings(),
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
const afterSelect = () => within(locking()).getByRole("combobox", { name: "After" });
const screenLockBox = () =>
  within(locking()).getByRole("checkbox", { name: "Lock when the computer's screen locks" });
const save = () => screen.getByRole("button", { name: "Save" });

beforeEach(async () => {
  vi.mocked(mediaService.getDocumentOpening).mockReset().mockResolvedValue("preview");
  await loadDocumentOpening();
  vi.mocked(databasesService.listBackups)
    .mockReset()
    .mockResolvedValue({ folder: FOLDER, available: true, backups: [] });
  vi.mocked(databasesService.onBackupsDeleteProgress)
    .mockReset()
    .mockReturnValue(() => {});
  vi.mocked(databasesService.updateBackupSettings).mockReset();
  vi.mocked(databasesService.updateLockSettings).mockReset().mockResolvedValue(settings());
});

describe("DatabaseSettingsDialog: locking is a setting of this computer (043 US2)", () => {
  // 043 US2-1, FR-009.
  it("shows Locking in the This computer group, saying it applies to every database", async () => {
    renderSettings();
    await screen.findByText("There are no backups yet.");

    const legends = screen
      .getAllByRole("group")
      .map((section) => section.querySelector("legend")?.textContent);
    expect(legends).toEqual([
      "Backups",
      "Reviews",
      "Photos",
      "This computer",
      "Documents",
      "Locking",
    ]);
    const thisComputer = screen.getByRole("group", { name: "This computer" });
    expect(thisComputer).toContainElement(screen.getByRole("group", { name: "Documents" }));
    expect(thisComputer).toContainElement(locking());
    expect(locking()).toHaveTextContent(
      "Applies to every database on this computer. Saved for this computer as soon as you choose.",
    );
  });

  // 043 US2-2, FR-004, FR-009: no Off.
  it("offers six idle times and no way to turn the idle lock off", async () => {
    const user = userEvent.setup();
    renderSettings();

    expect(
      within(locking()).queryByRole("checkbox", { name: "Lock after a period without use" }),
    ).not.toBeInTheDocument();
    expect(afterSelect()).toHaveTextContent("10 minutes");
    expect(afterSelect()).toBeEnabled();
    await user.click(afterSelect());
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "1 minute",
      "2 minutes",
      "5 minutes",
      "10 minutes",
      "15 minutes",
      "30 minutes",
    ]);
  });

  // 043 US2-1, US2-3, FR-010: no Save.
  it("saves a chosen time at once, without Save, and leaves Save disabled", async () => {
    const user = userEvent.setup();
    renderSettings();

    await user.click(afterSelect());
    await user.click(screen.getByRole("option", { name: "5 minutes" }));

    await waitFor(() =>
      expect(databasesService.updateLockSettings).toHaveBeenCalledExactlyOnceWith(SCOPE, {
        idleMinutes: 5,
        onScreenLock: true,
      }),
    );
    expect(save()).toHaveAttribute("aria-disabled", "true");
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
  });

  it("saves the screen-lock choice at once, keeping the chosen time", async () => {
    const user = userEvent.setup();
    renderSettings();

    expect(screenLockBox()).toBeChecked();
    await user.click(screenLockBox());

    await waitFor(() =>
      expect(databasesService.updateLockSettings).toHaveBeenCalledExactlyOnceWith(SCOPE, {
        idleMinutes: 10,
        onScreenLock: false,
      }),
    );
    expect(save()).toHaveAttribute("aria-disabled", "true");
  });

  // 043 US2-6: the old value stays and the dialog says so.
  it("says so and keeps the old time when the choice can't be saved", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateLockSettings).mockRejectedValue(
      new CommandFailure({ code: "INTERNAL_ERROR", message: "The setting couldn't be saved." }),
    );
    renderSettings();

    await user.click(afterSelect());
    await user.click(screen.getByRole("option", { name: "2 minutes" }));

    expect(await screen.findByText("The setting couldn't be saved.")).toBeInTheDocument();
    expect(afterSelect()).toHaveTextContent("10 minutes");
    expect(save()).toHaveAttribute("aria-disabled", "true");
  });

  it("shows the screen-lock option as unavailable where the screen lock isn't reported", async () => {
    renderSettings(status({ screenLockSupported: false }));

    expect(screenLockBox()).toBeDisabled();
    expect(screenLockBox()).not.toBeChecked();
    expect(
      within(locking()).getByText(
        "Not available: this computer doesn't tell applications when the screen locks.",
      ),
    ).toBeInTheDocument();
  });

  // 043 US2-7, FR-009: 003 FR-036 still holds.
  it("still says what a lock does, and that a saved passphrase reopens the database", async () => {
    renderSettings(status({ passphraseSaved: true }));

    expect(locking()).toHaveTextContent(
      "Locking closes the database: its data is cleared from memory, opened document copies are deleted, a backup is made if one is due, and it's released for other computers.",
    );
    expect(locking()).toHaveTextContent(
      "Because the passphrase is saved on this computer, anyone using this computer account can reopen the database after it locks.",
    );
  });
});
