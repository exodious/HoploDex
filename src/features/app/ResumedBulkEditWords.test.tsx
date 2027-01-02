import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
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

// #496: what the question says when a kept bulk edit can't be opened.
describe("The words for a resumed bulk edit that can't be opened (035, #496)", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
  });

  const NONE_LEFT =
    "The form for 2 firearms (edit) couldn't be opened: none of those records are in the collection anymore. Your changes are still kept. Close the database, or discard them.";
  const OTHER =
    "The form for 2 firearms (edit) couldn't be opened. Your changes are still kept. Try again, close the database, or discard them.";

  it.each([
    ["none of the records is left", empty, NONE_LEFT],
    [
      "the records are only disposed",
      {
        ...empty,
        firearmsById: new Map([
          [1, { id: 1, status: "disposed" }],
          [2, { id: 2, status: "disposed" }],
        ]),
      } as unknown as CollectionState,
      OTHER,
    ],
    ["the collection couldn't be loaded", { ...empty, error: "No." }, OTHER],
    ["the kept values are null", empty, NONE_LEFT, null],
  ] as [string, CollectionState, string, null?][])(
    "when %s",
    async (_why, collection, words, kept) => {
      const summary = {
        formVersion: 1,
        kind: "bulkEdit",
        mode: "edit",
        targetId: null,
        label: "2 firearms (edit)",
        savedAt: "2026-09-25T12:30:05Z",
        resumable: true,
        savedByVersion: "1.3.0",
        appVersion: "1.3.0",
      } as PendingSummary;
      const draft = {
        formVersion: 1,
        kind: "bulkEdit",
        mode: "edit",
        targetId: null,
        label: summary.label,
        values:
          kept === null
            ? null
            : { firearmIds: [1, 2], accessoryIds: [], ticked: ["make"], values: { make: "x" } },
      } as Draft;
      vi.mocked(sessionService.getDatabaseStatus).mockResolvedValue(status(summary));
      vi.mocked(sessionService.resolvePendingChanges).mockImplementation(async (_scope, action) =>
        action === "resume" ? { draft } : { pending: summary },
      );
      const user = userEvent.setup();
      render(
        <SessionProvider>
          <CollectionContext.Provider value={collection}>
            <AppShell />
          </CollectionContext.Provider>
        </SessionProvider>,
      );
      const prompt = await screen.findByRole("dialog", {
        name: `Unsaved changes to ${summary.label}`,
      });
      await user.click(within(prompt).getByRole("button", { name: "Resume editing" }));

      const alert = await within(prompt).findByText(words, undefined, { timeout: 30_000 });
      expect(alert).toHaveAttribute("role", "alert");
    },
    60_000,
  );
});
