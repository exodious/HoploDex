// @vitest-environment node
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { KEYCHAIN_SERVICE, keychainMode, recentDatabaseIds } from "./keychain";

describe("keychainMode", () => {
  afterEach(() => vi.unstubAllEnvs());

  it("is off unless HOPLODEX_E2E_KEYCHAIN is 1", () => {
    vi.stubEnv("HOPLODEX_E2E_KEYCHAIN", "");
    expect(keychainMode()).toBe(false);
    vi.stubEnv("HOPLODEX_E2E_KEYCHAIN", "yes");
    expect(keychainMode()).toBe(false);
  });

  it("refuses to run with the Flatpak check", () => {
    vi.stubEnv("HOPLODEX_E2E_KEYCHAIN", "1");
    vi.stubEnv("HOPLODEX_E2E_FLATPAK", "1");
    expect(() => keychainMode()).toThrow(/separate runs/);
  });
});

describe("recentDatabaseIds", () => {
  let config: string;

  beforeEach(() => {
    config = fs.mkdtempSync(path.join(os.tmpdir(), "hoplodex-keychain-test-"));
    vi.stubEnv("HOPLODEX_E2E_CONFIG_HOME", config);
  });
  afterEach(() => {
    vi.unstubAllEnvs();
    fs.rmSync(config, { recursive: true, force: true });
  });

  it("is empty with no machine.json", () => {
    expect(recentDatabaseIds()).toEqual([]);
  });

  it("names only the hex ids on the recent list, so no other entry is ever deleted", () => {
    fs.mkdirSync(path.join(config, KEYCHAIN_SERVICE));
    fs.writeFileSync(
      path.join(config, KEYCHAIN_SERVICE, "machine.json"),
      JSON.stringify({
        recentDatabases: [
          { databaseId: "0a1b2c" },
          { databaseId: null },
          { databaseId: "availability-check" },
          { databaseId: "../sqlcipher-key" },
          {},
        ],
      }),
    );
    expect(recentDatabaseIds()).toEqual(["0a1b2c"]);
  });
});

// The real-keychain journey writes to the OS store, so only its own mode runs it.
describe("the default E2E run never includes the real-keychain journey", () => {
  afterEach(() => {
    vi.unstubAllEnvs();
    vi.resetModules();
  });

  async function config(keychainRun: boolean) {
    vi.stubEnv("HOPLODEX_E2E_KEYCHAIN", keychainRun ? "1" : "");
    vi.stubEnv("HOPLODEX_E2E_FLATPAK", "");
    vi.resetModules();
    return (await import("../wdio.conf")).config;
  }

  const named = (list: unknown) =>
    (Array.isArray(list) ? list.flat() : []).map(String).filter((s) => s.includes("keychain.e2e"));

  it("excludes keychain.e2e.ts from the default list", { timeout: 60_000 }, async () => {
    const { specs, exclude } = await config(false);
    expect(named(specs)).toEqual([]);
    expect(named(exclude)).toEqual(["./specs/keychain.e2e.ts"]);
  });

  // On macOS keychainMode() also needs os-keyring-test.sh's throwaway keychain.
  it.skipIf(process.platform === "darwin")(
    "HOPLODEX_E2E_KEYCHAIN=1 runs only keychain.e2e.ts, with one worker",
    { timeout: 60_000 },
    async () => {
      const { specs, maxInstances } = await config(true);
      expect(specs).toEqual(["./specs/keychain.e2e.ts"]);
      expect(maxInstances).toBe(1);
    },
  );
});
