import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { application, buildProfile, targetDir } from "./app";

/**
 * The E2E build, shared by the test runner (`onPrepare` in wdio.conf.ts) and
 * the `wdio session` launcher (e2e/session.ts), so both drive the same
 * binary.
 *
 * `cargo build --profile e2e --features custom-protocol,e2e`
 * (custom-protocol makes the app load bundled frontendDist assets, matching
 * what `cargo tauri build` does, instead of trying to hit the devUrl dev
 * server; `e2e` is the embedded WebDriver server, the in-memory keyring and
 * the other E2E-only settings). The `e2e` profile is the release one without
 * fat LTO, so a backend change rebuilds in seconds. HOPLODEX_E2E_PROFILE=release
 * builds and drives the shipping profile instead, as a release check
 * (docs/development/testing.md). The binary embeds whatever is in `dist/`, so
 * `npm run build` comes first.
 */

export const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

/** Whether this version has the troubleshooting log on for a user who never
 * chose: on when the major version is 0, off otherwise (013 FR-001). */
export function logOnByDefault(): boolean {
  const config = fs.readFileSync(path.join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8");
  return (JSON.parse(config) as { version: string }).version.split(".")[0] === "0";
}

const cargoArgs = [
  "--profile",
  buildProfile,
  "--features",
  // e2e compiles in the WebDriver server. It implies mock-keyring, which
  // swaps the OS keyring for an in-memory store, for saved passphrases:
  // headless environments have no way to unlock a real one. It also lets a
  // spec shorten the idle lock's minute. The real-keychain journey
  // (HOPLODEX_E2E_KEYCHAIN=1, support/keychain.ts) builds `keychain-check`
  // instead: the same build with the OS keyring.
  process.env.HOPLODEX_E2E_KEYCHAIN === "1"
    ? "custom-protocol,keychain-check"
    : "custom-protocol,e2e",
  "--manifest-path",
  "src-tauri/Cargo.toml",
  "--target-dir",
  targetDir,
];

/** The human-testing seed (src-tauri/examples/human_seed.rs), built with the
 * app's profile and features by `buildApp`. */
export const seedBinary = path.resolve(
  targetDir,
  `${buildProfile}/examples/human_seed` + (process.platform === "win32" ? ".exe" : ""),
);

/** Builds the app and the human-testing seed with cargo, showing its output.
 * Returns whether the build succeeded. With HOPLODEX_E2E_PREBUILT=1 it builds
 * nothing and uses the binaries already in `targetDir`, built elsewhere: the
 * Linux test VM's session check (`scripts/proxmox-vm.sh`), whose guest has no
 * Rust toolchain, copies in the ones the dev container built. */
export function buildApp(): boolean {
  if (process.env.HOPLODEX_E2E_PREBUILT === "1") {
    const missing = [application, seedBinary].filter((binary) => !fs.existsSync(binary));
    if (missing.length > 0)
      console.error(`HOPLODEX_E2E_PREBUILT=1, but there is no ${missing.join(" or ")}`);
    return missing.length === 0;
  }
  const build = spawnSync(
    "cargo",
    ["build", ...cargoArgs, "--bin", "hoplodex", "--example", "human_seed"],
    { cwd: repoRoot, stdio: "inherit" },
  );
  return build.status === 0;
}
