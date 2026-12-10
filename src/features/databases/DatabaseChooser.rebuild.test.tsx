import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { DatabaseChooser } from "./DatabaseChooser";
import * as databasesService from "./databasesService";
import type { ChooserState } from "./types";

vi.mock("./databasesService");
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

// Issue #414: when a close can't rebuild the file, the chooser says so. Written
// before the code: it assumes the `rebuildFailed` notice.

const PATH = "/home/sam/Documents/HoploDex/Main collection.hoplodex";

describe("DatabaseChooser after a rebuild that could not run (#414)", () => {
  it("says deleted items were not cleared and will be tried again", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue({
      recent: [],
      selectedPath: null,
      keyringAvailable: false,
      screenLockSupported: false,
      flatpak: false,
      suggested: { folder: "/home/sam/Documents/HoploDex", name: "My collection" },
      notices: [{ kind: "rebuildFailed", databasePath: PATH }],
    } as unknown as ChooserState);

    render(
      <SessionContext.Provider value={{ status: null } as unknown as SessionState}>
        <DatabaseChooser />
      </SessionContext.Provider>,
    );

    expect(
      await screen.findByText(
        "“Main collection” was closed, but deleted items couldn't be cleared from its file. HoploDex will try again at the next close.",
      ),
    ).toBeInTheDocument();
  });
});
