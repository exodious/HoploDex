import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { DatabaseChooser } from "./DatabaseChooser";
import * as databasesService from "./databasesService";
import type { ChooserState } from "./types";

vi.mock("./databasesService");
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

// 003 FR-037, FR-038: what "Open a database" says when a lock stopped a
// passphrase change, the making of a linked copy or a restore.

const databasePath = "/home/sam/Documents/HoploDex/Main collection.hoplodex";

async function says(stopped: object, text: string) {
  vi.mocked(databasesService.getChooserState).mockResolvedValue({
    recent: [],
    selectedPath: null,
    keyringAvailable: false,
    screenLockSupported: false,
    flatpak: false,
    suggested: { folder: "/home/sam/Documents/HoploDex", name: "My collection" },
    notices: [{ kind: "operationStopped", databasePath, ...stopped }],
  } as unknown as ChooserState);

  render(
    <SessionContext.Provider value={{ status: null } as unknown as SessionState}>
      <DatabaseChooser />
    </SessionContext.Provider>,
  );

  expect(await screen.findByText(text)).toBeInTheDocument();
}

describe("DatabaseChooser after a lock stopped work on a new copy", () => {
  it.each([
    [
      { operation: "passphraseChange", byLock: true },
      "The passphrase change was stopped. “Main collection” still opens with its current passphrase.",
    ],
    [
      { operation: "makeLinkedCopy" },
      "Making the linked copy was stopped. No copy was made, and “Main collection” is unchanged.",
    ],
  ])("says %o", says);

  it("a lock stopped a restore", () =>
    says(
      { operation: "restore", byLock: true },
      "The restore was stopped. Nothing was restored, and “Main collection” is unchanged.",
    ));

  it("a sleep stopped a restore", () =>
    says(
      { operation: "restore" },
      "The computer went to sleep while a restore was running, so it was stopped. “Main collection” is as it was before it started.",
    ));
});
