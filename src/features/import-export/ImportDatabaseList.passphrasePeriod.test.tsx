import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { render } from "../../test/sessionScope";
import * as databasesService from "../databases/databasesService";
import type { PassphraseTerm, RecentDatabase } from "../databases/types";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { ImportDatabaseList } from "./ImportDatabaseList";

vi.mock("../databases/databasesService");

function saved(name: string, passphraseTerm: PassphraseTerm | null): RecentDatabase {
  return {
    path: `/home/sam/${name}.hoplodex`,
    name,
    available: true,
    passphraseSaved: true,
    passphraseTerm,
    backups: null,
    changedSinceLeftAt: null,
  };
}

const term = (until: string, runOut: boolean): PassphraseTerm => ({ days: 7, until, runOut });

describe("044 US1 - Be Asked for the Passphrase Again Once the Period Has Run Out", () => {
  // 044 US1-12, FR-012.
  it("says the passphrase is saved only while it can still be used", async () => {
    vi.mocked(databasesService.getChooserState).mockResolvedValue({
      recent: [
        saved("Ran out", term("2026-01-08T12:00:00Z", true)),
        saved("Date passed", term("2026-01-08T12:00:00Z", false)),
        saved("Clock set back", term("2099-01-08T12:00:00Z", true)),
        saved("Running", term("2099-01-08T12:00:00Z", false)),
        saved("Never", null),
      ],
    } as never);
    render(
      <SessionContext.Provider value={{ status: null } as unknown as SessionState}>
        <ImportDatabaseList sourceChoice={() => null} note={null} onOpened={vi.fn()} />
      </SessionContext.Provider>,
    );
    const row = (name: string) => screen.findByRole("radio", { name: new RegExp(`^${name} `) });

    expect(await row("Ran out")).not.toHaveAccessibleName(/passphrase saved/);
    expect(await row("Date passed")).not.toHaveAccessibleName(/passphrase saved/);
    expect(await row("Clock set back")).not.toHaveAccessibleName(/passphrase saved/);
    expect(await row("Running")).toHaveAccessibleName(/\(passphrase saved\)/);
    expect(await row("Never")).toHaveAccessibleName(/\(passphrase saved\)/);
  });
});
