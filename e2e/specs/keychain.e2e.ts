import { relaunchApp } from "../support/app";
import {
  cancelUnlockPrompt,
  lockKeychain,
  recentDatabaseIds,
  savedInKeychain,
  stopKeychain,
  unlockKeychain,
} from "../support/keychain";
import {
  $,
  E2E_PASSPHRASE,
  browser,
  chooseMenuItem,
  clickButton,
  createDatabase,
  expect,
  isFieldDisabled,
  passphraseTitles,
  scratchDocuments,
  selectedChooserRow,
  settle,
  submitPassphrase,
  switchDatabase,
  toggle,
  unlock,
  waitForChooser,
  waitForCollection,
} from "../support/ui";

/**
 * The real-keychain journey (#36): saved passphrases in the OS keyring itself,
 * not the in-memory store every other spec uses. Only `scripts/os-keyring-test.sh
 * --e2e` runs it (HOPLODEX_E2E_KEYCHAIN=1, wdio.conf.ts), against the
 * `keychain-check` build, before a release on the test VMs
 * (docs/development/testing.md, "The real-keychain journey"). What the store
 * holds is read with its own tools (support/keychain.ts), and the session's end
 * deletes what the app saved there, whatever happened.
 *
 * The locked keychain is Linux's and macOS's: the Credential Manager has no
 * locked state. The missing one is Linux's: a Mac always has a keychain, and
 * Windows lacks the Credential Manager only in a logon that isn't interactive,
 * where the app has no window.
 */

const NAME = "Keychain check";
const SAVED_NOTE = "Opens without a passphrase on this computer";
const UNAVAILABLE = "Not available: this computer has no keyring service.";

async function relaunch() {
  await relaunchApp();
  await browser.waitUntil(
    async () => (await browser.execute(() => document.readyState)) === "complete",
    { timeout: 10000, timeoutMsg: "the relaunched app never finished loading" },
  );
  await waitForChooser();
}

/** Whether the selected row opens through the native dialog (Open…), not the
 * saved passphrase (Open). */
async function asksForPassphrase(): Promise<boolean> {
  return (await $(".hd-db-row--selected button[type=submit]").getText()).trim() === "Open…";
}

/** The id of the journey's database, the one on the recent list. */
function databaseId(): string {
  const ids = recentDatabaseIds();
  expect(ids).toHaveLength(1);
  return ids[0];
}

/** The selected chooser row's text. */
async function rowText(): Promise<string> {
  return browser.execute(() => document.querySelector(".hd-db-row--selected")?.textContent ?? "");
}

/** Locks, ticks Remember on this computer and opens again with the passphrase,
 * which saves it in the OS keyring. */
async function rememberAtOpen() {
  await switchDatabase();
  expect(await selectedChooserRow()).toBe(NAME);
  await toggle("Remember on this computer");
  await unlock(E2E_PASSPHRASE);
}

describe("003 US5 - Optionally Let This Computer Remember My Passphrase", () => {
  it("saves the passphrase in the OS keyring at open, and after a relaunch opens with it without asking (003 FR-017)", async () => {
    await createDatabase({ folder: `${scratchDocuments()}/Keychain check`, name: NAME });
    await rememberAtOpen();
    expect(savedInKeychain(databaseId())).toBe(true);

    await relaunch();
    expect(await selectedChooserRow()).toBe(NAME);
    await expect($(".hd-db-row--selected .hd-db-row__saved")).toHaveText(SAVED_NOTE);
    expect(await asksForPassphrase()).toBe(false);
    const asked = passphraseTitles().length;
    await clickButton("Open");
    await waitForCollection();
    expect(passphraseTitles()).toHaveLength(asked);
  });

  it("forgets it in the database settings, which deletes the OS keyring's entry, and the next open asks (003 FR-018)", async () => {
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    await toggle("Remember the passphrase on this computer");
    await clickButton("Save");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    expect(savedInKeychain(databaseId())).toBe(false);

    await relaunch();
    expect(await selectedChooserRow()).toBe(NAME);
    expect(await asksForPassphrase()).toBe(true);
    await unlock(E2E_PASSPHRASE);
  });

  it("asks for the passphrase when the keychain is locked, and opens with the one typed (003 FR-018)", async function () {
    if (process.platform === "win32") this.skip();
    await rememberAtOpen();
    expect(savedInKeychain(databaseId())).toBe(true);
    await switchDatabase();
    expect(await asksForPassphrase()).toBe(false);

    lockKeychain();
    try {
      await clickButton("Open", { settles: false });
      // macOS asks to unlock the keychain for the read, in a prompt of its own;
      // Cancel gives the app nothing. A locked collection on Linux answers at once.
      if (process.platform === "darwin") {
        expect(await cancelUnlockPrompt()).toBe(true);
      }
      await browser.waitUntil(
        async () => (await rowText()).includes(`The saved passphrase no longer opens “${NAME}”.`),
        { timeout: 30000, timeoutMsg: "the locked keychain's read never came back as failed" },
      );
      await settle();
      expect(await asksForPassphrase()).toBe(true);
    } finally {
      // Linux's collection stays locked: nothing on its bus can answer the prompt
      // to unlock it, and the store goes with the sandbox.
      if (process.platform === "darwin") unlockKeychain();
    }

    await submitPassphrase(E2E_PASSPHRASE);
    await waitForCollection();
    // The open replaces the saved copy where the keychain is unlocked again (macOS);
    // the Linux collection stays locked, so nothing is saved there.
    if (process.platform === "darwin") expect(savedInKeychain(databaseId())).toBe(true);
  });

  it("with no keyring service, shows saving as unavailable and opens with the typed passphrase (003 FR-019)", async function () {
    if (process.platform !== "linux") this.skip();
    await stopKeychain();
    await relaunch();
    expect(await selectedChooserRow()).toBe(NAME);
    expect(await asksForPassphrase()).toBe(true);
    expect(await rowText()).toContain(UNAVAILABLE);
    expect(await isFieldDisabled("Remember on this computer")).toBe(true);
    await unlock(E2E_PASSPHRASE);
  });
});
