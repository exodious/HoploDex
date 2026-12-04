// @vitest-environment node
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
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

// scripts/check-no-webdriver.mjs reads the E2E binary at this fixed path, so the
// keychain-check build (no E2E keyring file) must never land there (#350).
describe("the real-keychain build never replaces the E2E binary", () => {
  const exe = process.platform === "win32" ? ".exe" : "";
  const e2eBinary = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "../../src-tauri/target/e2e/hoplodex" + exe,
  );

  afterEach(() => {
    vi.unstubAllEnvs();
    vi.doUnmock("node:child_process");
    vi.resetModules();
  });

  async function build(keychainRun: boolean) {
    vi.stubEnv("HOPLODEX_E2E_KEYCHAIN", keychainRun ? "1" : "");
    vi.stubEnv("HOPLODEX_E2E_PROFILE", "");
    vi.resetModules();
    const spawnSync = vi.fn(() => ({ status: 0 }));
    vi.doMock("node:child_process", async (original) => ({
      ...(await original<typeof import("node:child_process")>()),
      spawnSync,
    }));
    const { application } = await import("./app");
    const { buildApp } = await import("./build");
    expect(buildApp()).toBe(true);
    const args = spawnSync.mock.calls[0][1] as string[];
    const cargoBinary = path.join(args[args.indexOf("--target-dir") + 1], "e2e", "hoplodex" + exe);
    return { application, cargoBinary };
  }

  it("an ordinary run builds and drives the E2E binary", { timeout: 60_000 }, async () => {
    const { application, cargoBinary } = await build(false);
    expect(application).toBe(e2eBinary);
    expect(cargoBinary).toBe(e2eBinary);
  });

  it(
    "HOPLODEX_E2E_KEYCHAIN=1 builds and drives a binary elsewhere",
    { timeout: 60_000 },
    async () => {
      const { application, cargoBinary } = await build(true);
      expect(cargoBinary).not.toBe(e2eBinary);
      expect(application).toBe(cargoBinary);
    },
  );
});
