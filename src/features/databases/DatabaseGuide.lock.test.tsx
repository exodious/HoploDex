import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import { DatabaseGuide } from "./DatabaseGuide";
import type { DatabaseStatus } from "./types";

// 043 FR-012: the lock settings are this computer's, not the database's.
describe("DatabaseGuide: locking is a setting of this computer (043 FR-012)", () => {
  function statusWith(lock: { idleMinutes: number; onScreenLock: boolean }) {
    return {
      name: "Main collection",
      screenLockSupported: true,
      flatpak: false,
      settings: {
        backups: {
          enabled: true,
          keepCount: 5,
          location: { kind: "default", path: "/home/sam/HoploDex backups", available: true },
        },
        lock,
        review: { valueMonths: 12, verificationMonths: 12 },
      },
    } as unknown as DatabaseStatus;
  }

  function renderWith(lock: { idleMinutes: number; onScreenLock: boolean }) {
    render(
      <SessionContext.Provider value={{ status: statusWith(lock) } as SessionState}>
        <DatabaseGuide open onOpenChange={vi.fn()} />
      </SessionContext.Provider>,
    );
  }

  function lockRows(): string[] {
    const group = within(screen.getByRole("region", { name: "Locking" })).getByRole("group", {
      name: "How this database is set up",
    });
    return within(group)
      .getAllByRole("definition")
      .map((value) => value.textContent ?? "");
  }

  it("shows this computer's lock settings, with no idle lock to turn off", () => {
    renderWith({ idleMinutes: 10, onScreenLock: true });

    expect(lockRows()).toEqual(["After 10 minutes (default)", "On (default)", "On (default)"]);
  });

  it("shows a changed time and a turned-off screen lock beside their defaults", () => {
    renderWith({ idleMinutes: 5, onScreenLock: false });

    const [idle, sleep, screen] = lockRows();
    expect(idle).toMatch(/^After 5 minutes/);
    expect(sleep).toBe("On (default)");
    expect(screen).toMatch(/^Off/);
  });

  it("says locking is a setting of this computer, for every database, and can't be turned off", () => {
    renderWith({ idleMinutes: 10, onScreenLock: true });

    const section = screen.getByRole("region", { name: "Locking" });
    expect(section).toHaveTextContent(/every database on this computer/i);
    expect(section).not.toHaveTextContent(/turning the idle lock off/i);
    expect(section).not.toHaveTextContent(/screen locks is a separate setting, off by default/i);
    expect(
      screen.getByRole("region", { name: "Using a database on more than one computer" }),
    ).not.toHaveTextContent(/backup and lock settings travel inside the database/i);
  });
});
