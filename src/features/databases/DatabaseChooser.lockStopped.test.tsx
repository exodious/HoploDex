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
// passphrase change or the making of a linked copy. Written before the code: it
// assumes the `byLock` flag and the `makeLinkedCopy` operation.

const databasePath = "/home/sam/Documents/HoploDex/Main collection.hoplodex";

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
  ])("says %o", async (stopped, text) => {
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
  });
});
