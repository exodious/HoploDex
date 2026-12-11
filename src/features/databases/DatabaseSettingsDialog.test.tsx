import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import { render, TEST_SESSION_ID } from "../../test/sessionScope";
import userEvent from "@testing-library/user-event";
import { ToastProvider } from "../../components";
import { formatBytes } from "../../lib/bytes";
import { CommandFailure } from "../../services/tauriClient";
import { loadDocumentOpening } from "../media/documentOpening";
import * as mediaService from "../media/mediaService";
import { DatabaseSettingsDialog } from "./DatabaseSettingsDialog";
import * as databasesService from "./databasesService";
import type {
  BackupInfo,
  BackupProgress,
  BackupSettingsSaved,
  CollectionSettings,
  DatabaseStatus,
  ExistingBackupsOutcome,
} from "./types";

const SCOPE = expect.objectContaining({ id: TEST_SESSION_ID });

/** `path`, as the chooser the backend opens answers: the page gets a token. */
function picked(path: string) {
  return { token: `token for ${path}`, path };
}
vi.mock("./databasesService");
// The "Documents" fieldset reads and writes this computer's setting through the
// documents store (src/features/media/documentOpening.ts), over these two
// wrappers (007 T096).
vi.mock("../media/mediaService");

// Every test starts with the default setting, "preview", loaded in the store.
beforeEach(async () => {
  vi.mocked(mediaService.getDocumentOpening).mockReset().mockResolvedValue("preview");
  vi.mocked(mediaService.setDocumentOpening).mockReset();
  await loadDocumentOpening();
});

const FOLDER = "/home/sam/Documents/HoploDex";
const DEFAULT_BACKUPS = `${FOLDER}/HoploDex backups`;

function settings(location: CollectionSettings["backups"]["location"]): CollectionSettings {
  return {
    backups: { enabled: true, keepCount: 5, location },
    lock: { idleEnabled: true, idleMinutes: 10, onScreenLock: false },
    review: { valueMonths: 12, verificationMonths: 12 },
    photos: { size: "full", details: "keep" },
  };
}

function status(
  location: CollectionSettings["backups"]["location"] = {
    kind: "default",
    path: DEFAULT_BACKUPS,
    available: true,
  },
): DatabaseStatus {
  return {
    sessionId: 1,
    path: `${FOLDER}/Main collection.hoplodex`,
    name: "Main collection",
    passphraseSaved: false,
    keyringAvailable: false,
    screenLockSupported: false,
    flatpak: false,
    settings: settings(location),
    pendingChanges: null,
    notes: {
      diskEncryption: false,
      openedBackup: null,
      restoredWithPassphraseOf: null,
      damagedFileKeptAt: null,
      upgraded: null,
    },
  };
}

function backup(day: number): BackupInfo {
  return {
    path: `${DEFAULT_BACKUPS}/Main collection 2026-09-${day} 143005 3fa2c9d1.hoplodex`,
    fileName: `Main collection 2026-09-${day} 143005 3fa2c9d1.hoplodex`,
    madeAt: `2026-09-${day}T14:30:05`,
    sizeBytes: 212_000_000,
    beforeUpgradeTo: null,
  };
}

function renderSettings(current: DatabaseStatus = status()) {
  const props = {
    onOpenChange: vi.fn(),
    onSaved: vi.fn(),
    onRestore: vi.fn(),
    onPassphraseSavedChange: vi.fn(),
  };
  render(
    <ToastProvider>
      <DatabaseSettingsDialog open status={current} {...props} />
    </ToastProvider>,
  );
  return props;
}

describe("DatabaseSettingsDialog: Backups (003 contracts/ui-databases.md §7)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({
        folder: DEFAULT_BACKUPS,
        available: true,
        backups: [backup(26), backup(25), backup(24)],
      });
    vi.mocked(databasesService.updateBackupSettings).mockReset();
    vi.mocked(databasesService.deleteAllBackups).mockReset();
    vi.mocked(databasesService.onBackupsDeleteProgress)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(databasesService.chooseBackupFolder).mockReset();
  });

  it("shows the backup settings, with the default location next to the database", () => {
    renderSettings();

    expect(screen.getByRole("dialog", { name: "Database settings" })).toBeInTheDocument();
    const backups = screen.getByRole("group", { name: "Backups" });
    expect(within(backups).getByRole("checkbox", { name: "Make automatic backups" })).toBeChecked();
    const keep = within(backups).getByLabelText("Keep the latest");
    expect(keep).toHaveValue("5");
    expect(keep.closest(".hd-field")).toHaveClass("hd-field--third");
    expect(within(backups).getByText(DEFAULT_BACKUPS)).toBeInTheDocument();
    expect(within(backups).getByText("(next to the database)")).toBeInTheDocument();
    expect(within(backups).getByRole("button", { name: "Change…" })).toBeInTheDocument();
    expect(within(backups).getByRole("button", { name: "Use the default" })).toBeDisabled();
  });

  it("says when a custom location isn't available on this computer", () => {
    renderSettings(status({ kind: "custom", path: "/media/usb/Backups", available: false }));

    expect(screen.getByText("/media/usb/Backups")).toBeInTheDocument();
    expect(screen.getByText("Not available on this computer")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Use the default" })).toBeEnabled();
  });

  // 011 FR-004, data-model.md "Backup location availability"
  it("says this copy of HoploDex can't reach a custom location, with the fix, in place of 'Not available'", () => {
    renderSettings(
      status({
        kind: "custom",
        path: "/srv/hoplodex-backups",
        available: false,
        unavailableReason: "outOfReach",
      }),
    );

    const backups = screen.getByRole("group", { name: "Backups" });
    expect(backups).toHaveTextContent("/srv/hoplodex-backups");
    expect(backups).toHaveTextContent("This copy of HoploDex can't reach this folder");
    expect(backups).toHaveTextContent(
      "give HoploDex access to /srv/hoplodex-backups by running: flatpak override --user --filesystem=/srv/hoplodex-backups io.github.exodious.HoploDex and then restarting HoploDex.",
    );
    expect(backups).not.toHaveTextContent("Not available on this computer");
    expect(screen.getByRole("button", { name: "Use the default" })).toBeEnabled();
  });

  it("in a Flatpak, says what it reaches and how to grant another folder (#260)", () => {
    renderSettings({ ...status(), flatpak: true });

    const backups = screen.getByRole("group", { name: "Backups" });
    expect(within(backups).getByText(/HoploDex can reach Documents\/HoploDex/)).toBeVisible();
    expect(within(backups).getByRole("button", { name: "Allow another folder…" })).toBeVisible();
  });

  it("in a Flatpak, says what it reaches once for a location out of reach (#260)", () => {
    renderSettings({
      ...status({
        kind: "custom",
        path: "/srv/hoplodex-backups",
        available: false,
        unavailableReason: "outOfReach",
      }),
      flatpak: true,
    });

    const backups = screen.getByRole("group", { name: "Backups" });
    expect(within(backups).getByText(/--filesystem=\/srv\/hoplodex-backups/)).toBeVisible();
    expect(within(backups).queryByText(/HoploDex can reach Documents\/HoploDex/)).toBeNull();
    expect(within(backups).queryByRole("button", { name: "Allow another folder…" })).toBeNull();
    expect(
      within(backups).queryByText(
        "flatpak override --user --filesystem=<folder> io.github.exodious.HoploDex",
      ),
    ).toBeNull();
  });

  // 011 US1-8, contracts/tauri-commands.md "Commands that check reach": update_backup_settings
  it("shows a custom location refused as out of reach on the location field", async () => {
    const user = userEvent.setup();
    const message =
      "This copy of HoploDex is a Flatpak, and it can only reach the HoploDex folder in your Documents folder (/home/sam/Documents/HoploDex) and removable drives, so it can't use /srv/hoplodex-backups. Move the file into /home/sam/Documents/HoploDex or onto a removable drive, or give HoploDex access to /srv/hoplodex-backups by running: flatpak override --user --filesystem=/srv/hoplodex-backups io.github.exodious.HoploDex and then restarting HoploDex.";
    vi.mocked(databasesService.chooseBackupFolder).mockResolvedValue(
      picked("/srv/hoplodex-backups"),
    );
    vi.mocked(databasesService.updateBackupSettings).mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message: "Check the backup settings.",
        fieldErrors: { location: message },
      }),
    );
    const props = renderSettings();

    await user.click(screen.getByRole("button", { name: "Change…" }));
    await screen.findByText("/srv/hoplodex-backups");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText(message)).toHaveAttribute("role", "alert");
    expect(props.onOpenChange).not.toHaveBeenCalled();
  });

  it("states what backups are and aren't (003 FR-029)", () => {
    renderSettings();

    for (const statement of [
      "Each backup is a complete copy of the collection.",
      "A backup opens only with the passphrase you had when it was made.",
      "Firearms you delete stay in earlier backups until those backups are removed.",
      "Backups on the same disk as the database don't protect against losing that disk.",
    ]) {
      expect(screen.getByText(statement)).toBeInTheDocument();
    }
  });

  it("says old backups are deleted as securely as the computer allows, with the guide a click away (003 FR-030)", async () => {
    const user = userEvent.setup();
    renderSettings();

    const statement = screen.getByText(/Old backups are deleted securely/);
    expect(statement).toHaveTextContent(
      "Old backups are deleted securely, as far as this computer allows (see About databases and security).",
    );
    await user.click(
      within(statement).getByRole("button", { name: "About databases and security" }),
    );

    expect(
      await screen.findByRole("dialog", { name: "About databases and security" }),
    ).toBeInTheDocument();
  });

  it("offers restoring from a backup", async () => {
    const user = userEvent.setup();
    const props = renderSettings();

    await user.click(screen.getByRole("button", { name: "Restore from a backup…" }));

    expect(props.onRestore).toHaveBeenCalledTimes(1);
  });

  it("asks before deleting all backups, then deletes them", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.deleteAllBackups).mockResolvedValue({
      deletedCount: 3,
      failedPaths: [],
    });
    renderSettings();

    await user.click(screen.getByRole("button", { name: "Delete all backups…" }));

    const confirm = await screen.findByRole("alertdialog", {
      name: "Delete all 3 backups of “Main collection”?",
    });
    expect(confirm).toHaveTextContent(
      "They are deleted securely where this computer supports it. This can't be undone.",
    );
    await user.click(within(confirm).getByRole("button", { name: "Delete all backups" }));
    expect(databasesService.deleteAllBackups).toHaveBeenCalledWith(SCOPE, true);
    expect(await screen.findByText("3 backups were deleted.")).toBeInTheDocument();
  });

  // Code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder
  it("says a folder saved on another computer isn't used here, and keeps it saved for that one", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings).mockResolvedValue({
      settings: settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }),
      existingBackups: null,
    });
    renderSettings(
      status({ kind: "default", path: DEFAULT_BACKUPS, available: true, chosenElsewhere: true }),
    );

    const backups = screen.getByRole("group", { name: "Backups" });
    expect(within(backups).getByText(DEFAULT_BACKUPS)).toBeInTheDocument();
    expect(within(backups).getByText("(next to the database)")).toBeInTheDocument();
    expect(backups).toHaveTextContent(
      "The backup folder saved with this database isn't set up on this computer yet. Backups go to the default folder until you choose it again.",
    );
    expect(within(backups).getByRole("button", { name: "Use the default" })).toBeDisabled();

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "6");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(databasesService.updateBackupSettings).toHaveBeenCalledWith(SCOPE, {
      enabled: true,
      keepCount: 6,
      location: { kind: "current" },
    });
  });

  it("chooses a folder, then saves the settings", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.chooseBackupFolder).mockResolvedValue(picked("/media/usb/Backups"));
    vi.mocked(databasesService.updateBackupSettings).mockResolvedValue({
      settings: settings({ kind: "custom", path: "/media/usb/Backups", available: true }),
      existingBackups: null,
    });
    const props = renderSettings();

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "12");
    await user.click(screen.getByRole("button", { name: "Change…" }));
    expect(await screen.findByText("/media/usb/Backups")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(databasesService.updateBackupSettings).toHaveBeenCalledWith(SCOPE, {
      enabled: true,
      keepCount: 12,
      location: { kind: "chosen", token: picked("/media/usb/Backups").token },
    });
    await waitFor(() => expect(props.onSaved).toHaveBeenCalled());
    expect(props.onOpenChange).toHaveBeenCalledWith(false);
  });

  it("puts the backend's field errors on the fields", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings).mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message: "Check the backup settings.",
        fieldErrors: { keepCount: "Keep between 1 and 100 backups." },
      }),
    );
    const props = renderSettings();

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "500");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Keep between 1 and 100 backups.")).toBeInTheDocument();
    expect(screen.getByLabelText("Keep the latest")).toHaveAccessibleDescription(
      /Keep between 1 and 100 backups\./,
    );
    expect(props.onOpenChange).not.toHaveBeenCalled();
  });

  // The constitution's UI consistency: a refused field takes the focus, as in every form.
  it("moves focus to the field the backend refused, once Save is through", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings).mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message: "Check the backup settings.",
        fieldErrors: { keepCount: "Keep between 1 and 100 backups." },
      }),
    );
    renderSettings();

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "500");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await screen.findByText("Keep between 1 and 100 backups.");
    await waitFor(() => expect(screen.getByLabelText("Keep the latest")).toHaveFocus());
  });

  it("moves focus to Keep the latest when it isn't a whole number", async () => {
    const user = userEvent.setup();
    renderSettings();

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.click(screen.getByRole("button", { name: "Save" }));

    await screen.findByText("Enter a whole number of backups.");
    expect(screen.getByLabelText("Keep the latest")).toHaveFocus();
  });
});

describe("DatabaseSettingsDialog: Keep the latest and the backups switch (issue #35)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({
        folder: DEFAULT_BACKUPS,
        available: true,
        backups: [backup(26)],
      });
    vi.mocked(databasesService.updateBackupSettings)
      .mockReset()
      .mockResolvedValue({
        settings: settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }),
        existingBackups: null,
      });
    vi.mocked(databasesService.updateLockSettings)
      .mockReset()
      .mockResolvedValue(settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }));
    vi.mocked(databasesService.chooseBackupFolder).mockReset();
  });

  it("steps the number kept with the up and down buttons, and saves it", async () => {
    const user = userEvent.setup();
    renderSettings();

    const keep = screen.getByRole("spinbutton", { name: "Keep the latest" });
    await user.click(screen.getByRole("button", { name: "Increase Keep the latest" }));
    await user.click(screen.getByRole("button", { name: "Increase Keep the latest" }));
    await user.click(screen.getByRole("button", { name: "Decrease Keep the latest" }));
    expect(keep).toHaveValue("6");
    await user.click(keep);
    await user.keyboard("{ArrowUp}");
    expect(keep).toHaveValue("7");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(databasesService.updateBackupSettings).toHaveBeenCalledWith(
        SCOPE,
        expect.objectContaining({ keepCount: 7 }),
      ),
    );
  });

  it("stays within 1 to 100 when stepped", async () => {
    const user = userEvent.setup();
    renderSettings();

    const keep = screen.getByRole("spinbutton", { name: "Keep the latest" });
    await user.clear(keep);
    await user.type(keep, "100");
    expect(screen.getByRole("button", { name: "Increase Keep the latest" })).toBeDisabled();
    await user.clear(keep);
    await user.type(keep, "1");
    expect(screen.getByRole("button", { name: "Decrease Keep the latest" })).toBeDisabled();
  });

  it("still says when what was typed isn't a whole number", async () => {
    const user = userEvent.setup();
    renderSettings();

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "2.5");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Enter a whole number of backups.")).toBeInTheDocument();
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
  });

  it("disables the number kept and the location's buttons while automatic backups are off, and not restoring", async () => {
    const user = userEvent.setup();
    renderSettings(status({ kind: "custom", path: "/media/usb/Backups", available: true }));
    const backups = screen.getByRole("group", { name: "Backups" });
    await within(backups).findByRole("button", { name: "Delete all backups…" });
    expect(within(backups).getByLabelText("Keep the latest")).toBeEnabled();
    expect(within(backups).getByRole("button", { name: "Change…" })).toBeEnabled();
    expect(within(backups).getByRole("button", { name: "Use the default" })).toBeEnabled();

    await user.click(within(backups).getByRole("checkbox", { name: "Make automatic backups" }));

    expect(within(backups).getByLabelText("Keep the latest")).toBeDisabled();
    expect(
      within(backups).getByRole("button", { name: "Increase Keep the latest" }),
    ).toBeDisabled();
    expect(within(backups).getByRole("button", { name: "Change…" })).toBeDisabled();
    expect(within(backups).getByRole("button", { name: "Use the default" })).toBeDisabled();
    // The backups there already are still the user's to restore or delete.
    expect(within(backups).getByRole("button", { name: "Restore from a backup…" })).toBeEnabled();
    expect(within(backups).getByRole("button", { name: "Delete all backups…" })).toBeEnabled();
    // Said by the fields themselves (components.css gives them the disabled look).
    expect(within(backups).getByLabelText("Keep the latest").closest(".hd-field")).toHaveAttribute(
      "data-disabled",
    );

    await user.click(within(backups).getByRole("checkbox", { name: "Make automatic backups" }));

    expect(within(backups).getByLabelText("Keep the latest")).toBeEnabled();
    expect(within(backups).getByRole("button", { name: "Change…" })).toBeEnabled();
  });
});

describe("DatabaseSettingsDialog: Save waits for a change (issue #34)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: DEFAULT_BACKUPS, available: true, backups: [] });
    vi.mocked(databasesService.updateBackupSettings)
      .mockReset()
      .mockResolvedValue({
        settings: settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }),
        existingBackups: null,
      });
    vi.mocked(databasesService.updateLockSettings)
      .mockReset()
      .mockResolvedValue(settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }));
  });

  const save = () => screen.getByRole("button", { name: "Save" });

  // 003 US5-4 (with no keyring there is nothing to change); issue #34
  it("is disabled until a field differs from what is saved, and again when it is put back", async () => {
    const user = userEvent.setup();
    renderSettings();
    expect(save()).toHaveAttribute("aria-disabled", "true");

    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    expect(save()).not.toHaveAttribute("aria-disabled");
    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    expect(save()).toHaveAttribute("aria-disabled", "true");

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "9");
    expect(save()).not.toHaveAttribute("aria-disabled");
    await user.clear(keep);
    await user.type(keep, "5");
    expect(save()).toHaveAttribute("aria-disabled", "true");

    await user.click(screen.getByRole("combobox", { name: "After" }));
    await user.click(screen.getByRole("option", { name: "30 minutes" }));
    expect(save()).not.toHaveAttribute("aria-disabled");
    await user.click(screen.getByRole("combobox", { name: "After" }));
    await user.click(screen.getByRole("option", { name: "10 minutes" }));
    expect(save()).toHaveAttribute("aria-disabled", "true");
  });

  it("notices a changed location", async () => {
    const user = userEvent.setup();
    renderSettings(status({ kind: "custom", path: "/media/usb/Backups", available: true }));
    expect(save()).toHaveAttribute("aria-disabled", "true");

    await user.click(screen.getByRole("button", { name: "Use the default" }));

    expect(save()).not.toHaveAttribute("aria-disabled");
  });

  it("does not submit with Enter while nothing differs", async () => {
    const user = userEvent.setup();
    const props = renderSettings();

    await user.click(screen.getByLabelText("Keep the latest"));
    await user.keyboard("{Enter}");

    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
    // Nor does it count as a save: the dialog stays as it is.
    expect(props.onSaved).not.toHaveBeenCalled();
    expect(props.onOpenChange).not.toHaveBeenCalled();
  });

  it("saves nothing and keeps nothing when Cancel is chosen after a change", async () => {
    const user = userEvent.setup();
    const props = renderSettings();

    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    // 014 FR-021a: a setting differs, so Cancel asks first.
    expect(props.onOpenChange).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Discard" }));

    expect(props.onOpenChange).toHaveBeenCalledWith(false);
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
  });
});

describe("DatabaseSettingsDialog: This computer (003 contracts/ui-databases.md §7, §8, issue #34)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: DEFAULT_BACKUPS, available: true, backups: [] });
    vi.mocked(databasesService.savePassphrase).mockReset();
    vi.mocked(databasesService.forgetSavedPassphrase).mockReset();
    vi.mocked(databasesService.updateBackupSettings)
      .mockReset()
      .mockResolvedValue({
        settings: settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }),
        existingBackups: null,
      });
    vi.mocked(databasesService.updateLockSettings)
      .mockReset()
      .mockResolvedValue(settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }));
  });

  function thisComputer() {
    return screen.getByRole("group", { name: "This computer" });
  }
  const remember = () =>
    within(thisComputer()).getByRole("checkbox", {
      name: "Remember the passphrase on this computer",
    });
  const save = () => screen.getByRole("button", { name: "Save" });
  const withKeyring = (saved = false) => ({
    ...status(),
    keyringAvailable: true,
    passphraseSaved: saved,
  });

  it("marks a staged Remember, and its revert drops the choice and asks nothing (014 FR-001, Edge Cases)", async () => {
    const user = userEvent.setup();
    renderSettings(withKeyring(false));

    await user.click(remember());
    expect(within(thisComputer()).getByText("Changed")).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: "Revert Remember the passphrase on this computer to “Not checked”",
      }),
    );
    expect(remember()).not.toBeChecked();
    expect(save()).toHaveAttribute("aria-disabled", "true");
    expect(databasesService.savePassphrase).not.toHaveBeenCalled();
  });

  /** Ticks Remember, clicks Save and answers the passphrase prompt that follows. */
  /** Ticks Remember and saves: the native dialog (the mocked command) says
   * what it gives away and asks for the passphrase (amended 2026-11-04). */
  async function remembering(user: ReturnType<typeof userEvent.setup>) {
    await user.click(remember());
    await user.click(save());
  }

  it("says the passphrase isn't remembered, and offers to remember it", () => {
    renderSettings(withKeyring());

    expect(
      within(thisComputer()).getByText(
        "Not remembered: the database asks for its passphrase each time it opens.",
      ),
    ).toBeInTheDocument();
    expect(remember()).not.toBeChecked();
  });

  it("only stages Remember when it is ticked: no prompt, nothing saved, and Save becomes available", async () => {
    const user = userEvent.setup();
    renderSettings(withKeyring());
    expect(save()).toHaveAttribute("aria-disabled", "true");

    await user.click(remember());

    expect(remember()).toBeChecked();
    expect(
      within(thisComputer()).getByText(
        "When you click Save, you'll be asked for the passphrase to remember it.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(databasesService.savePassphrase).not.toHaveBeenCalled();
    expect(save()).not.toHaveAttribute("aria-disabled");
  });

  it("asks for the passphrase in the native dialog only when Save is clicked, then closes", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.savePassphrase).mockResolvedValue({ passphraseSaved: true });
    const props = renderSettings(withKeyring());

    await user.click(remember());
    expect(databasesService.savePassphrase).not.toHaveBeenCalled();
    await user.click(save());

    // The native dialog says what saving it gives away (003 FR-017): the
    // page shows no confirmation and has no field of its own.
    await waitFor(() => expect(databasesService.savePassphrase).toHaveBeenCalledWith(SCOPE));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Passphrase")).not.toBeInTheDocument();
    await waitFor(() => expect(props.onPassphraseSavedChange).toHaveBeenCalled());
    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
    // Nothing else differed, so the settings were not sent again.
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
    expect(databasesService.updateLockSettings).not.toHaveBeenCalled();
    expect(props.onSaved).toHaveBeenCalled();
  });

  it("remembers the passphrase before it saves the other settings", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.savePassphrase).mockResolvedValue({ passphraseSaved: true });
    const props = renderSettings(withKeyring());

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "9");
    await remembering(user);

    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
    expect(vi.mocked(databasesService.savePassphrase).mock.invocationCallOrder[0]).toBeLessThan(
      vi.mocked(databasesService.updateBackupSettings).mock.invocationCallOrder[0],
    );
    expect(databasesService.updateBackupSettings).toHaveBeenCalledWith(
      SCOPE,
      expect.objectContaining({ keepCount: 9 }),
    );
  });

  it("returns to the form with nothing saved, and Remember still staged, when the dialog is canceled", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.savePassphrase).mockRejectedValue(
      new CommandFailure({ code: "PASSPHRASE_CANCELED", message: "No passphrase was entered." }),
    );
    const props = renderSettings(withKeyring());
    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "9");

    await remembering(user);

    await waitFor(() => expect(save()).not.toHaveAttribute("aria-disabled"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
    expect(props.onOpenChange).not.toHaveBeenCalled();
    expect(remember()).toBeChecked();
    expect(keep).toHaveValue("9");
  });

  it("saves nothing, and says so, when the keyring isn't there", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.savePassphrase).mockRejectedValue(
      new CommandFailure({ code: "KEYRING_UNAVAILABLE", message: "No keyring." }),
    );
    const props = renderSettings(withKeyring());

    await remembering(user);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Not available: this computer has no keyring service. Nothing was saved.",
    );
    expect(props.onPassphraseSavedChange).not.toHaveBeenCalled();
    expect(props.onOpenChange).not.toHaveBeenCalled();
  });

  it("says what was done when the passphrase is remembered but the settings then fail", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.savePassphrase).mockResolvedValue({ passphraseSaved: true });
    vi.mocked(databasesService.updateBackupSettings).mockRejectedValue(
      new CommandFailure({ code: "INTERNAL_ERROR", message: "The settings couldn't be saved." }),
    );
    const props = renderSettings(withKeyring());
    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "9");

    await remembering(user);

    const dialog = await screen.findByRole("dialog", { name: "Database settings" });
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "The settings couldn't be saved.",
    );
    expect(
      within(dialog).getByText("The passphrase is now remembered on this computer."),
    ).toBeInTheDocument();
    expect(props.onOpenChange).not.toHaveBeenCalled();
    // It is shown as it now is, and Save only has the settings left to save.
    expect(remember()).toBeChecked();
    expect(save()).not.toHaveAttribute("aria-disabled");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("shows a saved passphrase, and only stages forgetting it when it is unticked", async () => {
    const user = userEvent.setup();
    const props = renderSettings(withKeyring(true));

    expect(
      within(thisComputer()).getByText(
        "The passphrase is remembered on this computer: the database opens without asking for it.",
      ),
    ).toBeInTheDocument();
    expect(remember()).toBeChecked();
    expect(save()).toHaveAttribute("aria-disabled", "true");
    await user.click(remember());

    expect(remember()).not.toBeChecked();
    expect(
      within(thisComputer()).getByText(
        /The saved passphrase will be forgotten when you click Save/,
      ),
    ).toBeInTheDocument();
    expect(databasesService.forgetSavedPassphrase).not.toHaveBeenCalled();
    expect(save()).not.toHaveAttribute("aria-disabled");
    expect(props.onPassphraseSavedChange).not.toHaveBeenCalled();
  });

  it("leaves the saved passphrase alone when Cancel follows unticking", async () => {
    const user = userEvent.setup();
    const props = renderSettings(withKeyring(true));

    await user.click(remember());
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    // 014 FR-021a: the staged choice differs, so Cancel asks first.
    await user.click(await screen.findByRole("button", { name: "Discard" }));

    expect(props.onOpenChange).toHaveBeenCalledWith(false);
    expect(databasesService.forgetSavedPassphrase).not.toHaveBeenCalled();
    expect(props.onPassphraseSavedChange).not.toHaveBeenCalled();
  });

  it("is back to nothing staged, and Save disabled, when the choice is put back", async () => {
    const user = userEvent.setup();
    renderSettings(withKeyring(true));

    await user.click(remember());
    await user.click(remember());

    expect(save()).toHaveAttribute("aria-disabled", "true");
  });

  it("forgets the saved passphrase on Save, and closes", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.forgetSavedPassphrase).mockResolvedValue({
      passphraseSaved: false,
    });
    const props = renderSettings(withKeyring(true));

    await user.click(remember());
    await user.click(save());

    await waitFor(() => expect(databasesService.forgetSavedPassphrase).toHaveBeenCalledWith(SCOPE));
    await waitFor(() => expect(props.onPassphraseSavedChange).toHaveBeenCalled());
    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
  });

  it("forgets the passphrase before it saves the other settings", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.forgetSavedPassphrase).mockResolvedValue({
      passphraseSaved: false,
    });
    const props = renderSettings(withKeyring(true));

    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    await user.click(remember());
    await user.click(save());

    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
    expect(
      vi.mocked(databasesService.forgetSavedPassphrase).mock.invocationCallOrder[0],
    ).toBeLessThan(vi.mocked(databasesService.updateBackupSettings).mock.invocationCallOrder[0]);
  });

  it("saves nothing, and keeps forgetting staged, when the keyring can't forget it", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.forgetSavedPassphrase).mockRejectedValue(
      new CommandFailure({ code: "KEYRING_UNAVAILABLE", message: "No keyring." }),
    );
    const props = renderSettings(withKeyring(true));

    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    await user.click(remember());
    await user.click(save());

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The saved passphrase couldn't be forgotten: this computer's keyring isn't available. Nothing was saved.",
    );
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
    expect(props.onOpenChange).not.toHaveBeenCalled();
    expect(props.onPassphraseSavedChange).not.toHaveBeenCalled();
    expect(remember()).not.toBeChecked();
    expect(save()).not.toHaveAttribute("aria-disabled");
  });

  // 003 US5-4
  it("says when this computer has no keyring (003 FR-019)", () => {
    renderSettings({ ...status(), keyringAvailable: false });

    expect(
      within(thisComputer()).getByText("Not available: this computer has no keyring service."),
    ).toBeInTheDocument();
    expect(within(thisComputer()).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(thisComputer()).queryByRole("button")).not.toBeInTheDocument();
  });
});

describe("DatabaseSettingsDialog: Locking (003 contracts/ui-databases.md §7, FR-034, FR-036, FR-038)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: DEFAULT_BACKUPS, available: true, backups: [] });
    vi.mocked(databasesService.updateBackupSettings)
      .mockReset()
      .mockResolvedValue({
        settings: settings({
          kind: "default",
          path: DEFAULT_BACKUPS,
          available: true,
        }),
        existingBackups: null,
      });
    vi.mocked(databasesService.updateLockSettings).mockReset();
  });

  const locking = () => screen.getByRole("group", { name: "Locking" });

  /** Renders the dialog once its backups have been counted. */
  async function renderSettled(current: DatabaseStatus = status()) {
    const props = renderSettings(current);
    await screen.findByText("There are no backups yet.");
    return props;
  }

  it("comes after Backups and before Documents and This computer", async () => {
    await renderSettled();

    const sections = screen.getAllByRole("group");
    // 023 FR-013: Reviews follows Locking, as collection settings too.
    expect(sections.map((section) => section.querySelector("legend")?.textContent)).toEqual([
      "Backups",
      "Locking",
      "Reviews",
      // 040 FR-007: the database's photo answers, after Reviews.
      "Photos",
      "Documents",
      "This computer",
    ]);
  });

  it("offers the idle lock with its duration and says it also covers sleep", async () => {
    const user = userEvent.setup();
    renderSettings();

    const idle = within(locking()).getByRole("checkbox", {
      name: "Lock after a period without use",
    });
    expect(idle).toBeChecked();
    expect(
      within(locking()).getByText(
        "Also locks when the computer goes to sleep. Turning this off stops both.",
      ),
    ).toBeInTheDocument();
    const minutes = within(locking()).getByRole("combobox", { name: "After" });
    expect(minutes).toHaveTextContent("10 minutes");
    expect(minutes.closest(".hd-field")).toHaveClass("hd-field--third");

    await user.click(minutes);
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "1 minute",
      "2 minutes",
      "5 minutes",
      "10 minutes",
      "15 minutes",
      "30 minutes",
      "1 hour",
      "2 hours",
      "4 hours",
    ]);
  });

  it("enables the duration only while the idle lock is on", async () => {
    const user = userEvent.setup();
    renderSettings();

    await user.click(
      within(locking()).getByRole("checkbox", { name: "Lock after a period without use" }),
    );

    expect(within(locking()).getByRole("combobox", { name: "After" })).toBeDisabled();
  });

  it("saves the lock settings with Save", async () => {
    const user = userEvent.setup();
    const props = renderSettings({ ...status(), screenLockSupported: true });

    await user.click(within(locking()).getByRole("combobox", { name: "After" }));
    await user.click(screen.getByRole("option", { name: "30 minutes" }));
    await user.click(
      within(locking()).getByRole("checkbox", {
        name: "Lock when the computer's screen locks",
      }),
    );
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(databasesService.updateLockSettings).toHaveBeenCalledWith(SCOPE, {
        idleEnabled: true,
        idleMinutes: 30,
        onScreenLock: true,
      }),
    );
    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
  });

  it("shows the screen-lock option as unavailable where the screen lock isn't reported", async () => {
    await renderSettled();

    const onScreenLock = within(locking()).getByRole("checkbox", {
      name: "Lock when the computer's screen locks",
    });
    expect(onScreenLock).toBeDisabled();
    expect(onScreenLock).not.toBeChecked();
    expect(
      within(locking()).getByText(
        "Not available: this computer doesn't tell applications when the screen locks.",
      ),
    ).toBeInTheDocument();
  });

  it("states what locking does", async () => {
    await renderSettled();

    expect(locking()).toHaveTextContent(
      "Locking closes the database: its data is cleared from memory, opened document copies are deleted, a backup is made if one is due, and it's released for other computers.",
    );
    expect(locking()).not.toHaveTextContent("anyone using this computer account");
  });

  it("says a saved passphrase reopens a locked database (003 FR-036)", async () => {
    await renderSettled({ ...status(), passphraseSaved: true });

    expect(locking()).toHaveTextContent(
      "Because the passphrase is saved on this computer, anyone using this computer account can reopen the database after it locks.",
    );
  });
});

describe("DatabaseSettingsDialog: changing the location (003 contracts/ui-databases.md §7, FR-026, US3-4a, US3-4b)", () => {
  const USB = "/media/usb/Backups";
  const saved = (existingBackups: ExistingBackupsOutcome | null): BackupSettingsSaved => ({
    settings: settings({ kind: "custom", path: USB, available: true }),
    existingBackups,
  });
  const atOldLocation = () =>
    new CommandFailure({
      code: "BACKUPS_AT_OLD_LOCATION",
      message: "There are backups at the old location.",
      details: { folder: DEFAULT_BACKUPS, count: 3, totalBytes: 636_000_000 },
    });

  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({
        folder: DEFAULT_BACKUPS,
        available: true,
        backups: [backup(26), backup(25), backup(24)],
      });
    vi.mocked(databasesService.updateBackupSettings).mockReset();
    vi.mocked(databasesService.updateLockSettings)
      .mockReset()
      .mockResolvedValue(settings({ kind: "custom", path: USB, available: true }));
    vi.mocked(databasesService.onBackupsMoveProgress)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(databasesService.onBackupsDeleteProgress)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(databasesService.chooseBackupFolder).mockReset().mockResolvedValue(picked(USB));
  });

  /** Chooses the USB folder and a new number kept, then saves. */
  async function changeAndSave(user: ReturnType<typeof userEvent.setup>) {
    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "12");
    await user.click(screen.getByRole("button", { name: "Change…" }));
    await screen.findByText(USB);
    await user.click(screen.getByRole("button", { name: "Save" }));
  }

  // 003 US3-4a
  it("sends the backup settings first and holds back the lock settings until the question is answered", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(atOldLocation())
      .mockResolvedValueOnce(saved({ action: "move", movedCount: 3, leftBehind: null }));
    const props = renderSettings();

    await changeAndSave(user);
    const question = await screen.findByRole("dialog", { name: "Backups at the old location" });
    expect(question).toHaveTextContent(
      `3 backups of the database (${formatBytes(636_000_000)}) are in ${DEFAULT_BACKUPS}.`,
    );
    expect(databasesService.updateLockSettings).not.toHaveBeenCalled();

    await user.click(within(question).getByRole("button", { name: "Change location" }));

    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
    expect(databasesService.updateBackupSettings).toHaveBeenLastCalledWith(SCOPE, {
      enabled: true,
      keepCount: 12,
      location: { kind: "chosen", token: picked(USB).token },
      existingBackups: "move",
    });
    expect(databasesService.updateLockSettings).toHaveBeenCalled();
    expect(props.onSaved).toHaveBeenCalled();
    expect(await screen.findByText(`The backups were moved to ${USB}.`)).toBeInTheDocument();
  });

  it("says when the backups at the old location were deleted", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(atOldLocation())
      .mockResolvedValueOnce(saved({ action: "delete", deletedCount: 3 }));
    renderSettings();

    await changeAndSave(user);
    await user.click(await screen.findByRole("radio", { name: /Delete them/ }));
    await user.click(screen.getByRole("button", { name: "Change location" }));
    await user.click(screen.getByRole("button", { name: "Delete all backups" }));

    expect(
      await screen.findByText(`The backups at ${DEFAULT_BACKUPS} were deleted.`),
    ).toBeInTheDocument();
  });

  it("canceling the question saves nothing and puts the location back, keeping the other fields' input", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings).mockRejectedValueOnce(atOldLocation());
    const props = renderSettings();

    await changeAndSave(user);
    const question = await screen.findByRole("dialog", { name: "Backups at the old location" });
    await user.click(within(question).getByRole("button", { name: "Cancel" }));

    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Backups at the old location" }),
      ).not.toBeInTheDocument(),
    );
    const backups = screen.getByRole("group", { name: "Backups" });
    expect(within(backups).getByText(DEFAULT_BACKUPS)).toBeInTheDocument();
    expect(within(backups).getByText("(next to the database)")).toBeInTheDocument();
    expect(screen.getByLabelText("Keep the latest")).toHaveValue("12");
    expect(databasesService.updateBackupSettings).toHaveBeenCalledTimes(1);
    expect(databasesService.updateLockSettings).not.toHaveBeenCalled();
    expect(props.onSaved).not.toHaveBeenCalled();
    expect(props.onOpenChange).not.toHaveBeenCalled();
  });

  it("warns when the old location can't be reached, and Continue leaves its backups", async () => {
    const user = userEvent.setup();
    const old = "/media/old-usb/Backups";
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(
        new CommandFailure({
          code: "OLD_BACKUP_LOCATION_UNAVAILABLE",
          message: "The old backup location can't be reached.",
          details: { folder: old },
        }),
      )
      .mockResolvedValueOnce(saved({ action: "leave" }));
    const props = renderSettings(status({ kind: "custom", path: old, available: false }));

    await changeAndSave(user);
    const warning = await screen.findByRole("alertdialog", {
      name: "The old backup location isn't available",
    });
    expect(warning).toHaveTextContent(
      `${old} can't be reached from this computer, so any backups there can't be moved or deleted from here. If you continue, they stay there, and HoploDex no longer manages them.`,
    );
    expect(within(warning).getByRole("button", { name: "Continue" })).not.toHaveClass(
      "hd-button--danger",
    );
    await user.click(within(warning).getByRole("button", { name: "Continue" }));

    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
    expect(databasesService.updateBackupSettings).toHaveBeenLastCalledWith(
      SCOPE,
      expect.objectContaining({ existingBackups: "leave" }),
    );
  });

  it("canceling the unreachable-location warning puts the location back", async () => {
    const user = userEvent.setup();
    const old = "/media/old-usb/Backups";
    vi.mocked(databasesService.updateBackupSettings).mockRejectedValueOnce(
      new CommandFailure({
        code: "OLD_BACKUP_LOCATION_UNAVAILABLE",
        message: "The old backup location can't be reached.",
        details: { folder: old },
      }),
    );
    renderSettings(status({ kind: "custom", path: old, available: false }));

    await changeAndSave(user);
    const warning = await screen.findByRole("alertdialog");
    await user.click(within(warning).getByRole("button", { name: "Cancel" }));

    const backups = screen.getByRole("group", { name: "Backups" });
    await waitFor(() => expect(within(backups).getByText(old)).toBeInTheDocument());
    expect(databasesService.updateLockSettings).not.toHaveBeenCalled();
  });

  it("keeps the settings open with a warning when a move left some behind", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(atOldLocation())
      .mockResolvedValueOnce(
        saved({
          action: "move",
          movedCount: 2,
          leftBehind: { count: 1, folder: DEFAULT_BACKUPS, reason: "nameTaken" },
        }),
      );
    const props = renderSettings();

    await changeAndSave(user);
    await user.click(await screen.findByRole("button", { name: "Change location" }));

    const settingsDialog = screen.getByRole("dialog", { name: "Database settings" });
    const banner = await within(settingsDialog).findByRole("status");
    expect(banner).toHaveTextContent(
      `2 backups were moved. 1 is still in ${DEFAULT_BACKUPS} because a backup with the same name is already in ${USB}. HoploDex no longer manages it there.`,
    );
    expect(banner).toHaveClass("hd-banner");
    expect(banner).not.toHaveClass("hd-banner--error");
    expect(props.onSaved).toHaveBeenCalled();
    expect(props.onOpenChange).not.toHaveBeenCalled();
    expect(databasesService.updateLockSettings).toHaveBeenCalled();
  });

  it("saves the location it kept open on as the current one, not the folder's spent choice, on the next Save", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(atOldLocation())
      .mockResolvedValueOnce(
        saved({
          action: "move",
          movedCount: 2,
          leftBehind: { count: 1, folder: DEFAULT_BACKUPS, reason: "nameTaken" },
        }),
      )
      .mockResolvedValueOnce(saved(null));
    renderSettings();

    await changeAndSave(user);
    await user.click(await screen.findByRole("button", { name: "Change location" }));
    const settingsDialog = screen.getByRole("dialog", { name: "Database settings" });
    await within(settingsDialog).findByRole("status");

    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "7");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(databasesService.updateBackupSettings).toHaveBeenCalledTimes(3));
    expect(databasesService.updateBackupSettings).toHaveBeenLastCalledWith(SCOPE, {
      enabled: true,
      keepCount: 7,
      location: { kind: "current" },
    });
  });

  it("still shows the default as saved, with nothing to save, when a move to it left some behind", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(atOldLocation())
      .mockResolvedValueOnce({
        settings: settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }),
        existingBackups: {
          action: "move",
          movedCount: 2,
          leftBehind: { count: 1, folder: USB, reason: "nameTaken" },
        },
      });
    const props = {
      onOpenChange: vi.fn(),
      onSaved: vi.fn(),
      onRestore: vi.fn(),
      onPassphraseSavedChange: vi.fn(),
    };
    const shown = (current: DatabaseStatus) => (
      <ToastProvider>
        <DatabaseSettingsDialog open status={current} {...props} />
      </ToastProvider>
    );
    const { rerender } = render(shown(status({ kind: "custom", path: USB, available: true })));

    await user.click(screen.getByRole("button", { name: "Use the default" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await user.click(await screen.findByRole("button", { name: "Change location" }));
    const settingsDialog = screen.getByRole("dialog", { name: "Database settings" });
    await within(settingsDialog).findByRole("status");
    // As the database menu does once the settings are saved.
    rerender(shown(status()));

    const backups = screen.getByRole("group", { name: "Backups" });
    expect(within(backups).getByText("(next to the database)")).toBeInTheDocument();
    expect(within(backups).getByRole("button", { name: "Use the default" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Save" })).toHaveAttribute("aria-disabled", "true");
  });

  it.each([
    ["locationUnavailable", `because ${USB} became unavailable`],
    ["insufficientSpace", "because there wasn't enough space there"],
    ["io", "because of an error"],
  ] as const)("says a move stopped by %s left some behind", async (reason, because) => {
    const user = userEvent.setup();
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(atOldLocation())
      .mockResolvedValueOnce(
        saved({
          action: "move",
          movedCount: 1,
          leftBehind: { count: 2, folder: DEFAULT_BACKUPS, reason },
        }),
      );
    renderSettings();

    await changeAndSave(user);
    await user.click(await screen.findByRole("button", { name: "Change location" }));

    expect(
      await screen.findByText(
        `1 backup was moved. 2 are still in ${DEFAULT_BACKUPS} ${because}. HoploDex no longer manages them there.`,
      ),
    ).toBeInTheDocument();
  });

  it("shows the move's progress from the backend", async () => {
    const user = userEvent.setup();
    let progress: (value: BackupProgress) => void = () => {};
    vi.mocked(databasesService.onBackupsMoveProgress).mockImplementation((handler) => {
      progress = handler;
      return () => {};
    });
    vi.mocked(databasesService.updateBackupSettings)
      .mockRejectedValueOnce(atOldLocation())
      .mockReturnValueOnce(new Promise(() => {}));
    renderSettings();

    await changeAndSave(user);
    await user.click(await screen.findByRole("button", { name: "Change location" }));
    act(() => progress({ processed: 636_000_000, total: 1_272_000_000, showNow: true }));

    expect(screen.getByRole("progressbar", { name: "Moving the backups" })).toHaveAttribute(
      "aria-valuenow",
      "636000000",
    );
  });
});

describe("DatabaseSettingsDialog: Documents (007 contracts/ui-document-preview.md §5, US3)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: DEFAULT_BACKUPS, available: true, backups: [] });
    vi.mocked(databasesService.updateBackupSettings).mockReset();
    vi.mocked(databasesService.updateLockSettings).mockReset();
  });

  const documents = () => screen.getByRole("group", { name: "Documents" });
  const control = () => within(documents()).getByRole("radiogroup", { name: "Open documents" });
  const preview = () => within(control()).getByRole("radio", { name: "Preview in HoploDex" });
  const external = () => within(control()).getByRole("radio", { name: "Open in another app" });

  function deferred<T>() {
    let resolve!: (value: T) => void;
    const promise = new Promise<T>((res) => {
      resolve = res;
    });
    return { promise, resolve };
  }

  it("is a Documents fieldset after the database's own settings and before This computer, with the hint", () => {
    renderSettings();

    const legends = screen
      .getAllByRole("group")
      .map((section) => section.querySelector("legend")?.textContent);
    // Locking, 023's Reviews, then 040's Photos: all the database's.
    expect(legends.indexOf("Documents")).toBe(legends.indexOf("Photos") + 1);
    expect(legends.indexOf("This computer")).toBe(legends.indexOf("Documents") + 1);
    expect(documents()).toHaveTextContent(
      "Applies to every database on this computer. Saved for this computer as soon as you choose.",
    );
  });

  // 007 US3-1
  it("offers Preview in HoploDex and Open in another app, at Preview by default (007 US3-1)", () => {
    renderSettings();

    expect(within(control()).getAllByRole("radio")).toHaveLength(2);
    expect(preview()).toBeChecked();
    expect(external()).not.toBeChecked();
  });

  it("shows the setting this computer has", async () => {
    vi.mocked(mediaService.getDocumentOpening).mockResolvedValue("external");
    await loadDocumentOpening();
    renderSettings();

    expect(external()).toBeChecked();
    expect(preview()).not.toBeChecked();
  });

  it("calls setDocumentOpening for Open in another app, showing the old value as pending while the dialog is up", async () => {
    const user = userEvent.setup();
    const answer = deferred<{ changed: boolean }>();
    vi.mocked(mediaService.setDocumentOpening).mockReturnValue(answer.promise);
    renderSettings();

    await user.click(external());

    expect(mediaService.setDocumentOpening).toHaveBeenCalledTimes(1);
    expect(mediaService.setDocumentOpening).toHaveBeenCalledWith("external");
    expect(control()).toHaveAttribute("aria-busy", "true");
    expect(preview()).toBeChecked();
    expect(external()).not.toBeChecked();

    await act(async () => answer.resolve({ changed: true }));

    await waitFor(() => expect(external()).toBeChecked());
    expect(preview()).not.toBeChecked();
    expect(control()).not.toHaveAttribute("aria-busy", "true");
  });

  it("stays at Preview in HoploDex when the confirmation is canceled ({ changed: false })", async () => {
    const user = userEvent.setup();
    vi.mocked(mediaService.setDocumentOpening).mockResolvedValue({ changed: false });
    renderSettings();

    await user.click(external());

    await waitFor(() => expect(control()).not.toHaveAttribute("aria-busy", "true"));
    expect(mediaService.setDocumentOpening).toHaveBeenCalledWith("external");
    expect(preview()).toBeChecked();
    expect(external()).not.toBeChecked();
  });

  // 007 US3-6
  it("changes back to Preview in HoploDex at once, with setDocumentOpening('preview')", async () => {
    const user = userEvent.setup();
    vi.mocked(mediaService.getDocumentOpening).mockResolvedValue("external");
    await loadDocumentOpening();
    vi.mocked(mediaService.setDocumentOpening).mockResolvedValue({ changed: true });
    renderSettings();

    await user.click(preview());

    expect(mediaService.setDocumentOpening).toHaveBeenCalledWith("preview");
    await waitFor(() => expect(preview()).toBeChecked());
    expect(external()).not.toBeChecked();
  });

  it("saves both choices at once, without the dialog's Save, and leaves the dialog open and the database's settings alone", async () => {
    const user = userEvent.setup();
    vi.mocked(mediaService.setDocumentOpening).mockResolvedValue({ changed: true });
    const props = renderSettings();

    await user.click(external());
    await waitFor(() => expect(external()).toBeChecked());
    await user.click(preview());
    await waitFor(() => expect(preview()).toBeChecked());

    expect(vi.mocked(mediaService.setDocumentOpening).mock.calls).toEqual([
      ["external"],
      ["preview"],
    ]);
    expect(databasesService.updateBackupSettings).not.toHaveBeenCalled();
    expect(databasesService.updateLockSettings).not.toHaveBeenCalled();
    expect(props.onSaved).not.toHaveBeenCalled();
    expect(props.onOpenChange).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog", { name: "Database settings" })).toBeInTheDocument();
  });

  it("keeps the choice after Cancel: it was never the dialog's to take back", async () => {
    const user = userEvent.setup();
    vi.mocked(mediaService.setDocumentOpening).mockResolvedValue({ changed: true });
    renderSettings();

    await user.click(external());
    await waitFor(() => expect(external()).toBeChecked());
    await user.click(screen.getByRole("button", { name: "Cancel" }));

    // Nothing was undone: the setting is the store's, not the form's.
    expect(mediaService.setDocumentOpening).toHaveBeenCalledTimes(1);
    expect(external()).toBeChecked();
  });
});

describe("014 US1 - See Which Fields I Have Changed (Database settings)", () => {
  it("compares Keep the latest as the number it saves (014 FR-002)", async () => {
    const user = userEvent.setup();
    renderSettings();
    const keep = screen.getByLabelText("Keep the latest");
    const saved = (keep as HTMLInputElement).value;
    await user.clear(keep);
    await user.type(keep, `0${saved}`);
    expect(screen.queryByText("Changed")).not.toBeInTheDocument();
    await user.clear(keep);
    await user.type(keep, String(Number(saved) + 1));
    expect(screen.getByText("Changed")).toBeInTheDocument();
  });
});

describe("014 US2 - Put One Field Back to Its Saved Value (Database settings)", () => {
  it("reverting Make automatic backups puts back the count it enabled (014 FR-012)", async () => {
    const user = userEvent.setup();
    const base = status();
    const off = {
      ...base,
      settings: { ...base.settings, backups: { ...base.settings.backups, enabled: false } },
    };
    renderSettings(off);
    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "9");
    await user.click(screen.getByRole("button", { name: /^Revert Make automatic backups to/ }));
    expect(keep).toHaveValue(String(base.settings.backups.keepCount));
    expect(screen.queryByText("Changed")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save" })).toHaveAttribute("aria-disabled", "true");
  });

  it("reverting Lock after a period without use puts back the duration it enabled (014 FR-012)", async () => {
    const user = userEvent.setup();
    const off = {
      ...status(),
      settings: { ...status().settings, lock: { ...status().settings.lock, idleEnabled: false } },
    };
    renderSettings(off);
    await user.click(screen.getByRole("checkbox", { name: "Lock after a period without use" }));
    await user.click(screen.getByRole("combobox", { name: /^After/ }));
    const options = await screen.findAllByRole("option");
    const other = options.find((o) => o.getAttribute("aria-selected") !== "true")!;
    await user.click(other);
    await user.click(
      screen.getByRole("button", { name: /^Revert Lock after a period without use to/ }),
    );
    expect(screen.queryByText("Changed")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save" })).toHaveAttribute("aria-disabled", "true");
  });
});

describe("014 US3 - Save Only When There Is Something to Save (Database settings)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: DEFAULT_BACKUPS, available: true, backups: [] });
    vi.mocked(databasesService.updateBackupSettings)
      .mockReset()
      .mockResolvedValue({ settings: status().settings, existingBackups: null });
    vi.mocked(databasesService.updateLockSettings).mockReset().mockResolvedValue(status().settings);
  });
  const save = () => screen.getByRole("button", { name: "Save" });

  it("neither marks nor saves a count that unticked backups disable (014 FR-005, FR-012, FR-014)", async () => {
    const user = userEvent.setup();
    renderSettings();
    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "7");
    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    expect(screen.getAllByText("Changed")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /^Revert Keep the latest/ })).toBeNull();
    await user.click(save());
    await waitFor(() =>
      expect(databasesService.updateBackupSettings).toHaveBeenCalledWith(SCOPE, {
        enabled: false,
        keepCount: 5,
        location: { kind: "default" },
      }),
    );
  });

  it("has nothing to save when backups are ticked, the count edited and backups unticked again (014 FR-005)", async () => {
    const user = userEvent.setup();
    const base = status();
    renderSettings({
      ...base,
      settings: { ...base.settings, backups: { ...base.settings.backups, enabled: false } },
    });
    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    const keep = screen.getByLabelText("Keep the latest");
    await user.clear(keep);
    await user.type(keep, "9");
    await user.click(screen.getByRole("checkbox", { name: "Make automatic backups" }));
    expect(screen.queryByText("Changed")).not.toBeInTheDocument();
    expect(save()).toHaveAttribute("aria-disabled", "true");
  });

  it("neither marks nor saves a duration that the unticked idle lock disables (014 FR-005, FR-012, FR-014)", async () => {
    const user = userEvent.setup();
    renderSettings();
    await user.click(screen.getByRole("combobox", { name: /^After/ }));
    await user.click(screen.getByRole("option", { name: "30 minutes" }));
    await user.click(screen.getByRole("checkbox", { name: "Lock after a period without use" }));
    expect(screen.getAllByText("Changed")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /^Revert After/ })).toBeNull();
    await user.click(save());
    await waitFor(() =>
      expect(databasesService.updateLockSettings).toHaveBeenCalledWith(SCOPE, {
        idleEnabled: false,
        idleMinutes: 10,
        onScreenLock: false,
      }),
    );
  });
});

// 023 FR-013 (023 contracts/ui-review-dates.md §7).
describe("DatabaseSettingsDialog: Reviews (023 US4)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: DEFAULT_BACKUPS, available: true, backups: [] });
    vi.mocked(databasesService.updateBackupSettings)
      .mockReset()
      .mockResolvedValue({
        settings: settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }),
        existingBackups: null,
      });
    vi.mocked(databasesService.updateLockSettings)
      .mockReset()
      .mockResolvedValue(settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }));
    vi.mocked(databasesService.updateReviewSettings)
      .mockReset()
      .mockResolvedValue({
        ...settings({ kind: "default", path: DEFAULT_BACKUPS, available: true }),
        review: { valueMonths: 24, verificationMonths: 6 },
      });
  });

  const reviews = () => screen.getByRole("group", { name: "Reviews" });

  it("shows both periods, a year to start with, each offering the six periods (023 US4-1)", async () => {
    const user = userEvent.setup();
    renderSettings();
    await screen.findByText("There are no backups yet.");

    const value = within(reviews()).getByRole("combobox", { name: "A value is out of date after" });
    expect(value).toHaveTextContent("1 year");
    expect(
      within(reviews()).getByRole("combobox", { name: /^An item is due for a check after/ }),
    ).toHaveTextContent("1 year");
    await user.click(value);
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual([
      "3 months",
      "6 months",
      "1 year",
      "2 years",
      "3 years",
      "5 years",
    ]);
  });

  it("saves the periods with Save, marking each change until then (023 US4-2, 014 FR-001)", async () => {
    const user = userEvent.setup();
    const props = renderSettings();
    await screen.findByText("There are no backups yet.");

    await user.click(
      within(reviews()).getByRole("combobox", { name: "A value is out of date after" }),
    );
    await user.click(screen.getByRole("option", { name: "2 years" }));
    await user.click(
      within(reviews()).getByRole("combobox", { name: /^An item is due for a check after/ }),
    );
    await user.click(screen.getByRole("option", { name: "6 months" }));
    expect(within(reviews()).getAllByText("Changed")).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(databasesService.updateReviewSettings).toHaveBeenCalledWith(SCOPE, {
        valueMonths: 24,
        verificationMonths: 6,
      }),
    );
    await waitFor(() =>
      expect(props.onSaved).toHaveBeenCalledWith(
        expect.objectContaining({ review: { valueMonths: 24, verificationMonths: 6 } }),
      ),
    );
  });

  it("doesn't save the periods when they didn't change", async () => {
    const user = userEvent.setup();
    renderSettings();
    await screen.findByText("There are no backups yet.");
    await user.click(screen.getByRole("checkbox", { name: "Lock after a period without use" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(databasesService.updateLockSettings).toHaveBeenCalled());
    expect(databasesService.updateReviewSettings).not.toHaveBeenCalled();
  });
});
