import { describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { formatDateTime } from "../../lib/dates";
import { render } from "../../test/sessionScope";
import { ToastProvider } from "../../components";
import * as mediaService from "../media/mediaService";
import { DatabaseSettingsDialog } from "./DatabaseSettingsDialog";
import * as databasesService from "./databasesService";
import type { DatabaseStatus } from "./types";

vi.mock("./databasesService");
vi.mock("../media/mediaService");

describe("044 US3 - Know Beforehand", () => {
  // 044 US3-4: the line follows a choice made in the dialog, not only what it opened with.
  it("updates the line under Remember as soon as a period is chosen", async () => {
    const until = "2099-01-08T12:00:00Z";
    const status: DatabaseStatus = {
      sessionId: 1,
      path: "/home/sam/Main.hoplodex",
      name: "Main",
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
          location: { kind: "default", path: "/home/sam/HoploDex backups", available: true },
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
    };
    vi.mocked(mediaService.getDocumentOpening).mockResolvedValue("preview");
    vi.mocked(databasesService.listBackups).mockResolvedValue({
      folder: "/home/sam",
      available: true,
      backups: [],
    });
    vi.mocked(databasesService.onBackupsDeleteProgress).mockReturnValue(() => {});
    vi.mocked(databasesService.updatePassphrasePeriod).mockResolvedValue({
      ...status,
      passphrasePeriodDays: 7,
      passphraseTerm: { days: 7, until, runOut: false },
    });
    const user = userEvent.setup();
    render(
      <ToastProvider>
        <DatabaseSettingsDialog
          open
          status={status}
          onOpenChange={vi.fn()}
          onSaved={vi.fn()}
          onRestore={vi.fn()}
          onPassphraseSavedChange={vi.fn()}
        />
      </ToastProvider>,
    );

    await user.click(
      screen.getByRole("combobox", { name: "Ask for a saved passphrase again after" }),
    );
    await user.click(screen.getByRole("option", { name: "1 week" }));

    await waitFor(() =>
      expect(screen.getByRole("group", { name: "This computer" })).toHaveTextContent(
        `without asking for it until ${formatDateTime(until)}.`,
      ),
    );
    expect(
      within(screen.getByRole("group", { name: "Locking" })).getByRole("combobox", {
        name: "Ask for a saved passphrase again after",
      }),
    ).toHaveTextContent("1 week");
  });
});
