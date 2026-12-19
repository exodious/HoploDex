import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { DatabaseChooser } from "./DatabaseChooser";
import * as databasesService from "./databasesService";
import type { ChooserState } from "./types";

vi.mock("./databasesService");
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

// 043 US3, FR-013: the notice that locking moved to this computer. Written
// before the code: it assumes the `lockMoved` notice kind.

const TEXT =
  "Locking is now a setting of this computer, not of each database. It locks after 10 minutes without use, at sleep, and when the screen locks where this computer reports it, for every database you open here. Locking choices stored in your databases are no longer used. To change this, open a database and choose Database settings.";

describe("DatabaseChooser after locking moved to this computer (043 US3)", () => {
  it("says so until it is dismissed", async () => {
    const user = userEvent.setup();
    vi.mocked(databasesService.getChooserState).mockResolvedValue({
      recent: [],
      selectedPath: null,
      keyringAvailable: false,
      screenLockSupported: false,
      flatpak: false,
      suggested: { folder: "/home/sam/Documents/HoploDex", name: "My collection" },
      notices: [{ kind: "lockMoved" }],
    } as unknown as ChooserState);

    render(
      <SessionContext.Provider value={{ status: null } as unknown as SessionState}>
        <DatabaseChooser />
      </SessionContext.Provider>,
    );

    expect(await screen.findByText(TEXT)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(TEXT)).not.toBeInTheDocument();
  });
});
