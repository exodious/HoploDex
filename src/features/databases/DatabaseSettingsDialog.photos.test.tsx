import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render, TEST_SESSION_ID } from "../../test/sessionScope";
import { ToastProvider } from "../../components";
import { loadDocumentOpening } from "../media/documentOpening";
import * as mediaService from "../media/mediaService";
import { DatabaseSettingsDialog } from "./DatabaseSettingsDialog";
import * as databasesService from "./databasesService";
import type { CollectionSettings, DatabaseStatus } from "./types";

// 040 US5: Database settings shows both photo questions, marks the unanswered
// ones and can answer them before the first photo.

vi.mock("./databasesService");
vi.mock("../media/mediaService");

const SCOPE = expect.objectContaining({ id: TEST_SESSION_ID });
const FOLDER = "/home/sam/Documents/HoploDex";

interface Photos {
  size: "full" | "smaller" | null;
  details: "keep" | "removeLocation" | "remove" | null;
}

function settings(photos: Photos): CollectionSettings & { photos: Photos } {
  return {
    backups: {
      enabled: true,
      keepCount: 5,
      location: { kind: "default", path: `${FOLDER}/HoploDex backups`, available: true },
    },
    lock: { idleEnabled: true, idleMinutes: 10, onScreenLock: false },
    review: { valueMonths: 12, verificationMonths: 12 },
    photos,
  };
}

function status(photos: Photos): DatabaseStatus {
  return {
    sessionId: 1,
    path: `${FOLDER}/Main collection.hoplodex`,
    name: "Main collection",
    passphraseSaved: false,
    keyringAvailable: false,
    screenLockSupported: false,
    flatpak: false,
    settings: settings(photos),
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

function renderSettings(photos: Photos) {
  const props = {
    onOpenChange: vi.fn(),
    onSaved: vi.fn(),
    onRestore: vi.fn(),
    onPassphraseSavedChange: vi.fn(),
  };
  render(
    <ToastProvider>
      <DatabaseSettingsDialog open status={status(photos)} {...props} />
    </ToastProvider>,
  );
  return props;
}

const radio = (name: RegExp) => screen.getByRole("radio", { name });
const save = () => screen.getByRole("button", { name: "Save" });
const group = (name: string) => screen.getByRole("radiogroup", { name });

beforeEach(async () => {
  vi.mocked(mediaService.getDocumentOpening).mockReset().mockResolvedValue("preview");
  await loadDocumentOpening();
  const unanswered = settings({ size: null, details: null });
  vi.mocked(databasesService.listBackups)
    .mockReset()
    .mockResolvedValue({ folder: FOLDER, available: true, backups: [] });
  vi.mocked(databasesService.onBackupsDeleteProgress)
    .mockReset()
    .mockReturnValue(() => {});
  vi.mocked(databasesService.updateBackupSettings)
    .mockReset()
    .mockResolvedValue({ settings: unanswered, existingBackups: null });
  vi.mocked(databasesService.updateLockSettings).mockReset().mockResolvedValue(unanswered);
  vi.mocked(databasesService.updatePhotoSettings)
    .mockReset()
    .mockResolvedValue(settings({ size: "smaller", details: null }));
});

describe("DatabaseSettingsDialog: how the database stores photos (040 US5)", () => {
  // 040 US5-1, FR-007, FR-008.
  it("marks unanswered questions and saves an answer", async () => {
    const user = userEvent.setup();
    const props = renderSettings({ size: null, details: null });

    expect(screen.getAllByText("Not chosen yet")).toHaveLength(2);
    for (const name of ["Photo size", "Details saved inside photos"]) {
      for (const choice of within(group(name)).getAllByRole("radio")) {
        expect(choice).not.toBeChecked();
      }
    }
    expect(save()).toHaveAttribute("aria-disabled", "true");

    await user.click(radio(/^Smaller copies/));
    expect(save()).not.toHaveAttribute("aria-disabled");
    await user.click(save());

    await waitFor(() => expect(props.onSaved).toHaveBeenCalled());
    expect(databasesService.updatePhotoSettings).toHaveBeenCalledExactlyOnceWith(SCOPE, {
      size: "smaller",
      details: null,
    });
  });

  // 040 US5-3, FR-007.
  it("shows the saved answers, and enables Save only while one differs", async () => {
    const user = userEvent.setup();
    renderSettings({ size: "full", details: "removeLocation" });

    expect(radio(/^Full size/)).toBeChecked();
    expect(radio(/^Remove location only/)).toBeChecked();
    expect(screen.queryByText("Not chosen yet")).not.toBeInTheDocument();
    expect(save()).toHaveAttribute("aria-disabled", "true");

    await user.click(radio(/^Remove all/));
    expect(save()).not.toHaveAttribute("aria-disabled");
    await user.click(radio(/^Remove location only/));
    expect(save()).toHaveAttribute("aria-disabled", "true");
  });
});
