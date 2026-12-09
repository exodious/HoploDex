// Checks that a shipped build has none of the embedded WebDriver server
// (tauri-plugin-wdio-webdriver), which E2E builds carry behind the `e2e`
// Cargo feature (#29). The server has no authentication and runs any script
// in the page, so any local process could read an unlocked collection
// through it. The same goes for the E2E-only switches that change what the app
// does (007: HOPLODEX_E2E_PDF_PREVIEW turns PDF preview off, and
// HOPLODEX_E2E_CONSENT answers the native confirmation before a document goes
// to another app, HOPLODEX_E2E_PASSPHRASES answers the native passphrase
// dialog, HOPLODEX_E2E_CHOOSER the native choosers,
// HOPLODEX_E2E_NETWORK_FOLDER stands in for a network share, and
// HOPLODEX_E2E_COPY_DELAY_MS holds a backup, restore, passphrase change or
// move of backups), each held out of a shipped build by the same feature and
// checked by its name in the binary, and the in-memory keyring that `e2e`
// brings with `mock-keyring` (HOPLODEX_E2E_KEYRING_FILE), which
// src-tauri/src/lib.rs also refuses to compile alone in a shipped build.
//
//   node scripts/check-no-webdriver.mjs            the dependency graph only
//   node scripts/check-no-webdriver.mjs BINARY...  also these built binaries
//
// The dependency check is `npm run audit:webdriver`, part of `npm run audit`;
// build-appimage.sh checks the release binary it built. Each check is also run
// the other way round (the `e2e` graph, an E2E binary when one is built) so
// that it can't pass because the crate or its marker was renamed.
//
// Node rather than a shell script, so that npm can run it on Windows too,
// where it runs scripts with cmd.exe (#27). No dependencies of its own.

import { existsSync, readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const crate = "tauri-plugin-wdio-webdriver";
// What an E2E build carries and a shipped one must not: the variable the
// server reads its port from, compiled into it, and the E2E-only switches the
// app reads (007 research.md §7, §16 and contracts/ui-document-preview.md §10).
// Each is a string in the binary only while its `#[cfg(feature = "e2e")]` code
// is built (the keyring file's, while the `mock_keyring` cfg's is).
const markers = [
  { name: "TAURI_WEBDRIVER_PORT", what: "the embedded WebDriver server" },
  { name: "HOPLODEX_E2E_PDF_PREVIEW", what: "the E2E switch that turns PDF preview off" },
  {
    name: "HOPLODEX_E2E_CONSENT",
    what: "the E2E stand-in that answers the native confirmation to open a document in another app",
  },
  {
    name: "HOPLODEX_E2E_PASSPHRASES",
    what: "the E2E stand-in that answers the native passphrase dialog from a queue file",
  },
  {
    name: "HOPLODEX_E2E_CHOOSER",
    what: "the E2E stand-in that answers the native file and folder choosers from a queue file",
  },
  {
    name: "HOPLODEX_E2E_NETWORK_FOLDER",
    what: "the E2E stand-in for a network share, which an export there asks about first",
  },
  {
    name: "HOPLODEX_E2E_COPY_DELAY_MS",
    what: "the E2E hold that keeps a backup, restore, passphrase change or move of backups running",
  },
  {
    name: "HOPLODEX_E2E_KEYRING_FILE",
    what: "the in-memory keyring of `mock-keyring`, which keeps saved passphrases in a plain file",
  },
].map((marker) => ({ ...marker, bytes: Buffer.from(marker.name) }));

function hasCrate(features) {
  const tree = spawnSync(
    "cargo",
    [
      "tree",
      "--manifest-path",
      path.join(repoRoot, "src-tauri", "Cargo.toml"),
      "--edges",
      "normal",
      "--prefix",
      "none",
      "--features",
      features,
    ],
    { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] },
  );
  if (tree.error || tree.status !== 0) {
    console.error(`check-no-webdriver: cargo tree failed (features: ${features})`);
    process.exit(2);
  }
  return tree.stdout.split(/\r?\n/).some((line) => line.startsWith(`${crate} `));
}

const binaries = process.argv.slice(2);
let ok = true;
function fail(message) {
  console.error(`check-no-webdriver: ${message}`);
  ok = false;
}

if (hasCrate("custom-protocol")) {
  fail(`a shipped build (features: custom-protocol) depends on ${crate}`);
}
if (!hasCrate("custom-protocol,e2e")) {
  fail(`an E2E build no longer depends on ${crate}; update this check`);
}

for (const binary of binaries) {
  const contents = readFileSync(binary);
  for (const marker of markers) {
    if (contents.includes(marker.bytes)) {
      fail(`${binary} contains ${marker.what} (${marker.name})`);
    }
  }
}
if (binaries.length > 0) {
  const name = process.platform === "win32" ? "hoplodex.exe" : "hoplodex";
  const e2eBinary = path.join(repoRoot, "src-tauri", "target", "e2e", name);
  if (existsSync(e2eBinary)) {
    const contents = readFileSync(e2eBinary);
    for (const marker of markers) {
      if (!contents.includes(marker.bytes)) {
        fail(`${e2eBinary} has no ${marker.name} either; update this check`);
      }
    }
  }
}

if (!ok) process.exit(1);
const also = binaries.length > 0 ? ` (and in ${binaries.join(" ")})` : "";
console.log(`Checked: no embedded WebDriver server or E2E switch in a shipped build${also}`);
