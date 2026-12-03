import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SessionScopeWrapper } from "../../test/sessionScope";
import * as databasesService from "../databases/databasesService";
import { RestoreFromBackupDialog } from "./RestoreFromBackupDialog";
import type { RestoreFromBackupDialogProps } from "./RestoreFromBackupDialog";
import * as restoreService from "./restoreService";
import type { RestoreComparison } from "./types";

vi.mock("../databases/databasesService");
vi.mock("./restoreService");

const BACKUP = {
  path: "/b/Mine 2026-11-03 090000 3fa2c9d1.hoplodex",
  fileName: "Mine 2026-11-03 090000 3fa2c9d1.hoplodex",
  madeAt: "2026-11-03T09:00:00",
  sizeBytes: 400_000,
  beforeUpgradeTo: null,
};

const COMPARISON: RestoreComparison = {
  kind: "firearm",
  mode: "changed",
  heldInBackup: true,
  label: "Colt Python",
  differences: [
    {
      key: "field:notes",
      section: "field",
      label: "Notes",
      now: "overwritten",
      backup: "original",
      chosenAtFirst: false,
      backupId: null,
      sizeBytes: null,
    },
  ],
  staying: [],
  insuranceQuestion: null,
  notes: [],
  fields: [],
  nicknameTaken: false,
  refusal: null,
};

function renderDialog(props: Partial<RestoreFromBackupDialogProps> = {}) {
  const onRestored = vi.fn();
  const { unmount } = render(
    <SessionScopeWrapper>
      <RestoreFromBackupDialog
        open
        onOpenChange={vi.fn()}
        subject={{ kind: "firearm", id: 5, name: "Colt Python" }}
        onRestored={onRestored}
        {...props}
      />
    </SessionScopeWrapper>,
  );
  return { onRestored, unmount };
}

describe("RestoreFromBackupDialog (031 US1)", () => {
  beforeEach(() => {
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: "/b", available: true, backups: [BACKUP] });
    vi.mocked(restoreService.onRestoreSourceProgress)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(restoreService.onRestoreSourcesClosed)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(restoreService.closeRestoreSources).mockReset().mockResolvedValue(undefined);
    vi.mocked(restoreService.openRestoreSource).mockReset().mockResolvedValue({
      sourceId: 1,
      madeAt: BACKUP.madeAt,
      sizeBytes: 1,
      upgraded: false,
      origin: "backup",
      name: "Mine",
      closedSourceIds: [],
    });
    vi.mocked(restoreService.compareRestore).mockReset().mockResolvedValue(COMPARISON);
    vi.mocked(restoreService.applyRestore)
      .mockReset()
      .mockResolvedValue({ recordId: 5, kind: "firearm", restored: { fields: 1 } });
    vi.mocked(restoreService.listRestoreDeleted).mockReset();
  });

  it("opens a listed backup, compares, and restores only what is chosen after a confirmation", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    const { onRestored } = renderDialog({ onOpenChange });

    await user.click(await screen.findByRole("radio", { name: /November 3, 2026|2026/ }));
    await user.click(screen.getByRole("button", { name: "Open" }));
    expect(restoreService.openRestoreSource).toHaveBeenCalledWith(expect.anything(), BACKUP.path);
    await screen.findByRole("table");
    const restore = screen.getByRole("button", { name: "Restore" });
    expect(restore).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: "Restore Notes" }));
    await user.click(restore);
    const confirm = await screen.findByRole("alertdialog");
    await user.click(within(confirm).getByRole("button", { name: "Restore" }));

    await waitFor(() => expect(restoreService.applyRestore).toHaveBeenCalled());
    expect(restoreService.applyRestore).toHaveBeenCalledWith(
      expect.anything(),
      expect.objectContaining({
        sourceId: 1,
        target: { kind: "firearm", recordId: 5 },
        chosenKeys: ["field:notes"],
        confirmed: true,
      }),
    );
    expect(onRestored).toHaveBeenCalled();
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("shows a refusal from opening a backup and keeps the list", async () => {
    vi.mocked(restoreService.openRestoreSource).mockRejectedValue(
      Object.assign(new Error("That file is not a backup or copy of this database."), {}),
    );
    const user = userEvent.setup();
    renderDialog();

    await user.click(await screen.findByRole("radio", { name: /2026/ }));
    await user.click(screen.getByRole("button", { name: "Open" }));

    await screen.findByRole("alert");
    expect(screen.getByRole("button", { name: "Open" })).toBeInTheDocument();
  });

  it("lists what was deleted from the Database menu's entry, with no per-page record", async () => {
    vi.mocked(restoreService.listRestoreDeleted).mockResolvedValue({
      firearms: [{ backupId: 9, label: "Ruger 10/22", photoCount: 2, documentCount: 1 }],
      accessories: [],
      policies: [],
    });
    const user = userEvent.setup();
    renderDialog({ subject: undefined });

    await user.click(await screen.findByRole("radio", { name: /2026/ }));
    await user.click(screen.getByRole("button", { name: "Open" }));

    await screen.findByText(/Ruger 10\/22/);
    expect(screen.getByRole("button", { name: "Restore…" })).toBeInTheDocument();
  });
  it("drops the previous backup's deleted list when another backup is opened, even if the new list fails", async () => {
    const older = {
      ...BACKUP,
      path: "/b/Mine 2026-10-01 090000 3fa2c9d1.hoplodex",
      fileName: "Mine 2026-10-01 090000 3fa2c9d1.hoplodex",
      madeAt: "2026-10-01T09:00:00",
    };
    vi.mocked(databasesService.listBackups).mockResolvedValue({
      folder: "/b",
      available: true,
      backups: [BACKUP, older],
    });
    vi.mocked(restoreService.openRestoreSource)
      .mockResolvedValueOnce({
        sourceId: 1,
        madeAt: BACKUP.madeAt,
        sizeBytes: 1,
        upgraded: false,
        origin: "backup",
        name: "Mine",
        closedSourceIds: [],
      })
      .mockResolvedValueOnce({
        sourceId: 2,
        madeAt: older.madeAt,
        sizeBytes: 1,
        upgraded: false,
        origin: "backup",
        name: "Mine",
        closedSourceIds: [],
      });
    vi.mocked(restoreService.listRestoreDeleted)
      .mockResolvedValueOnce({
        firearms: [{ backupId: 9, label: "Ruger 10/22", photoCount: 0, documentCount: 0 }],
        accessories: [],
        policies: [],
      })
      .mockRejectedValueOnce(new Error("That backup can't be read."));
    const user = userEvent.setup();
    renderDialog({ subject: undefined });

    await user.click((await screen.findAllByRole("radio"))[0]!);
    await user.click(screen.getByRole("button", { name: "Open" }));
    await screen.findByText(/Ruger 10\/22/);
    await user.click(screen.getByRole("button", { name: "Choose another backup" }));
    await user.click(screen.getAllByRole("radio")[1]!);
    await user.click(screen.getByRole("button", { name: "Open" }));

    await screen.findByRole("alert");
    expect(screen.queryByText(/Ruger 10\/22/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Restore…" })).not.toBeInTheDocument();
  });

  it("drops a backup the backend closed to make room, says so, and opens it again when chosen", async () => {
    const older = {
      ...BACKUP,
      path: "/b/Mine 2026-10-01 090000 3fa2c9d1.hoplodex",
      fileName: "Mine 2026-10-01 090000 3fa2c9d1.hoplodex",
      madeAt: "2026-10-01T09:00:00",
    };
    vi.mocked(databasesService.listBackups).mockResolvedValue({
      folder: "/b",
      available: true,
      backups: [BACKUP, older],
    });
    vi.mocked(restoreService.openRestoreSource)
      .mockReset()
      .mockResolvedValueOnce({
        sourceId: 1,
        madeAt: BACKUP.madeAt,
        sizeBytes: 1,
        upgraded: false,
        origin: "backup",
        name: "Mine",
        closedSourceIds: [],
      })
      .mockResolvedValueOnce({
        sourceId: 2,
        madeAt: older.madeAt,
        sizeBytes: 1,
        upgraded: false,
        origin: "backup",
        name: "Mine",
        closedSourceIds: [1],
      })
      .mockResolvedValueOnce({
        sourceId: 3,
        madeAt: BACKUP.madeAt,
        sizeBytes: 1,
        upgraded: false,
        origin: "backup",
        name: "Mine",
        closedSourceIds: [],
      });
    vi.mocked(restoreService.listRestoreDeleted).mockResolvedValue({
      firearms: [],
      accessories: [],
      policies: [],
    });
    const user = userEvent.setup();
    renderDialog({ subject: undefined });

    await user.click((await screen.findAllByRole("radio"))[0]!);
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Choose another backup" }));
    await user.click(screen.getAllByRole("radio")[1]!);
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Choose another backup" }));

    expect(screen.getByText(/the one used least recently was closed/)).toBeInTheDocument();
    expect(screen.getAllByText(/\(open\)/)).toHaveLength(1);
    await user.click(screen.getAllByRole("radio")[0]!);
    await user.click(screen.getByRole("button", { name: "Open" }));
    expect(restoreService.openRestoreSource).toHaveBeenCalledTimes(3);
    expect(restoreService.openRestoreSource).toHaveBeenLastCalledWith(
      expect.anything(),
      BACKUP.path,
    );
  });

  it("closes the opened backups when the window goes away, and a new window starts with none", async () => {
    const user = userEvent.setup();
    const { unmount } = renderDialog();
    await user.click(await screen.findByRole("radio", { name: /2026/ }));
    await user.click(screen.getByRole("button", { name: "Open" }));
    await screen.findByRole("table");
    expect(restoreService.closeRestoreSources).not.toHaveBeenCalled();

    unmount();
    expect(restoreService.closeRestoreSources).toHaveBeenCalledTimes(1);

    renderDialog();
    await screen.findByRole("radio", { name: /2026/ });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(restoreService.compareRestore).toHaveBeenCalledTimes(1);
  });
  it("restores a deleted firearm whose nickname is taken with no nickname when the field is left empty", async () => {
    vi.mocked(restoreService.listRestoreDeleted).mockResolvedValue({
      firearms: [{ backupId: 9, label: "Ruger 10/22", photoCount: 0, documentCount: 0 }],
      accessories: [],
      policies: [],
    });
    vi.mocked(restoreService.compareRestore).mockResolvedValue({
      ...COMPARISON,
      mode: "deleted",
      differences: [],
      fields: [{ label: "Notes", value: "kept notes" }],
      nicknameTaken: true,
    });
    const user = userEvent.setup();
    renderDialog({ subject: undefined });

    await user.click(await screen.findByRole("radio", { name: /2026/ }));
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.click(await screen.findByRole("button", { name: "Restore…" }));
    await screen.findByRole("textbox", { name: "Nickname" });
    await user.click(screen.getByRole("button", { name: "Restore" }));

    await waitFor(() => expect(restoreService.applyRestore).toHaveBeenCalled());
    expect(restoreService.applyRestore).toHaveBeenCalledWith(
      expect.anything(),
      expect.objectContaining({ answers: { nickname: "" } }),
    );
  });
});
