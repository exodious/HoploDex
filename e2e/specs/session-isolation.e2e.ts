import {
  $,
  $$,
  browser,
  chooseMenuItem,
  clickButton,
  clickEl,
  confirmTakeOver,
  expect,
  answerPassphrase,
  invokeCommand,
  selectChooserRow,
  settle,
  submitPassphrase,
  switchDatabase,
  unlock,
  waitForChooser,
  waitForCollection,
} from "../support/ui";

/**
 * End-to-end coverage of 008 US1 against the real built app: nothing of one
 * database's session reaches the next (008 FR-001, FR-002, FR-005, SC-001). The
 * two databases the human-testing seed makes, "Main collection" and "Shared
 * collection", each have a firearm whose thumbnail is the photo with id 1,
 * with different bytes (src-tauri/examples/human_seed.rs), so a thumbnail kept
 * from the first session and shown in the second is a different picture and is
 * noticed.
 *
 * Needs the seeded collection (wdio.conf.ts); the one passphrase opens both.
 */

const MAIN = "Main collection";
const SHARED = "Shared collection";
const GLOCK = "Glock 19 Gen5";
const BERETTA = "Beretta 92FS";

const passphrase = () => process.env.HOPLODEX_E2E_SEED_PASSPHRASE!;

/** Presses Ctrl+L on whatever has focus, as the user would. */
async function pressLockShortcut() {
  await browser.execute(() => {
    const target = document.activeElement ?? document.body;
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key: "l", ctrlKey: true, bubbles: true, cancelable: true }),
    );
  });
  await waitForChooser();
}

/** Selects the chooser row for `name` unless it is the selected one (a row's
 * select button exists only for the others). */
async function chooseRow(name: string) {
  const select = await $(`button.hd-db-row__select[aria-label^="${name}, "]`);
  if (await select.isExisting()) await selectChooserRow(name);
}

/** Opens "Shared collection". The first time, the seed has it marked open on
 * another computer and holding pending changes: this takes it over and
 * discards them, which is what leaves its collection to look at. After that
 * it is an ordinary open. */
let sharedFreed = false;
async function openShared() {
  await chooseRow(SHARED);
  await submitPassphrase(passphrase());
  if (!sharedFreed) {
    await confirmTakeOver(SHARED, passphrase());
    await $("button=Discard changes").waitForExist({ timeout: 20000 });
    await clickButton("Discard changes");
    await $('[role="alertdialog"]').waitForExist();
    await clickButton("Discard changes");
    sharedFreed = true;
  }
  await waitForCollection();
}

async function openMain() {
  await chooseRow(MAIN);
  await unlock(passphrase());
}

/** The picture a listed firearm's row shows (its data URL), once it has
 * loaded. The row is scrolled into view first, because the thumbnails of a
 * long list load only near the viewport. */
async function rowPicture(name: string): Promise<string> {
  let src = "";
  await browser.waitUntil(
    async () => {
      src = await browser.execute((wanted: string) => {
        const row = [...document.querySelectorAll<HTMLElement>(".hd-row")].find((r) =>
          r.querySelector(".hd-row__name")?.textContent?.trim().startsWith(wanted),
        );
        row?.scrollIntoView({ block: "center" });
        return row?.querySelector<HTMLImageElement>(".hd-row__thumb img")?.src ?? "";
      }, name);
      return src.startsWith("data:image/");
    },
    { timeout: 10000, timeoutMsg: `"${name}" never showed a thumbnail` },
  );
  return src;
}

/** Every picture the listed rows show. */
async function everyRowPicture(): Promise<string[]> {
  return browser.execute(() =>
    [...document.querySelectorAll<HTMLImageElement>(".hd-row__thumb img")].map((img) => img.src),
  );
}

/** What the open database holds as photo 1's thumbnail, straight from the
 * backend. */
async function photoOneThumbnail(): Promise<string> {
  const bytes = (await invokeCommand("get_photo_thumbnail", { photoId: 1 })) as number[];
  return JSON.stringify(bytes);
}

async function toastCount(): Promise<number> {
  return (await $$(".hd-toast")).length;
}

/** How long an error toast stays up (src/components/Toast.tsx), in ms. */
const ERROR_TOAST_MS = 8000;

/** How long raiseToast's toast stays up instead, in ms, so a slow runner's
 * lock and open still finish within its life. */
const STRETCHED_TOAST_MS = 30000;

/** Raises a toast the way the app does: opens `name`'s record and drops a
 * file that isn't a document type on it, which DocumentList refuses with an
 * error toast (the native drop event, since WebDriver can't drag from the
 * desktop; the file needn't exist). The toast stays up for STRETCHED_TOAST_MS
 * rather than ERROR_TOAST_MS; no other timer changes. Returns when the toast
 * showed, so the caller can tell whether it could still be up. */
async function raiseToast(name: string): Promise<number> {
  await browser.waitUntil(
    () =>
      browser.execute((wanted: string) => {
        const button = [...document.querySelectorAll<HTMLElement>(".hd-row__name")].find((b) =>
          b.textContent?.trim().startsWith(wanted),
        );
        button?.click();
        return Boolean(button);
      }, name),
    { timeout: 5000, timeoutMsg: `no firearm "${name}" in the list` },
  );
  await $("#record-name").waitForExist();
  await settle();
  await browser.execute(
    (from: number, to: number) => {
      const page = window as unknown as { __hdSetTimeout?: typeof window.setTimeout };
      const original = window.setTimeout;
      page.__hdSetTimeout = original;
      window.setTimeout = ((handler: TimerHandler, ms?: number, ...rest: unknown[]) =>
        original(handler, ms === from ? to : ms, ...rest)) as typeof window.setTimeout;
    },
    ERROR_TOAST_MS,
    STRETCHED_TOAST_MS,
  );
  try {
    await browser.execute(() => {
      const internals = (
        window as unknown as {
          __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
        }
      ).__TAURI_INTERNALS__;
      void internals.invoke("plugin:event|emit", {
        event: "tauri://drag-drop",
        payload: { paths: ["/tmp/hoplodex-e2e-setup.exe"], position: { x: 10, y: 10 } },
      });
    });
    await $(".hd-toast--error").waitForExist({
      timeout: 5000,
      timeoutMsg: "the dropped .exe never raised its toast",
    });
  } finally {
    await browser.execute(() => {
      const page = window as unknown as { __hdSetTimeout?: typeof window.setTimeout };
      if (page.__hdSetTimeout) window.setTimeout = page.__hdSetTimeout;
      delete page.__hdSetTimeout;
    });
  }
  return Date.now();
}

describe("008 US1 - Each Database's Data Stays With Its Own Session (was us14-session-isolation)", () => {
  let mainPicture = "";
  let mainPhotoOne = "";
  let sharedPicture = "";

  it("shows Main's own thumbnails when it is opened", async () => {
    await openMain();
    mainPicture = await rowPicture(GLOCK);
    mainPhotoOne = await photoOneThumbnail();
    expect(mainPicture).toMatch(/^data:image\//);
  });

  it("shows Shared's own thumbnail, not Main's, after locking Main and opening Shared", async () => {
    await pressLockShortcut();
    await openShared();

    // The two databases really do give photo 1 to different pictures.
    expect(await photoOneThumbnail()).not.toBe(mainPhotoOne);
    sharedPicture = await rowPicture(BERETTA);
    expect(sharedPicture).not.toBe(mainPicture);
    expect(await everyRowPicture()).not.toContain(mainPicture);
    // Nothing of Main's session says anything in Shared's.
    await settle();
    expect(await toastCount()).toBe(0);
  });

  it("shows Main's own thumbnail again after switching back through the database menu", async () => {
    await switchDatabase();
    await openMain();

    expect(await photoOneThumbnail()).toBe(mainPhotoOne);
    const picture = await rowPicture(GLOCK);
    expect(picture).toBe(mainPicture);
    expect(picture).not.toBe(sharedPicture);
    await settle();
    expect(await toastCount()).toBe(0);
  });

  it("keeps showing only Main's after restoring a backup of it", async () => {
    await chooseMenuItem("button.hd-db-menu", "Restore from a backup…");
    await $$('[role="dialog"] input[type="radio"]')[0].waitForExist();
    await settle();
    answerPassphrase(passphrase());
    await clickEl('[role="dialog"] button[type="submit"]');
    await $('[role="alertdialog"]').waitForExist();
    await clickEl('[role="alertdialog"] .hd-button--danger', { settles: false });
    await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 20000 });
    await waitForCollection();

    // The restore starts a new session on the same file: what it shows is
    // that file's, and nothing the session before it (or Shared's) kept.
    expect(await photoOneThumbnail()).toBe(mainPhotoOne);
    const picture = await rowPicture(GLOCK);
    expect(picture).toBe(mainPicture);
    expect(picture).not.toBe(sharedPicture);
    expect(await toastCount()).toBe(0);
  });

  it("shows Shared's own thumbnail, and none of Main's toasts, after locking the restored Main", async () => {
    // A toast raised in Main belongs to Main's session (008 FR-005): it is up
    // when Main is locked, and gone when Shared's collection shows, though it
    // would still have had time left.
    const raised = await raiseToast(GLOCK);
    expect(await toastCount()).toBeGreaterThan(0);
    await pressLockShortcut();
    await openShared();
    const elapsed = Date.now() - raised;
    expect(elapsed).toBeLessThan(STRETCHED_TOAST_MS - 1000);
    expect(await toastCount()).toBe(0);

    expect(await photoOneThumbnail()).not.toBe(mainPhotoOne);
    const picture = await rowPicture(BERETTA);
    expect(picture).toBe(sharedPicture);
    expect(await everyRowPicture()).not.toContain(mainPicture);
  });
});
