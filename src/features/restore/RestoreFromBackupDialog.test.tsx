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
  render(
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
  return { onRestored };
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
    vi.mocked(restoreService.openRestoreSource)
      .mockReset()
      .mockResolvedValue({ sourceId: 1, madeAt: BACKUP.madeAt, sizeBytes: 1, upgraded: false });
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
});
