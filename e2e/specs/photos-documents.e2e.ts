import fs from "node:fs";
import http from "node:http";
import type { AddressInfo } from "node:net";
import os from "node:os";
import path from "node:path";
import {
  $,
  $$,
  addFirearm,
  attachFile,
  back,
  backLinkShown,
  browser,
  clickButton,
  dropFiles,
  expect,
  fill,
  filter,
  goTo,
  invokeCommand,
  invokeFailure,
  listedNames,
  openMenu,
  pressEscape,
  scratchDocuments,
  search,
  selectOption,
  settle,
  switchDatabase,
  windowIsFullScreen,
  chooseMenuItem,
  clickEl,
  dialogHeightWhenOpened,
  holdBack,
  unlock,
  E2E_PASSPHRASE,
} from "../support/ui";
import { openFirearm, rowThumbnail } from "../support/ui";
import { createAccessory } from "../support/accessories";
import { answerPhotoStorage, createDatabase } from "../support/ui";
import { relaunchApp } from "../support/app";
import {
  CAMERA_MARKER,
  LOCATION_MARKER,
  VIDEO_MARKER,
  pngPhoto,
  turnedPng,
  withVideo,
} from "../support/photoFixtures";
import { chooseRowAction, closeViewer, openDocument } from "../support/documentPreview";
import { shot } from "../support/screenshots";

/**
 * End-to-end coverage of 001 US4's acceptance scenarios (001 spec.md),
 * driven against the real built app through its embedded WebDriver server.
 * See e2e/support/ui.ts for why interactions go through page JS.
 */

// A tiny (20x20, solid blue) but genuinely valid PNG, so the backend's
// real image decoding and thumbnail generation run — no mocks. (A commonly
// copy-pasted "1x1 transparent PNG" base64 string was tried here first; it
// has a corrupted IDAT CRC that browsers tolerate but the `image` crate
// correctly rejects.)
const SAMPLE_PNG_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAABQAAAAUCAIAAAAC64paAAAAGUlEQVR42mNgaPhPPhrVPKp5VPOo5oHVDADApFaPDOtbFgAAAABJRU5ErkJggg==";
const SAMPLE_PDF_BASE64 = Buffer.from("%PDF-1.4 sample receipt contents").toString("base64");

// The run's isolated cache/data dirs (see the E2E isolation notes): the
// opened-document copies live under the cache dir. Checks that touch the
// filesystem only run when the run is isolated, so they can never reach a
// real user's data.
const cacheHome = process.env.HOPLODEX_E2E_CACHE_HOME;
const openedRoot =
  cacheHome && path.join(cacheHome, "io.github.exodious.HoploDex", "opened-documents");

function filesUnder(dir: string): string[] {
  if (!fs.existsSync(dir)) return [];
  return fs
    .readdirSync(dir, { withFileTypes: true })
    .flatMap((entry) =>
      entry.isDirectory() ? filesUnder(path.join(dir, entry.name)) : [path.join(dir, entry.name)],
    );
}

describe("001 US4 - Attach Photos and Documents (was us4-photos-documents)", () => {
  // Each spec's session starts at the chooser with no databases (wdio.conf.ts).
  before(async () => {
    await createDatabase();
    await answerPhotoStorage();
  });

  // 001 US4-1 and US4-4 as one journey: the document is attached to the record
  // the photo was added to, and 001 US4-5's test needs the copy this leaves.
  // 001 US4-2 and US4-3 are Rust and Vitest (see the citations in photo_test.rs,
  // PhotoGallery.test.tsx and FirearmThumbnail.test.tsx).
  it("adds a photo that becomes the thumbnail, attaches a document and reopens it (001 US4-1, US4-4)", async () => {
    await addFirearm({
      make: "InsE2EMediaGlock",
      model: "43",
      caliber: "9mm",
      type: "Handgun",
      serial: "MEDIA-1",
    });
    // With no photo yet, the plate shows the type's drawing and the gallery
    // offers the first drop (001 US4-3's strip; the drawing itself is Vitest).
    await expect($(".hd-plate__figure svg.hd-drawing")).toExist();
    await expect($("button*=Drop photos here")).toExist();

    await attachFile('input[aria-label="Add photos"]', {
      name: "range-day.png",
      type: "image/png",
      base64: SAMPLE_PNG_BASE64,
    });

    await $(".hd-photo").waitForExist();
    await expect($(".hd-photo__tag*=Thumbnail")).toExist();
    // The record's plate now shows the photo instead of the drawing, and it
    // really decoded: a Content-Security-Policy that refused `data:` images
    // would leave the element in place with nothing drawn.
    await expect($(".hd-plate__figure img.hd-thumb__photo")).toExist();
    await browser.waitUntil(
      () =>
        browser.execute(() => {
          const img = document.querySelector<HTMLImageElement>(
            ".hd-plate__figure img.hd-thumb__photo",
          );
          return Boolean(img?.complete && img.naturalWidth > 0);
        }),
      { timeoutMsg: "the photo on the record never rendered" },
    );

    await back();
    await browser.waitUntil(async () => (await rowThumbnail("InsE2EMediaGlock 43")) === "photo", {
      timeoutMsg: "the collection row never showed the new photo thumbnail",
    });
    await openFirearm("InsE2EMediaGlock 43");

    await attachFile('input[aria-label="Attach documents"]', {
      name: "receipt.pdf",
      type: "application/pdf",
      base64: SAMPLE_PDF_BASE64,
    });

    await expect($(".hd-doc__name=receipt.pdf")).toExist();
    await chooseRowAction("receipt.pdf", "Open in another app…");
    // The native confirmation is answered "Open in another app" by the E2E
    // build (HOPLODEX_E2E_CONSENT, set to `open` for every spec by
    // wdio.conf.ts); `open_document` has answered (and any failure toast is up) once the
    // app is idle.
    await settle();
    await expect($$(".hd-toast--error")).toBeElementsArrayOfSize(0);

    // Reopening hands the OS a temporary copy of the stored bytes. When the
    // run isolates its cache (HOPLODEX_E2E_CACHE_HOME), check that copy directly.
    if (openedRoot) {
      const copies = fs
        .readdirSync(openedRoot)
        .map((dir) => path.join(openedRoot, dir, "receipt.pdf"))
        .filter((file) => fs.existsSync(file));
      expect(copies.length).toBe(1);
      expect(fs.readFileSync(copies[0], "utf-8")).toBe("%PDF-1.4 sample receipt contents");
      // An E2E build logs the copy it would have handed to the OS
      // (wdio.conf.ts), rather than start a real viewer.
      const log = process.env.HOPLODEX_E2E_OPENED_LOG;
      expect(log && fs.readFileSync(log, "utf-8").trim().split(/\r?\n/)).toEqual(copies);
    }
  });

  // 001 FR-007 and FR-010, amended 2026-11-04: a file over its size is refused from its
  // size, before any of it is read, and the rest of the drop is attached. The large files
  // are sparse (a hole after a few bytes), so they cost no disk.
  it("refuses a dropped photo over 15 MiB and a document over 30 MiB, and attaches the rest (001 FR-007, FR-010)", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "hoplodex-e2e-sizes-"));
    const sparse = (name: string, head: Buffer, size: number) => {
      const file = path.join(dir, name);
      fs.writeFileSync(file, head);
      fs.truncateSync(file, size);
      return file;
    };
    const MIB = 1024 * 1024;
    const bigPhoto = sparse(
      "big-photo.png",
      Buffer.from(SAMPLE_PNG_BASE64, "base64"),
      15 * MIB + 1,
    );
    const bigScan = sparse("big-scan.pdf", Buffer.from("%PDF-1.4 scan"), 30 * MIB + 1);
    const invoice = path.join(dir, "invoice.pdf");
    fs.writeFileSync(invoice, "%PDF-1.4 invoice");

    const toasts = () =>
      browser.execute(() =>
        [...document.querySelectorAll(".hd-toast")].map((el) => el.textContent?.trim() ?? ""),
      );
    // A native drop reaches the page as Tauri's `tauri://drag-drop` event with the paths
    // (WebDriver can't drag from the desktop).
    const drop = (paths: string[]) =>
      browser.execute((dropped: string[]) => {
        type Invoke = (cmd: string, args: unknown) => Promise<unknown>;
        const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } })
          .__TAURI_INTERNALS__;
        void internals.invoke("plugin:event|emit", {
          event: "tauri://drag-drop",
          payload: { paths: dropped, position: { x: 10, y: 10 } },
        });
      }, paths);

    try {
      await drop([bigPhoto, bigScan, invoice]);
      const expected = [
        "big-photo.png wasn't added. A photo can be at most 15 MiB.",
        "big-scan.pdf wasn't attached. A document can be at most 30 MiB.",
        "Attached 1 document.",
      ];
      await browser.waitUntil(
        async () => {
          const shown = await toasts();
          return expected.every((text) => shown.some((toast) => toast.includes(text)));
        },
        { timeout: 10000, timeoutMsg: "the drop's messages never all showed" },
      );
      await shot("attachment-size-refusal");
      await expect($(".hd-doc__name=invoice.pdf")).toExist();
      await expect($(".hd-doc__name=big-scan.pdf")).not.toExist();
      // Only the photo the first journey added.
      await expect($$(".hd-photo")).toBeElementsArrayOfSize(1);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  // Code scanning alert paths/cwe-73 on add_document_from_path (amended 2026-11-19 to
  // 001 FR-010): the backend reads only a file the user dropped onto the window, once,
  // whatever path the page names. The file is in the sandbox, which the run removes.
  it("attaches only a file the user dropped, and only once (001 FR-010)", async () => {
    const dir = path.join(scratchDocuments(), "drops");
    fs.mkdirSync(dir, { recursive: true });
    const statement = path.join(dir, "statement.txt");
    fs.writeFileSync(statement, "never dropped onto HoploDex");
    const listed = (await invokeCommand("list_firearms", { input: { query: "" } })) as {
      groups: { firearms: { id: number }[] }[];
    };
    const owner = { kind: "firearm", id: listed.groups[0].firearms[0].id };
    const attach = () => invokeFailure("add_document_from_path", { owner, path: statement });

    expect(await attach()).toMatchObject({ code: "VALIDATION_ERROR" });
    // The same answer for a file that isn't there: nothing tells the page which exist.
    const missing = await invokeFailure("add_document_from_path", {
      owner,
      path: path.join(dir, "missing.txt"),
    });
    expect(missing).toEqual(await attach());
    await expect($(".hd-doc__name=statement.txt")).not.toExist();

    await dropFiles([statement]);
    await $(".hd-doc__name=statement.txt").waitForExist({
      timeout: 10000,
      timeoutMsg: "the dropped file was never attached",
    });
    expect(await attach()).toMatchObject({ code: "VALIDATION_ERROR" });
    await expect($$(".hd-doc__name=statement.txt")).toBeElementsArrayOfSize(1);
  });

  // 001 US4-5: no decrypted copy outlives the session (001 FR-035, SC-010).
  // relaunchApp() kills the app with SIGKILL, without letting it run its exit
  // handler, which makes it a faithful crash: whatever 001 US4-4's "Open"
  // left behind must be swept at the next launch. Clean exit (window closed, or
  // SIGTERM/SIGHUP/SIGINT) is checked against the real binary by
  // e2e/scripts/quit-cleanup.py.
  it("deletes the opened copy at the next launch after an abrupt termination (001 US4-5)", async function () {
    if (!openedRoot) return this.skip();
    expect(filesUnder(openedRoot).length).toBe(1);

    // The relaunch opens no database: the sweep runs at startup, before the
    // chooser (001 FR-035).
    await relaunchApp();

    await browser.waitUntil(async () => filesUnder(openedRoot).length === 0, {
      timeout: 10000,
      timeoutMsg: "a decrypted document copy survived a relaunch",
    });
  });
  it("refuses every request that would leave the device (001 FR-021, SC-008)", async () => {
    // A restrictive Content-Security-Policy is what stops the webview, and so
    // anything the UI is ever made to run, from sending records anywhere.
    const violations: string[] = await browser.execute(async () => {
      const blocked: string[] = [];
      document.addEventListener("securitypolicyviolation", (e) =>
        blocked.push(e.effectiveDirective),
      );
      const attempts = [
        fetch("https://example.com/collect").catch(() => {}),
        new Promise<void>((resolve) => {
          const img = new Image();
          img.onerror = () => resolve();
          img.onload = () => resolve();
          img.src = "https://example.com/pixel.png";
        }),
      ];
      await Promise.all(attempts);
      await new Promise((resolve) => setTimeout(resolve, 300));
      return blocked;
    });

    expect(violations).toContain("connect-src");
    expect(violations).toContain("img-src");
  });

  // #73: the content security policy governs what the page fetches, not where
  // the window goes. The main window has a native navigation allowlist
  // (services::main_navigation), so a navigation to a page on the loopback is
  // refused: the window stays on the app and the page is never requested. On
  // Windows that takes the main web view's request filter too: WebView2 may
  // send the GET before the navigation handler has answered.
  it("refuses a navigation of the window to another page (#73)", async () => {
    const requests: string[] = [];
    const server = http.createServer((req, res) => {
      requests.push(req.url ?? "");
      res.setHeader("content-type", "text/html");
      res.end("<!doctype html><title>elsewhere</title><p>not the app</p>");
    });
    const proxy = http.createServer((req, res) => {
      if (req.url?.includes("/leak")) requests.push(req.url);
      res.destroy();
    });
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    try {
      if (process.platform === "win32") {
        await new Promise<void>((resolve, reject) =>
          proxy.once("error", reject).listen(9, "127.0.0.1", resolve),
        );
      }
      const { port } = server.address() as AddressInfo;
      // Each way names itself in the URL, so a failure says which got out.
      const target = (way: string) => `http://127.0.0.1:${port}/leak?records=secret&way=${way}`;
      const appHref: string = await browser.execute(() => window.location.href);

      // Each way a page can leave: setting the location, replacing it, a link
      // (in the window and in a new one), and a new window. Each starts from
      // a timer, so the script returns before the navigation does. (The CSP
      // forbids eval, so each is written out.)
      await browser.execute((url: string) => {
        setTimeout(() => {
          window.location.href = url;
        }, 0);
      }, target("href"));
      await browser.pause(500);
      await browser.execute((url: string) => {
        setTimeout(() => {
          window.location.replace(url);
        }, 0);
      }, target("replace"));
      await browser.pause(500);
      await browser.execute((url: string) => {
        setTimeout(() => {
          const link = document.createElement("a");
          link.href = url;
          document.body.appendChild(link);
          link.click();
          link.remove();
        }, 0);
      }, target("link"));
      await browser.pause(500);
      await browser.execute((url: string) => {
        setTimeout(() => {
          const link = document.createElement("a");
          link.href = url;
          link.target = "_blank";
          document.body.appendChild(link);
          link.click();
          link.remove();
        }, 0);
      }, target("link-blank"));
      await browser.pause(500);
      await browser.execute((url: string) => {
        setTimeout(() => {
          window.open(url, "_blank");
        }, 0);
      }, target("window-open"));
      // Long enough for a navigation that was allowed to have loaded.
      await browser.pause(1500);

      expect(requests).toEqual([]);
      expect(await browser.execute(() => window.location.href)).toBe(appHref);
      expect(await browser.execute(() => document.title)).not.toBe("elsewhere");
      // The app is still there and answers.
      await expect($$("#root > *")).toBeElementsArrayOfSize({ gte: 1 });
    } finally {
      // WebKit may open a connection to a link's host ahead of the policy
      // decision (a preconnect: no request is sent). Close it, or close()
      // waits for it.
      server.closeAllConnections();
      await new Promise<void>((resolve) => server.close(() => resolve()));
      proxy.closeAllConnections();
      await new Promise<void>((resolve) => proxy.close(() => resolve()));
    }
  });

  // #73, 008 research.md §2 (Windows, 008 T008): on Windows the main web view's request
  // filter (refuse_foreign_documents) is run by WebView2 for every request that
  // matches any filter, including wry's own for the IPC custom protocol, and it
  // answered that protocol's CORS preflight with a header-less 403. Every call
  // then failed over the custom protocol and Tauri fell back to `postMessage`
  // for the page's life. The filter must refuse only foreign documents (the
  // test above), and leave the IPC protocol alone: a call goes over it, is
  // answered, and Tauri doesn't log the fallback.
  it("leaves the IPC custom protocol working beside the document filter (#73)", async () => {
    const seen: { ipcRequests: string[]; rejected: string[]; warnings: string[] } =
      await browser.execute(async () => {
        const ipcUrl = /^(ipc:\/\/|https?:\/\/ipc\.localhost)/;
        const result = {
          ipcRequests: [] as string[],
          rejected: [] as string[],
          warnings: [] as string[],
        };
        const realFetch = window.fetch;
        const realWarn = console.warn;
        window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
          const url = String(input instanceof Request ? input.url : input);
          const call = realFetch.call(window, input, init);
          if (ipcUrl.test(url)) {
            result.ipcRequests.push(url);
            call.catch((error: unknown) => result.rejected.push(`${url}: ${String(error)}`));
          }
          return call;
        };
        console.warn = (...args: unknown[]) => {
          result.warnings.push(args.map(String).join(" "));
          realWarn.apply(console, args);
        };
        try {
          type Invoke = (cmd: string, args: unknown) => Promise<unknown>;
          const invoke = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } })
            .__TAURI_INTERNALS__.invoke;
          // The command's own answer doesn't matter, only that it was given.
          await invoke("get_database_status", {}).catch(() => {});
        } finally {
          window.fetch = realFetch;
          console.warn = realWarn;
        }
        return result;
      });

    // The call went over the custom protocol (so it hadn't already fallen
    // back), and its request, preflight included, was not refused.
    expect(seen.ipcRequests.length).toBeGreaterThan(0);
    expect(seen.rejected).toEqual([]);
    expect(seen.warnings.filter((w) => w.includes("IPC custom protocol failed"))).toEqual([]);
  });

  it("opens a photo's viewer at the size it keeps once the full photo is drawn (#400)", async () => {
    // The journeys above relaunched the app, which comes up at the chooser.
    if (await $("button=Open…").isExisting()) await unlock(E2E_PASSPHRASE);
    await goTo("Collection");
    await addFirearm({
      make: "InsE2EViewer",
      model: "400",
      caliber: "9mm",
      type: "Handgun",
      serial: "VIEWER-1",
    });
    // Larger than its thumbnail, so the viewer would grow as the original replaced it.
    const base64 = await browser.execute(() => {
      const canvas = Object.assign(document.createElement("canvas"), { width: 1200, height: 900 });
      return canvas.toDataURL("image/png").split(",")[1];
    });
    await attachFile('input[aria-label="Add photos"]', {
      name: "wide.png",
      type: "image/png",
      base64,
    });
    await $('button[aria-label="View wide.png"]').waitForExist();

    const { first, settled } = await dialogHeightWhenOpened(
      () => clickEl('button[aria-label="View wide.png"]', { settles: false }),
      { slow: "get_photo_original" },
    );
    expect(first).toBe(settled);
    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
  });

  it("keeps the viewer's size while the next or previous photo loads (#400)", async () => {
    // Another large photo, of a different shape from the one above.
    const base64 = await browser.execute(() => {
      const canvas = Object.assign(document.createElement("canvas"), { width: 1200, height: 600 });
      return canvas.toDataURL("image/png").split(",")[1];
    });
    await attachFile('input[aria-label="Add photos"]', {
      name: "flat.png",
      type: "image/png",
      base64,
    });
    await $('button[aria-label="View flat.png"]').waitForExist();
    await clickEl('button[aria-label="View wide.png"]');

    const height = () =>
      browser.execute(() => document.querySelector<HTMLElement>('[role="dialog"]')!.offsetHeight);
    const drawn = (alt: string) =>
      browser.waitUntil(
        () =>
          browser.execute((wanted: string) => {
            const img = document.querySelector<HTMLImageElement>(`img[alt="${wanted}"]`);
            return Boolean(img?.complete && img.src.startsWith("blob:"));
          }, alt),
        { timeoutMsg: `${alt} was never drawn` },
      );
    // The height once the blurred thumbnail stands in for the original.
    const heightWhileLoading = async (button: string) => {
      await clickEl(`button[aria-label="${button}"]`, { settles: false });
      await browser.waitUntil(() =>
        browser.execute(() =>
          Boolean(document.querySelector<HTMLImageElement>(".hd-viewer__image--loading")?.complete),
        ),
      );
      return height();
    };

    await drawn("Photo 1 of 2");
    const wide = await height();
    await holdBack("get_photo_original", 1500, 2);
    expect(await heightWhileLoading("Next photo")).toBe(wide);
    expect(await heightWhileLoading("Previous photo")).toBe(wide);
    await drawn("Photo 1 of 2");

    await clickEl('button[aria-label="Next photo"]');
    await drawn("Photo 2 of 2");
    expect(await height()).toBeLessThan(wide);

    await pressEscape();
    await $('[role="dialog"]').waitForExist({ reverse: true });
    // Back at the chooser, as the journeys above left the app.
    await switchDatabase();
  });

  // Issue #449: a PNG's rotation tag, which not every web view reads.
  it("shows a PNG with a rotation tag the right way up (001 US4-1)", async () => {
    if (await $("button=Open…").isExisting()) await unlock(E2E_PASSPHRASE);
    await goTo("Collection");
    await addFirearm({
      make: "InsE2ETurned",
      model: "449",
      caliber: "9mm",
      type: "Handgun",
      serial: "TURNED-1",
    });
    // Stored 40 x 20 with red on the left; upright it is 20 x 40, red on top.
    await attachFile('input[aria-label="Add photos"]', {
      name: "turned.png",
      type: "image/png",
      base64: turnedPng(40, 20, 6).toString("base64"),
    });

    const upright = async (selector: string) => {
      let drawn: unknown;
      await browser.waitUntil(
        async () => {
          drawn = await browser.execute((wanted: string) => {
            const img = document.querySelector<HTMLImageElement>(wanted);
            if (!img?.complete || !img.src.startsWith("blob:") || !img.naturalWidth) return null;
            const canvas = document.createElement("canvas");
            [canvas.width, canvas.height] = [img.naturalWidth, img.naturalHeight];
            const context = canvas.getContext("2d")!;
            context.drawImage(img, 0, 0);
            const at = (y: number) => [...context.getImageData(1, y, 1, 1).data.slice(0, 3)];
            return {
              size: [img.naturalWidth, img.naturalHeight],
              top: at(1),
              bottom: at(img.naturalHeight - 2),
            };
          }, selector);
          return drawn != null;
        },
        { timeoutMsg: `${selector} never drew the full photo` },
      );
      expect(drawn).toEqual({ size: [20, 40], top: [255, 0, 0], bottom: [0, 0, 255] });
    };

    // Back to the chooser whatever happens, where the next story starts.
    try {
      await upright(".hd-plate__figure img.hd-plate__photo");
      await clickEl('button[aria-label="View turned.png"]');
      await upright('[role="dialog"] img.hd-viewer__image');
    } finally {
      if (await $('[role="dialog"]').isExisting()) {
        await pressEscape();
        await $('[role="dialog"]').waitForExist({ reverse: true });
      }
      await switchDatabase();
    }
  });
});

const POLICY = "E2E Collector Rider";

/** Waits for an open alert dialog whose text holds `text`. */
async function waitForAlertText(text: string) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted: string) =>
          [...document.querySelectorAll('[role="alertdialog"]')].some((dialog) =>
            dialog.textContent?.includes(wanted),
          ),
        text,
      ),
    { timeout: 10000, timeoutMsg: `no dialog says "${text}"` },
  );
}

describe("019 US1 - Keep a policy's paperwork with the policy", () => {
  const PHOTO_REFUSED =
    "wasn't attached. A policy has no photos; documents can be PDF, TIFF, text, CSV, RTF, Word, spreadsheet or OpenDocument files.";
  const toasts = () =>
    browser.execute(() =>
      [...document.querySelectorAll(".hd-toast")].map((el) => el.textContent?.trim() ?? ""),
    );

  // The story before ends with the app relaunched to the chooser.
  before(async () => {
    await createDatabase({ name: "Policy papers" });
    await goTo("Insurance");
    await clickButton("Add policy");
    await fill("Policy name", POLICY);
    await fill("Policy number", "E2E-118");
    await fill("Insurance company", "Acme Insurance");
    await fill("Coverage starts", "2020-01-01");
    await fill("Coverage ends", "2099-01-01");
    await clickButton("Add policy");
    await $(`article.hd-policy*=${POLICY}`).waitForExist();
  });

  // 019 US1-1 to US1-6 as one journey on the policy's own page: the Documents
  // column beside the card, a file by the chooser and one by a native drop, a
  // photo refused, preview, open in another app, and delete.
  it("attaches, previews, opens elsewhere and deletes a policy's documents (019 US1-1 to US1-6)", async () => {
    await clickButton(POLICY);
    await $(".hd-policy-page__grid .hd-record__side .hd-panel").waitForExist();
    await expect($("button*=Drop the policy, declarations pages")).toExist();

    await attachFile('input[aria-label="Attach documents"]', {
      name: "declarations.pdf",
      type: "application/pdf",
      base64: SAMPLE_PDF_BASE64,
    });
    await $(".hd-doc__name=declarations.pdf").waitForExist();

    const dir = path.join(scratchDocuments(), "policy-drops");
    fs.mkdirSync(dir, { recursive: true });
    const letter = path.join(dir, "letter from the insurer.txt");
    fs.writeFileSync(letter, "Your renewal is enclosed.");
    const photo = path.join(dir, "scan.png");
    fs.writeFileSync(photo, Buffer.from(SAMPLE_PNG_BASE64, "base64"));
    await dropFiles([photo, letter]);
    await $(".hd-doc__name=letter from the insurer.txt").waitForExist({
      timeout: 10000,
      timeoutMsg: "the dropped letter was never attached",
    });
    await browser.waitUntil(
      async () => (await toasts()).some((t) => t.includes(`scan.png ${PHOTO_REFUSED}`)),
      { timeout: 10000, timeoutMsg: "the dropped photo was never refused" },
    );
    await expect($$(".hd-doc")).toBeElementsArrayOfSize(2);
    await shot("019-policy-documents");

    // Preview inside HoploDex (the text viewer needs no PDF surface).
    await openDocument("letter from the insurer.txt");
    await closeViewer();

    // In another app, after the native confirmation, which the E2E build
    // answers "open" (wdio.conf.ts): the copy is the stored bytes.
    await chooseRowAction("declarations.pdf", "Open in another app…");
    await browser.waitUntil(
      async () =>
        (await toasts()).some((t) => t.includes("Opened declarations.pdf in another app.")),
      { timeout: 10000, timeoutMsg: "the policy's document never opened in another app" },
    );
    expect((await toasts()).filter((t) => t.includes("couldn't be opened"))).toEqual([]);
    if (openedRoot) {
      const copies = filesUnder(openedRoot).filter((file) => file.endsWith("declarations.pdf"));
      expect(copies.length).toBe(1);
      expect(fs.readFileSync(copies[0], "utf-8")).toBe("%PDF-1.4 sample receipt contents");
    }

    const asked = await browser.execute((wanted: string) => {
      const button = document.querySelector<HTMLButtonElement>(`button[aria-label="${wanted}"]`);
      button?.click();
      return Boolean(button);
    }, "Delete letter from the insurer.txt");
    expect(asked).toBe(true);
    await waitForAlertText("removed from this policy");
    await clickButton("Delete document");
    await $(".hd-doc__name=letter from the insurer.txt").waitForExist({ reverse: true });
    await expect($$(".hd-doc")).toBeElementsArrayOfSize(1);
  });
});

describe("019 US2 - Delete a policy and its documents together", () => {
  // 019 US2-1 and US2-2: the dialog says the document goes with the policy,
  // and confirming deletes both (the wipe from the file is deletion_wipe_test.rs).
  it("says its documents go with it, and deletes the policy (019 US2-1, US2-2)", async () => {
    await expect($(".hd-doc__name=declarations.pdf")).toExist();
    const opened = await browser.execute((wanted: string) => {
      const button = document.querySelector<HTMLButtonElement>(
        `.hd-policy__actions button[aria-label="${wanted}"]`,
      );
      button?.click();
      return Boolean(button);
    }, `Delete ${POLICY}`);
    expect(opened).toBe(true);
    await waitForAlertText("Its document is deleted with it, and can't be recovered.");
    await shot("019-policy-delete-dialog");
    await clickButton("Delete policy");

    await $("h1=Insurance").waitForExist();
    await settle();
    await expect($(`article.hd-policy*=${POLICY}`)).not.toExist();
  });
});

// 021: the Filter menu's photo choice, the heading that follows the list, and
// Reset all, on the records these journeys add to a database of their own
// (021 plan.md Test Levels). The describes share their records, in order.
const PHOTO = { name: "photo.png", type: "image/png", base64: SAMPLE_PNG_BASE64 };

async function addPhotoHere() {
  await attachFile('input[aria-label="Add photos"]', PHOTO);
  await $(".hd-photo").waitForExist({ timeout: 8000 });
}

async function filterButton(): Promise<string> {
  return (await $('button[aria-label^="Filter"]').getAttribute("aria-label")) ?? "";
}

async function heading(): Promise<string> {
  return (await $(".hd-page-sub").getText()).replace(/\s+/g, " ").trim();
}

async function listedWithPrefix(prefix: string): Promise<string[]> {
  return (await listedNames())
    .map((name) => name.replace(/\s+/g, " "))
    .filter((name) => name.startsWith(prefix))
    .sort();
}

async function waitForListed(prefix: string, expected: string[], what: string) {
  await browser.waitUntil(
    async () => JSON.stringify(await listedWithPrefix(prefix)) === JSON.stringify(expected),
    { timeout: 8000, timeoutMsg: `${what}: listed ${await listedWithPrefix(prefix)}` },
  );
}

describe("021 US1 - See Which Firearms Still Need Photos", () => {
  before(async () => {
    await switchDatabase();
    await createDatabase({ name: "Photo filter" });
    await answerPhotoStorage();
    await addFirearm({
      make: "E2EPhotoFilter",
      model: "Shot",
      caliber: "9mm",
      type: "Handgun",
      serial: "PF-1",
      valueDollars: "1000",
    });
    await addPhotoHere();
    await back();
    for (const [model, serial] of [
      ["Bare", "PF-2"],
      ["Plain", "PF-3"],
    ]) {
      await addFirearm({
        make: "E2EPhotoFilter",
        model,
        caliber: "9mm",
        type: "Handgun",
        serial,
        valueDollars: "500",
      });
      await back();
    }
  });

  it("lists only the firearms without photos, and one leaves the list once it has a photo (021 US1-1, US1-3, FR-008)", async () => {
    await search("E2EPhotoFilter");
    await filter("Without photos");
    await waitForListed(
      "E2EPhotoFilter",
      ["E2EPhotoFilter Bare", "E2EPhotoFilter Plain"],
      "Without photos",
    );
    expect(await filterButton()).toBe("Filter, 1 on");

    // The filter is the page's for the session: a trip away keeps it.
    await goTo("Accessories");
    await goTo("Collection");
    await waitForListed(
      "E2EPhotoFilter",
      ["E2EPhotoFilter Bare", "E2EPhotoFilter Plain"],
      "after a trip to Accessories",
    );
    expect(await filterButton()).toBe("Filter, 1 on");

    await openFirearm("E2EPhotoFilter Bare");
    await addPhotoHere();
    await back();
    await waitForListed("E2EPhotoFilter", ["E2EPhotoFilter Plain"], "after Bare got a photo");
  });
});

describe("021 US2 - Find Firearms That Have Photos", () => {
  it("lists only the firearms with photos (021 US2-1)", async () => {
    await filter("With photos");
    await waitForListed(
      "E2EPhotoFilter",
      ["E2EPhotoFilter Bare", "E2EPhotoFilter Shot"],
      "With photos",
    );
    expect(await rowThumbnail("E2EPhotoFilter Shot")).toBe("photo");
  });
});

describe("021 US4 - See the Count and Value of What Is Shown", () => {
  it("counts the shown firearms and their value in the heading (021 US4-1)", async () => {
    await browser.waitUntil(async () => (await heading()).startsWith("2 of "), {
      timeout: 8000,
      timeoutMsg: "the heading never counted the two shown",
    });
    expect(await heading()).toBe("2 of 3 firearms · $1,500 of $2,000 estimated replacement value");
  });
});

describe("021 US3 - Combine Filters and Search, and Reset Them in One Click", () => {
  it("clears the search and the filters with Reset all (021 US3-5)", async () => {
    await clickButton("Reset all");
    await browser.waitUntil(async () => (await filterButton()) === "Filter, None", {
      timeout: 5000,
      timeoutMsg: "the filters were never reset",
    });
    expect(await $('input[type="search"]').getValue()).toBe("");
    await waitForListed(
      "E2EPhotoFilter",
      ["E2EPhotoFilter Bare", "E2EPhotoFilter Plain", "E2EPhotoFilter Shot"],
      "after Reset all",
    );
    expect(await heading()).not.toContain(" of ");
    await expect($("button=Reset all")).not.toExist();
  });
});

describe("021 US5 - Filter the Accessories Page the Same Way", () => {
  it("lists only the accessories without photos, counted in the heading, and resets (021 US5-1)", async () => {
    await createAccessory({ kind: "Sling", make: "E2EPhotoFilter", model: "Sling" });
    // The Optic through the dialog: saving refreshes the page's records, the
    // Sling made above included, and opens the Optic's record.
    await goTo("Accessories");
    await clickButton("Add accessory");
    await $('[role="dialog"]').waitForExist();
    await selectOption("Kind", "Optic");
    await fill("Make", "E2EPhotoFilter");
    await fill("Model", "Optic");
    await clickButton("Save");
    await browser.waitUntil(async () => !(await $('[role="dialog"]').isExisting()), {
      timeout: 8000,
      timeoutMsg: "the Add accessory dialog never closed",
    });
    await $("#record-name").waitForExist({ timeout: 8000 });
    await addPhotoHere();
    await back();

    await search("E2EPhotoFilter");
    await filter("Without photos");
    await waitForListed("E2EPhotoFilter", ["E2EPhotoFilter Sling · Sling"], "Without photos");
    await browser.waitUntil(async () => (await heading()) === "1 of 2 accessories", {
      timeout: 8000,
      timeoutMsg: "the Accessories heading never counted the one shown",
    });

    await clickButton("Reset all");
    await browser.waitUntil(async () => (await filterButton()) === "Filter, None", {
      timeout: 5000,
      timeoutMsg: "the Accessories filters were never reset",
    });
    await waitForListed(
      "E2EPhotoFilter",
      ["E2EPhotoFilter Optic · Optic", "E2EPhotoFilter Sling · Sling"],
      "after Reset all",
    );
  });
});

/** A receipt on the record page that is open (034). */
async function addDocumentHere() {
  await attachFile('input[aria-label="Attach documents"]', {
    name: "receipt.pdf",
    type: "application/pdf",
    base64: SAMPLE_PDF_BASE64,
  });
  await $(".hd-doc__name=receipt.pdf").waitForExist({ timeout: 8000 });
}

describe("034 US1 - See Which Firearms Still Need Their Papers", () => {
  before(async () => {
    await switchDatabase();
    await createDatabase({ name: "Documents filter" });
    await addFirearm({
      make: "E2EDocFilter",
      model: "Receipt",
      caliber: "9mm",
      type: "Handgun",
      serial: "DF-1",
      valueDollars: "1000",
    });
    await addDocumentHere();
    await back();
    for (const [model, serial] of [
      ["Bare", "DF-2"],
      ["Plain", "DF-3"],
    ]) {
      await addFirearm({
        make: "E2EDocFilter",
        model,
        caliber: "9mm",
        type: "Handgun",
        serial,
        valueDollars: "500",
      });
      await back();
    }
  });

  it("lists only the firearms without documents, and one leaves the list once it has one (034 US1-1, US1-3, FR-011)", async () => {
    await search("E2EDocFilter");
    await filter("Without documents");
    await waitForListed(
      "E2EDocFilter",
      ["E2EDocFilter Bare", "E2EDocFilter Plain"],
      "Without documents",
    );
    expect(await filterButton()).toBe("Filter, 1 on");

    // The filter is the page's for the session: a trip away keeps it.
    await goTo("Accessories");
    await goTo("Collection");
    await waitForListed(
      "E2EDocFilter",
      ["E2EDocFilter Bare", "E2EDocFilter Plain"],
      "after a trip to Accessories",
    );
    expect(await filterButton()).toBe("Filter, 1 on");

    await openFirearm("E2EDocFilter Bare");
    await addDocumentHere();
    await back();
    await waitForListed("E2EDocFilter", ["E2EDocFilter Plain"], "after Bare got a document");
  });
});

describe("034 US2 - Find Firearms That Have Documents", () => {
  it("lists only the firearms with documents (034 US2-1)", async () => {
    await filter("With documents");
    await waitForListed(
      "E2EDocFilter",
      ["E2EDocFilter Bare", "E2EDocFilter Receipt"],
      "With documents",
    );
  });
});

describe("034 US4 - See the Count and Value of What Is Shown", () => {
  it("counts the shown firearms and their value in the heading (034 US4-1)", async () => {
    await browser.waitUntil(async () => (await heading()).startsWith("2 of "), {
      timeout: 8000,
      timeoutMsg: "the heading never counted the two shown",
    });
    expect(await heading()).toBe("2 of 3 firearms · $1,500 of $2,000 estimated replacement value");
  });
});

describe("034 US3 - Combine It with the Other Filters and Reset in One Click", () => {
  it("clears the search and the filter with Reset all (034 US3-4)", async () => {
    await clickButton("Reset all");
    await browser.waitUntil(async () => (await filterButton()) === "Filter, None", {
      timeout: 5000,
      timeoutMsg: "the filters were never reset",
    });
    expect(await $('input[type="search"]').getValue()).toBe("");
    await waitForListed(
      "E2EDocFilter",
      ["E2EDocFilter Bare", "E2EDocFilter Plain", "E2EDocFilter Receipt"],
      "after Reset all",
    );
    expect(await heading()).not.toContain(" of ");
    await expect($("button=Reset all")).not.toExist();
  });
});

describe("034 US5 - Filter the Accessories Page the Same Way", () => {
  it("lists only the accessories with documents, counted in the heading, and resets (034 US5-1)", async () => {
    await createAccessory({ kind: "Sling", make: "E2EDocFilter", model: "Sling" });
    await goTo("Accessories");
    await clickButton("Add accessory");
    await $('[role="dialog"]').waitForExist();
    await selectOption("Kind", "Optic");
    await fill("Make", "E2EDocFilter");
    await fill("Model", "Optic");
    await clickButton("Save");
    await browser.waitUntil(async () => !(await $('[role="dialog"]').isExisting()), {
      timeout: 8000,
      timeoutMsg: "the Add accessory dialog never closed",
    });
    await $("#record-name").waitForExist({ timeout: 8000 });
    await addDocumentHere();
    await back();

    await search("E2EDocFilter");
    await filter("With documents");
    await waitForListed("E2EDocFilter", ["E2EDocFilter Optic · Optic"], "With documents");
    await browser.waitUntil(async () => (await heading()) === "1 of 2 accessories", {
      timeout: 8000,
      timeoutMsg: "the Accessories heading never counted the one shown",
    });

    await clickButton("Reset all");
    await browser.waitUntil(async () => (await filterButton()) === "Filter, None", {
      timeout: 5000,
      timeoutMsg: "the Accessories filters were never reset",
    });
    await waitForListed(
      "E2EDocFilter",
      ["E2EDocFilter Optic · Optic", "E2EDocFilter Sling · Sling"],
      "after Reset all",
    );
  });
});

describe("034 US6 - Find the Policies Missing Their Documents", () => {
  const policyNames = () =>
    browser.execute(() =>
      [...document.querySelectorAll(".hd-policy__name")].map((el) => el.textContent?.trim() ?? ""),
    );
  async function waitForPolicies(expected: string[], what: string) {
    await browser.waitUntil(
      async () => JSON.stringify((await policyNames()).sort()) === JSON.stringify(expected),
      { timeout: 8000, timeoutMsg: `${what}: shown ${JSON.stringify(await policyNames())}` },
    );
  }

  before(async () => {
    await goTo("Insurance");
    for (const [name, number] of [
      ["E2E Filed Policy", "DF-P1"],
      ["E2E Bare Policy", "DF-P2"],
    ]) {
      await clickButton("Add policy");
      await fill("Policy name", name);
      await fill("Policy number", number);
      await fill("Insurance company", "Acme Insurance");
      await fill("Coverage starts", "2020-01-01");
      await fill("Coverage ends", "2099-01-01");
      await clickButton("Add policy");
      await $(`article.hd-policy*=${name}`).waitForExist();
    }
    await clickButton("E2E Filed Policy");
    await $(".hd-policy-page__grid .hd-record__side .hd-panel").waitForExist();
    await addDocumentHere();
    await back();
  });

  it("lists only the policies without documents, counted in the heading, and resets (034 US6-1, US6-4)", async () => {
    await filter("Without documents");
    await waitForPolicies(["E2E Bare Policy"], "Without documents");
    expect(await filterButton()).toBe("Filter, 1 on");
    await expect($("#policies-title .hd-section-title__count")).toHaveText("1 of 2");

    await filter("With documents");
    await waitForPolicies(["E2E Filed Policy"], "With documents");

    await clickButton("Reset all");
    await browser.waitUntil(async () => (await filterButton()) === "Filter, None", {
      timeout: 5000,
      timeoutMsg: "the Insurance filter was never reset",
    });
    await waitForPolicies(["E2E Bare Policy", "E2E Filed Policy"], "after Reset all");
    await expect($("button=Reset all")).not.toExist();
  });
});

// Feature 030's journeys, one per story (030 plan.md Test Levels). The describes
// share their records and one slideshow, in order. The order itself, the
// controls' fading and the caption's color are Vitest.
const MAKE = "E2ESlideshow";

/** The id of the photo on screen, once one is up. */
async function photoOnScreen(): Promise<string> {
  await $("[data-photo]").waitForExist({ timeout: 8000 });
  return (await $("[data-photo]").getAttribute("data-photo")) ?? "";
}

/** Waits for a photo other than `before` to come on screen, and returns it. */
async function nextPhoto(before: string, timeout = 8000): Promise<string> {
  await browser.waitUntil(async () => (await photoOnScreen()) !== before, {
    timeout,
    timeoutMsg: `the slideshow stayed on photo ${before}`,
  });
  return photoOnScreen();
}

/** The name the photo on screen belongs to. */
async function photoName(): Promise<string> {
  return (await $("img.hd-show__photo[data-photo]").getAttribute("alt")) ?? "";
}

/** Picks `item` of the Options menu's group `group`. */
async function slideshowOption(group: string, item: string) {
  await openMenu(".hd-show__options");
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted: string, label: string) => {
          const found = [...document.querySelectorAll('[role="menu"] [role="group"]')]
            .find(
              (g) =>
                document.getElementById(g.getAttribute("aria-labelledby") ?? "")?.textContent ===
                wanted,
            )
            ?.querySelectorAll<HTMLElement>('[role="menuitemradio"]');
          const choice = [...(found ?? [])].find((m) => m.textContent?.trim() === label);
          choice?.click();
          return Boolean(choice);
        },
        group,
        item,
      ),
    { timeout: 5000, timeoutMsg: `no "${item}" under "${group}" in Options` },
  );
  await browser.waitUntil(async () => !(await $('[role="menu"]').isExisting()), {
    timeoutMsg: "the Options menu never closed",
  });
}

async function captionLines(): Promise<string[]> {
  return browser.execute(() =>
    [...(document.querySelector(".hd-show__caption")?.children ?? [])].map(
      (child) => child.textContent ?? "",
    ),
  );
}

async function waitForFullScreen(wanted: boolean) {
  await browser.waitUntil(async () => (await windowIsFullScreen()) === wanted, {
    timeout: 10000,
    timeoutMsg: `the window never ${wanted ? "entered" : "left"} full screen`,
  });
}

describe("030 US1 - Watch the Collection as a Slideshow", () => {
  before(async () => {
    await switchDatabase();
    await createDatabase({ name: "Slideshow" });
    await answerPhotoStorage();
    for (const [model, serial] of [
      ["First", "SS-SERIAL-1"],
      ["Second", "SS-SERIAL-2"],
      ["Bare", "SS-SERIAL-3"],
    ]) {
      await addFirearm({ make: MAKE, model, caliber: "9mm", type: "Handgun", serial });
      if (model !== "Bare") await addPhotoHere();
      await back();
    }
    await createAccessory({ kind: "Optic", make: MAKE, model: "Optic" });
    await goTo("Accessories");
    await clickButton("Add accessory");
    await $('[role="dialog"]').waitForExist();
    await selectOption("Kind", "Sling");
    await fill("Make", MAKE);
    await fill("Model", "Sling");
    await clickButton("Save");
    await $("#record-name").waitForExist({ timeout: 8000 });
    await addPhotoHere();
    await goTo("Collection");
  });

  // 030 US1-1, US1-2: it plays by itself, over firearms with photos alone.
  it("starts from the collection and moves on by itself, past firearms without photos", async () => {
    await clickButton("Slideshow");
    const first = await photoOnScreen();
    await expect($(".hd-topbar")).not.toBeDisplayed();
    // 030 FR-008: dark under the app's light theme too, its controls' text light.
    const underLight = await browser.execute(() => {
      document.documentElement.setAttribute("data-theme", "light");
      const color = getComputedStyle(document.querySelector(".hd-show__options")!).color;
      document.documentElement.removeAttribute("data-theme");
      return color;
    });
    expect(underLight).toBe("rgb(233, 237, 247)");
    // The photo decoded: a refused blob URL would leave it empty.
    await browser.waitUntil(
      () =>
        browser.execute(
          () =>
            (document.querySelector<HTMLImageElement>("img[data-photo]")?.naturalWidth ?? 0) > 0,
        ),
      { timeoutMsg: "the photo never rendered" },
    );
    const names = [await photoName()];
    await slideshowOption("Time per photo", "5 seconds");
    const second = await nextPhoto(first, 15000);
    names.push(await photoName());
    await nextPhoto(second, 15000);
    names.push(await photoName());
    // Two firearms with photos take turns; the third, without, never shows.
    expect(names[1]).not.toBe(names[0]);
    expect(names[2]).toBe(names[0]);
    expect([...new Set(names)].sort()).toEqual([`${MAKE} First`, `${MAKE} Second`]);
  });
});

describe("030 US2 - Move Through It by Hand", () => {
  // 030 US2-1, US2-2, US2-4, US2-7, US2-8.
  it("goes forward and back by key, pauses, fills the screen and closes", async () => {
    await browser.keys([" "]);
    await $("button=Play").waitForExist();
    const first = await photoOnScreen();
    await browser.keys(["ArrowRight"]);
    const second = await nextPhoto(first);
    await browser.keys(["ArrowLeft"]);
    expect(await nextPhoto(second)).toBe(first);
    await browser.keys(["ArrowRight"]);
    expect(await nextPhoto(first)).toBe(second);

    expect(await windowIsFullScreen()).toBe(false);
    await browser.keys(["f"]);
    await waitForFullScreen(true);
    await browser.keys(["f"]);
    await waitForFullScreen(false);
    // Closing ends the full screen the slideshow started.
    await browser.keys(["f"]);
    await waitForFullScreen(true);
    await browser.keys(["Escape"]);
    await expect($(".hd-show")).not.toExist();
    await waitForFullScreen(false);
    await expect($("h1=Collection")).toBeDisplayed();
  });
});

describe("030 US3 - See What a Photo Is, and Open Its Record", () => {
  // 030 US3-1, US3-4, US3-6, US3-9. The keyboard-alone journey (030 SC-005) is
  // AppShell.test.tsx: WebDriver's keys neither move focus nor press a button.
  it("captions the photo, opens its record and comes back to it, paused", async () => {
    await clickButton("Slideshow");
    await photoOnScreen();
    await browser.keys(["i"]);
    await $(".hd-show__caption").waitForExist();
    const photo = await photoOnScreen();
    const name = await photoName();
    expect(await captionLines()).toEqual([name, "Handgun", "Open record"]);
    // No serial number or caliber anywhere on the screen (030 FR-020).
    const page = await browser.execute(() => document.querySelector(".hd-show")!.innerHTML);
    expect(page).not.toMatch(/SS-SERIAL|9mm/);

    await clickButton("Open record");
    await $("#record-name").waitForExist({ timeout: 8000 });
    expect((await $("#record-name").getText()).replace(/\s+/g, " ")).toBe(name);
    expect((await backLinkShown()).label).toBe("Slideshow");
    await pressEscape();
    expect(await photoOnScreen()).toBe(photo);
    await $("button=Play").waitForExist();
    await expect($(".hd-show__caption")).toExist();
  });
});

describe("030 US4 - Include Accessory Photos", () => {
  // 030 US4-1, US4-2, US4-5.
  it("shows accessory photos once Options includes them, and opens an accessory", async () => {
    const seen = async () => {
      const names = new Set<string>();
      for (let i = 0; i < 6; i++) {
        const before = await photoOnScreen();
        names.add(await photoName());
        await browser.keys(["ArrowRight"]);
        await nextPhoto(before);
      }
      return [...names].sort();
    };
    expect(await seen()).toEqual([`${MAKE} First`, `${MAKE} Second`]);
    await slideshowOption("Accessory photos", "Show");
    expect(await seen()).toEqual([`${MAKE} First`, `${MAKE} Second`, `${MAKE} Sling`]);

    while ((await photoName()) !== `${MAKE} Sling`) {
      const before = await photoOnScreen();
      await browser.keys(["ArrowRight"]);
      await nextPhoto(before);
    }
    expect(await captionLines()).toEqual([`${MAKE} Sling`, "Sling", "Open record"]);
    await clickButton("Open record");
    await $("#record-name").waitForExist({ timeout: 8000 });
    expect((await backLinkShown()).label).toBe("Slideshow");
    await back();
    await photoOnScreen();
    await clickButton("Close");
    await expect($("h1=Collection")).toBeDisplayed();
  });
});

// 040: a journey per story, each with a database of its own, since the answers
// differ. The refusals, Cancel, the batch and each example of each rule are
// Rust and Vitest (photo_storage_test.rs, PhotoStorageQuestion.test.tsx,
// DatabaseSettingsDialog.photos.test.tsx).
describe("040 US1 - Choose How the Database Stores Photos", () => {
  before(async () => {
    await switchDatabase();
    await createDatabase({ name: "Photo storage" });
    await addFirearm({
      make: "E2EPhotoStorage",
      model: "One",
      caliber: "9mm",
      type: "Handgun",
      serial: "PS-1",
    });
  });

  it("asks before the first photo, stores it with the answers and shows them in Database settings (040 US1-1)", async () => {
    const photo = path.join(scratchDocuments(), "first-photo.png");
    fs.writeFileSync(photo, Buffer.from(SAMPLE_PNG_BASE64, "base64"));
    await dropFiles([photo]);

    const dialog = await $('[role="dialog"]');
    await dialog.waitForExist({ timeout: 8000 });
    await expect(dialog.$("h2=How should this database store photos?")).toExist();
    await expect($(".hd-photo")).not.toExist();
    await clickEl("span=Smaller copies");
    await clickEl("span=Remove location only");
    await clickButton("Add photo");
    await $(".hd-photo").waitForExist({ timeout: 8000 });

    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await expect($('input[type="radio"][value="smaller"]')).toBeChecked();
    await expect($('input[type="radio"][value="removeLocation"]')).toBeChecked();
    await clickButton("Cancel");
  });
});

/** A database of its own, on the page of a new record to add photos to. */
async function photoRecord(name: string): Promise<number> {
  await switchDatabase();
  await createDatabase({ name });
  await addFirearm({
    make: "E2EPhoto",
    model: name,
    caliber: "9mm",
    type: "Handgun",
    serial: "PS-1",
  });
  const listed = (await invokeCommand("list_firearms", { input: {} })) as {
    groups: { firearms: { id: number }[] }[];
  };
  return listed.groups[0].firearms[0].id;
}

/** `bytes` as a file to drop. */
function photoFile(name: string, bytes: Buffer): string {
  const file = path.join(scratchDocuments(), name);
  fs.writeFileSync(file, bytes);
  return file;
}

/** The record's photos as stored, in the order they were added. */
async function storedPhotos(firearm: number): Promise<{ mimeType: string; bytes: Buffer }[]> {
  const photos = (await invokeCommand("list_photos", {
    owner: { kind: "firearm", id: firearm },
  })) as { id: number; mimeType: string }[];
  const stored = [];
  for (const { id, mimeType } of [...photos].sort((a, b) => a.id - b.id)) {
    const bytes = (await invokeCommand("get_photo_original", { photoId: id })) as number[];
    stored.push({ mimeType, bytes: Buffer.from(bytes) });
  }
  return stored;
}

/** Waits for the record to show `count` photos, and returns them as stored. */
async function addedPhotos(firearm: number, count: number) {
  await browser.waitUntil(async () => (await $$(".hd-photo").length) === count, {
    timeout: 15000,
    timeoutMsg: `the record never showed ${count} photos`,
  });
  return storedPhotos(firearm);
}

/** Drops the first photo of a database and answers the question it asks. */
async function addFirstPhoto(file: string, ...answers: string[]) {
  await dropFiles([file]);
  await $("h2=How should this database store photos?").waitForExist({ timeout: 8000 });
  for (const answer of answers) await clickEl(`span=${answer}`);
  await clickButton("Add photo");
  await $('[role="dialog"]').waitForExist({ reverse: true, timeout: 15000 });
}

async function changePhotoAnswers(...answers: string[]) {
  await chooseMenuItem("button.hd-db-menu", "Database settings…");
  await $('[role="dialog"]').waitForExist();
  for (const answer of answers) await clickEl(`span=${answer}`);
  await clickButton("Save");
  await $('[role="dialog"]').waitForExist({ reverse: true });
}

/** A PNG's or JPEG's long side, from its header. */
function longSide(bytes: Buffer): number {
  if (bytes[0] === 0x89) return Math.max(bytes.readUInt32BE(16), bytes.readUInt32BE(20));
  for (let at = 2; at + 9 < bytes.length; at += 2 + bytes.readUInt16BE(at + 2)) {
    // A frame header: SOF0 to SOF2.
    if (bytes[at + 1] >= 0xc0 && bytes[at + 1] <= 0xc2) {
      return Math.max(bytes.readUInt16BE(at + 5), bytes.readUInt16BE(at + 7));
    }
  }
  throw new Error("no JPEG frame header");
}

describe("040 US2 - Store Full Size or Smaller Copies", () => {
  it("stores a smaller copy of a large photo and a small one untouched, and under Full size the large one as it is (040 US2-1 to US2-3)", async () => {
    const firearm = await photoRecord("Photo sizes");
    const large = pngPhoto({ width: 3600, height: 400, noisy: true });
    const small = pngPhoto();

    await addFirstPhoto(photoFile("large.png", large), "Smaller copies", "Keep all");
    await dropFiles([photoFile("small.png", small)]);
    const [copy, untouched] = await addedPhotos(firearm, 2);

    expect(copy.mimeType).toBe("image/jpeg");
    expect(longSide(copy.bytes)).toBeLessThanOrEqual(3200);
    expect(copy.bytes.length).toBeLessThan(large.length);
    expect(untouched.bytes.equals(small)).toBe(true);

    await changePhotoAnswers("Full size");
    await dropFiles([photoFile("large-again.png", large)]);
    const stored = await addedPhotos(firearm, 3);
    expect(stored[2].mimeType).toBe("image/png");
    expect(stored[2].bytes.equals(large)).toBe(true);
  });
});

describe("040 US3 - Keep or Remove the Details Saved Inside Photos", () => {
  it("keeps the location and camera details, removes the location alone, or removes both, as answered (040 US3-1 to US3-3)", async () => {
    const firearm = await photoRecord("Photo details");
    const photo = pngPhoto({ details: true });
    const found = (bytes: Buffer) => ({
      location: bytes.includes(LOCATION_MARKER),
      camera: bytes.includes(CAMERA_MARKER),
    });

    await addFirstPhoto(photoFile("keep.png", photo), "Full size", "Keep all");
    const [kept] = await addedPhotos(firearm, 1);
    // Both markers, which also shows that the fixture carries them.
    expect(found(kept.bytes)).toEqual({ location: true, camera: true });

    await changePhotoAnswers("Remove location only");
    await dropFiles([photoFile("no-location.png", photo)]);
    expect(found((await addedPhotos(firearm, 2))[1].bytes)).toEqual({
      location: false,
      camera: true,
    });

    await changePhotoAnswers("Remove all");
    await dropFiles([photoFile("no-details.png", photo)]);
    expect(found((await addedPhotos(firearm, 3))[2].bytes)).toEqual({
      location: false,
      camera: false,
    });
  });
});

describe("040 US4 - Never Store a Video", () => {
  it("stores a photo's still without the video appended to it, even at full size with all details (040 US4-1)", async () => {
    const firearm = await photoRecord("Photo videos");
    const still = pngPhoto({ details: true });

    await addFirstPhoto(photoFile("motion.png", withVideo(still)), "Full size", "Keep all");
    const [stored] = await addedPhotos(firearm, 1);

    expect(stored.bytes.includes("ftyp")).toBe(false);
    expect(stored.bytes.includes(VIDEO_MARKER)).toBe(false);
    expect(stored.bytes.equals(still)).toBe(true);
  });
});

describe("040 US5 - Change the Answers in Database Settings", () => {
  it("answers one question before the first photo, then changes the answers without touching stored photos (040 US5-1 to US5-3)", async () => {
    const firearm = await photoRecord("Photo answers");
    const photo = pngPhoto({ details: true });

    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    await expect($('[role="dialog"]*=Not chosen yet')).toExist();
    await clickEl("span=Full size");
    await clickButton("Save");
    await $('[role="dialog"]').waitForExist({ reverse: true });

    // The question opens with the answer already given.
    await dropFiles([photoFile("first.png", photo)]);
    await $("h2=How should this database store photos?").waitForExist({ timeout: 8000 });
    await expect($('input[type="radio"][value="full"]')).toBeChecked();
    await clickEl("span=Keep all");
    await clickButton("Add photo");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    const [first] = await addedPhotos(firearm, 1);
    expect(first.bytes.equals(photo)).toBe(true);

    await changePhotoAnswers("Remove all");
    await dropFiles([photoFile("second.png", photo)]);
    const [unchanged, second] = await addedPhotos(firearm, 2);
    expect(unchanged.bytes.equals(first.bytes)).toBe(true);
    expect(second.bytes.includes(LOCATION_MARKER)).toBe(false);
    expect(second.bytes.includes(CAMERA_MARKER)).toBe(false);
  });
});
