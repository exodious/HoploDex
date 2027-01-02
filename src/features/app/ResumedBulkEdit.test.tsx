import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { configure, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { DatabaseStatus, Draft, PendingSummary } from "../databases/types";
import { SessionProvider } from "../session/SessionProvider";
import * as sessionService from "../session/sessionService";
import { ACCESSORY_KINDS, FIREARM_TYPES } from "../../test/collectionFixtures";
import { AppShell } from "./AppShell";
import { CollectionContext } from "./collectionStore";
import type { CollectionState } from "./collectionStore";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../databases/databasesService");
vi.mock("../session/sessionService");
vi.mock("../browse/browseService", () => ({ listFirearms: async () => ({ groups: [] }) }));
vi.mock("../accessories/accessoriesService", () => ({
  listAccessories: async () => ({ groups: [] }),
}));

const empty: CollectionState = {
  firearms: [],
  firearmsById: new Map(),
  accessories: [],
  accessoriesById: new Map(),
  accessoryKinds: { kinds: ACCESSORY_KINDS },
  accessoryKindsFailed: false,
  summary: null,
  policies: [],
  policiesById: new Map(),
  actionTypes: { actions: [], allowedByFirearmType: {} },
  actionTypesFailed: false,
  firearmTypes: { types: FIREARM_TYPES },
  firearmTypesFailed: false,
  registrationClasses: { classes: [] },
  registrationClassesFailed: false,
  loaded: true,
  error: null,
  revision: 1,
  refresh: async () => {},
};

function status(pendingChanges: PendingSummary): DatabaseStatus {
  return {
    sessionId: 1,
    path: "/home/sam/Documents/HoploDex/Main collection.hoplodex",
    name: "Main collection",
    passphraseSaved: false,
    keyringAvailable: false,
    screenLockSupported: false,
    flatpak: false,
    settings: {
      backups: {
        enabled: true,
        keepCount: 5,
        location: { kind: "default", path: "/home/sam/Documents/HoploDex", available: true },
      },
      lock: { idleMinutes: 10, onScreenLock: false },
      review: { valueMonths: 12, verificationMonths: 12 },
      photos: { size: "full", details: "keep" },
    },
    pendingChanges,
    notes: {
      diskEncryption: false,
      openedBackup: null,
      restoredWithPassphraseOf: null,
      damagedFileKeptAt: null,
      upgraded: null,
    },
  };
}

// #496: every selected record was removed, and the collection is now empty, so
// the list pages show no selection bar at all.
describe("A resumed bulk edit with no record left (035, #496)", () => {
  // A limit for a hang only: each wait is for the event itself.
  beforeAll(() => configure({ asyncUtilTimeout: 30_000 }));
  afterAll(() => configure({ asyncUtilTimeout: 1_000 }));
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    vi.mocked(sessionService.resolvePendingChanges).mockReset();
  });

  it.each([
    ["firearms", [1, 2], []],
    ["accessories", [], [3, 4]],
  ])(
    "reports the failure for %s, and the changes can be discarded",
    async (what, firearmIds, accessoryIds) => {
      const label = `2 ${what} (edit)`;
      const summary = {
        formVersion: 1,
        kind: "bulkEdit",
        mode: "edit",
        targetId: null,
        label,
        savedAt: "2026-09-25T12:30:05Z",
        resumable: true,
        savedByVersion: "1.3.0",
        appVersion: "1.3.0",
      } as unknown as PendingSummary;
      const draft = {
        formVersion: 1,
        kind: "bulkEdit",
        mode: "edit",
        targetId: null,
        label,
        values: { firearmIds, accessoryIds, ticked: ["make"], values: { make: "Sako" } },
      } as unknown as Draft;
      vi.mocked(sessionService.getDatabaseStatus).mockResolvedValue(status(summary));
      vi.mocked(sessionService.resolvePendingChanges).mockImplementation(async (_scope, action) =>
        action === "resume" ? { draft } : action === "notOpened" ? { pending: summary } : {},
      );
      const user = userEvent.setup();
      render(
        <SessionProvider>
          <CollectionContext.Provider value={empty}>
            <AppShell />
          </CollectionContext.Provider>
        </SessionProvider>,
      );
      const prompt = await screen.findByRole("dialog", { name: `Unsaved changes to ${label}` });
      await user.click(within(prompt).getByRole("button", { name: "Resume editing" }));

      expect(await screen.findByRole("alert")).toHaveTextContent("couldn't be opened");
      const discard = screen.getByRole("button", { name: "Discard changes" });
      expect(discard).toBeEnabled();
      await user.click(discard);
      const confirm = await screen.findByRole("alertdialog");
      await user.click(within(confirm).getByRole("button", { name: "Discard changes" }));
      expect(sessionService.resolvePendingChanges).toHaveBeenLastCalledWith(
        expect.anything(),
        "discard",
      );
    },
    60_000,
  );
});
