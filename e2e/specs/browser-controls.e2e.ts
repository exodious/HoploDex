import { randomBytes } from "node:crypto";
import dgram from "node:dgram";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import {
  HAS_REAL_INPUT,
  realClick,
  realKey,
  realMouseButton,
  realWheel,
  skipWithoutRealInput,
} from "../support/realInput";
import { relaunchApp } from "../support/app";
import { addLocation } from "../support/locations";
import { resizeWindow, shot } from "../support/screenshots";
import {
  $,
  addFirearm,
  browser,
  choose,
  chooseMenuItem,
  clickButton,
  createDatabase,
  expect,
  goTo,
  openFirearm,
  pressEscape,
  scratchDocuments,
  settle,
  waitForChooser,
} from "../support/ui";
import {
  brokenWords,
  keepsPinch,
  pageZoom,
  pinch,
  pinchScale,
  pressZoomKey,
  sidewaysOverflow,
  waitForZoom,
  zoomTo,
} from "../support/zoom";

/**
 * End-to-end coverage of 008 US3 (browser controls, #40; 008 spec.md FR-010 to
 * FR-013, 008 contracts/ui.md) against the real built app. The E2E build
 * installs the controls like a release build does (008 research.md §15), so
 * this runs them: the page's own layer, here (008 research.md §12); what each
 * OS's menus offer is the window controls check's (008 research.md §13, §18).
 *
 * The page side runs on every OS. The real keyboard and the mouse's back and
 * forward buttons, which reach the web view before the page does, run on
 * Linux only (XTest, support/realInput.ts).
 */

const folder = `${scratchDocuments()}/BrowserControls`;
const firearm = {
  make: "Controlled",
  model: "One",
  caliber: "9mm",
  type: "Handgun" as const,
  serial: "BC-1",
};
const MOD = process.platform === "darwin" ? "meta" : "ctrl";

/** Dispatches a `contextmenu` at the middle of the first element matching
 * `selector` (or, with `inSelection`, of the document's selected text, which
 * is narrower than the element holding it) and says whether the page
 * canceled it. */
function contextMenuCanceled(selector: string, inSelection = false): Promise<boolean> {
  return browser.execute(
    (css: string, selected: boolean) => {
      const element = document.querySelector(css);
      if (!element) throw new Error(`nothing matches ${css}`);
      const r = selected
        ? window.getSelection()!.getRangeAt(0).getClientRects()[0]
        : element.getBoundingClientRect();
      const event = new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        button: 2,
        clientX: r.left + r.width / 2,
        clientY: r.top + r.height / 2,
      });
      element.dispatchEvent(event);
      return event.defaultPrevented;
    },
    selector,
    inSelection,
  );
}

/** The id of the field behind a visible label, in the open dialog. */
function fieldSelector(label: string): Promise<string> {
  return browser.execute((wanted: string) => {
    const dialog = document.querySelector('[role="dialog"]') ?? document;
    const labelEl = [...dialog.querySelectorAll("label")].find(
      (l) => l.textContent?.trim() === wanted && l.htmlFor,
    );
    if (!labelEl) throw new Error(`no field labeled ${wanted}`);
    return `[id="${labelEl.htmlFor}"]`;
  }, label);
}

/** The value of the field at `selector`. */
function valueOf(selector: string): Promise<string> {
  return browser.execute(
    (css: string) => (document.querySelector(css) as HTMLInputElement | HTMLTextAreaElement).value,
    selector,
  );
}

/** Dispatches a key at the focused element (or the page) and says whether the
 * page canceled it: the keys the app and the field's editing need must not
 * be. */
function keyCanceled(init: KeyboardEventInit): Promise<boolean> {
  return browser.execute((data: KeyboardEventInit) => {
    const target = document.activeElement ?? document.body;
    const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...data });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  }, init);
}

/** `expect(actual, message)` isn't available, so a failure says what it was. */
function is<T>(actual: T, expected: T, message: string) {
  if (actual !== expected) {
    throw new Error(`${message}: expected ${String(expected)}, got ${String(actual)}`);
  }
}
function greater(actual: number, floor: number, message: string) {
  if (!(actual > floor)) throw new Error(`${message}: got ${actual}`);
}

describe("008 US3 - No Browser Controls in the Main Window (was us15-browser-controls)", () => {
  before(async () => {
    await createDatabase({ folder, name: "Controls" });
    await addFirearm(firearm);
  });

  /**
   * 001 FR-021 and SC-008: WebRTC is outside the CSP, the navigation filters and
   * consent, so a compromised page must not be able to use it to send anything.
   * A STUN server, a TURN server and a peer are stood in for by loopback
   * listeners. macOS and Linux have no `RTCPeerConnection` at all; WebView2
   * can't remove it, so there nothing may arrive.
   */
  it("sends nothing over WebRTC: no STUN server, TURN server or peer", async () => {
    const arrived: string[] = [];
    const udp = dgram.createSocket("udp4");
    udp.on("message", () => arrived.push("UDP"));
    const tcp = net.createServer((socket) => {
      arrived.push("TCP");
      socket.destroy();
    });
    await new Promise<void>((resolve) => udp.bind(0, "127.0.0.1", resolve));
    await new Promise<void>((resolve) => tcp.listen(0, "127.0.0.1", resolve));
    try {
      const result = await browser.execute(
        async (udpPort: number, tcpPort: number) => {
          if (typeof RTCPeerConnection !== "function") return "absent";
          const pc = new RTCPeerConnection({
            iceServers: [
              { urls: `stun:127.0.0.1:${udpPort}` },
              {
                urls: `turn:127.0.0.1:${tcpPort}?transport=tcp`,
                username: "u",
                credential: "c",
              },
            ],
          });
          pc.createDataChannel("x");
          await pc.setLocalDescription();
          // A made-up peer, reachable over TCP and UDP.
          const sdp = [
            "v=0",
            "o=- 1 2 IN IP4 127.0.0.1",
            "s=-",
            "t=0 0",
            "a=group:BUNDLE 0",
            "m=application 9 UDP/DTLS/SCTP webrtc-datachannel",
            "c=IN IP4 0.0.0.0",
            "a=ice-ufrag:abcd",
            "a=ice-pwd:abcdefghijklmnopqrstuvwx",
            `a=fingerprint:sha-256 ${Array(32).fill("AB").join(":")}`,
            "a=setup:active",
            "a=mid:0",
            "a=sctp-port:5000",
            `a=candidate:1 1 tcp 1518280447 127.0.0.1 ${tcpPort} typ host tcptype passive`,
            `a=candidate:2 1 udp 2122260223 127.0.0.1 ${udpPort} typ host`,
            "",
          ].join("\r\n");
          await pc.setRemoteDescription({ type: "answer", sdp });
          // STUN and the connectivity checks start at once and repeat.
          await new Promise((resolve) => setTimeout(resolve, 5000));
          pc.close();
          return "ran";
        },
        udp.address().port,
        (tcp.address() as net.AddressInfo).port,
      );
      expect(result).toBe(process.platform === "win32" ? "ran" : "absent");
      expect([...new Set(arrived)]).toEqual([]);
    } finally {
      udp.close();
      tcp.close();
    }
  });

  /**
   * 001 FR-021 and SC-008: a preconnect is outside the CSP too, and needs no
   * script. WebKit acts on one unless the main window turns it off; WebView2
   * ignores it. A loopback listener stands in for the server.
   */
  it("connects nowhere for a link preconnect", async () => {
    let connections = 0;
    const tcp = net.createServer((socket) => {
      connections += 1;
      socket.destroy();
    });
    await new Promise<void>((resolve) => tcp.listen(0, "127.0.0.1", resolve));
    try {
      await browser.execute(
        (port: number) => {
          const link = document.createElement("link");
          link.id = "controls-probe-preconnect";
          link.rel = "preconnect";
          link.href = `http://127.0.0.1:${port}/`;
          document.head.append(link);
        },
        (tcp.address() as net.AddressInfo).port,
      );
      // WebKit connects as soon as the link is in the document.
      await new Promise((resolve) => setTimeout(resolve, 5000));
      expect(connections).toBe(0);
    } finally {
      await browser.execute(() => document.getElementById("controls-probe-preconnect")?.remove());
      tcp.close();
    }
  });

  // Code scanning alert webview-config/cwe-1188: wry's default download handler
  // saved whatever a page's `<a download>` named into Downloads on macOS and
  // Windows, past the navigation handler and consent. Linux's navigation handler
  // already refused the blob: URL.
  it("saves nothing a page downloads", async () => {
    const name = `hd-download-probe-${randomBytes(4).toString("hex")}.txt`;
    const downloads = [os.homedir(), process.env.HOPLODEX_E2E_HOME]
      .filter((home): home is string => Boolean(home))
      .map((home) => path.join(home, "Downloads", name));
    const page = await browser.execute(() => location.href);
    await browser.execute((fileName) => {
      const a = document.createElement("a");
      a.download = fileName;
      a.href = URL.createObjectURL(new Blob(["probe"]));
      document.body.append(a);
      a.click();
      a.remove();
    }, name);
    // A download that was let through lands within a second or two.
    await new Promise((resolve) => setTimeout(resolve, 3000));
    const saved = downloads.filter((file) => fs.existsSync(file));
    for (const file of saved) fs.rmSync(file);
    expect(saved).toEqual([]);
    expect(await browser.execute(() => location.href)).toBe(page);
  });

  it("cancels the context menu on a blank area, a row, a card, a button and an image", async () => {
    // The record page the firearm was added on: a title-block card.
    expect(await contextMenuCanceled(".hd-titleblock__cell")).toBe(true);
    await goTo("Collection");
    expect(await contextMenuCanceled("body")).toBe(true);
    expect(await contextMenuCanceled(".hd-row")).toBe(true);
    expect(await contextMenuCanceled('nav[aria-label="Sections"] button')).toBe(true);
    // An image, in whatever the page shows: the firearm's drawing, then a
    // real <img>.
    expect(await contextMenuCanceled(".hd-row__thumb")).toBe(true);
    await browser.execute(() => {
      const img = document.createElement("img");
      img.id = "controls-probe-image";
      img.alt = "";
      img.width = 40;
      img.height = 40;
      img.src = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
      document.body.append(img);
    });
    expect(await contextMenuCanceled("#controls-probe-image")).toBe(true);
    await browser.execute(() => document.getElementById("controls-probe-image")?.remove());
  });

  it("cancels it on a dialog's body, and not on a text field, a text area or a selection", async () => {
    await clickButton("Add firearm");
    await $('[role="dialog"]').waitForExist();

    expect(await contextMenuCanceled('[role="dialog"] .hd-dialog__title')).toBe(true);
    expect(await contextMenuCanceled('[role="dialog"]')).toBe(true);

    expect(await contextMenuCanceled(await fieldSelector("Make"))).toBe(false);
    expect(await contextMenuCanceled(await fieldSelector("Notes"))).toBe(false);

    // A selection in the dialog's text: a click inside it gets a menu (with
    // Copy), a click elsewhere in the dialog does not.
    await browser.execute(() => {
      const title = document.querySelector('[role="dialog"] .hd-dialog__title') as HTMLElement;
      const range = document.createRange();
      range.selectNodeContents(title);
      const selection = window.getSelection()!;
      selection.removeAllRanges();
      selection.addRange(range);
    });
    expect(await contextMenuCanceled('[role="dialog"] .hd-dialog__title', true)).toBe(false);
    await browser.execute(() => window.getSelection()?.removeAllRanges());
    expect(await contextMenuCanceled('[role="dialog"] .hd-dialog__title')).toBe(true);
  });

  it("closes a dialog with Escape", async () => {
    await pressEscape();
    await browser.waitUntil(async () => !(await $('[role="dialog"]').isExisting()), {
      timeout: 5000,
      timeoutMsg: "Escape did not close the dialog",
    });
  });

  it('focuses the search box with "/" and leaves the editing keys alone', async () => {
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
    expect(await keyCanceled({ key: "/" })).toBe(true); // the app's own handler cancels it
    const focused = await browser.execute(
      () => document.activeElement?.matches('input[type="search"]') ?? false,
    );
    expect(focused).toBe(true);

    // In a field, the keys that edit are not canceled by the controls, and
    // "/" types.
    const mod = { ctrlKey: MOD === "ctrl", metaKey: MOD === "meta" };
    for (const [key, extra] of [
      ["c", {}],
      ["x", {}],
      ["v", {}],
      ["z", {}],
      ["y", {}],
      ["z", { shiftKey: true }],
      ["a", {}],
    ] as const) {
      is(await keyCanceled({ key, ...mod, ...extra }), false, `${MOD}+${key}`);
    }
    for (const key of ["ArrowLeft", "ArrowRight", "Home", "End"]) {
      is(await keyCanceled({ key, shiftKey: true }), false, `Shift+${key}`);
    }

    // The reload and navigation keys are canceled, here too.
    for (const init of [
      { key: "F5" },
      { key: "r", ...mod },
      { key: "R", shiftKey: true, ...mod },
      { key: "F12" },
    ]) {
      is(await keyCanceled(init), true, JSON.stringify(init));
    }
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  });

  it("keeps the window and the typed input through every reload and navigation key, and works the editing keys with real input", async function () {
    skipWithoutRealInput(this);
    await openFirearm("Controlled One");
    await clickButton("Edit");
    await $('[role="dialog"]').waitForExist();
    await settle();
    const notes = await fieldSelector("Notes");
    await realClick(notes);
    for (const key of ["h", "e", "l", "l", "o"]) await realKey(key);
    expect(await valueOf(notes)).toBe("hello");

    // A marker a reload would erase, and a record of the mouse buttons the
    // page saw (they must arrive, or the check below proves nothing).
    await browser.execute(() => {
      sessionStorage.setItem("hd-controls-marker", "still here");
      const seen: Record<number, { count: number; prevented: boolean }> = {};
      (window as unknown as { __hdMouse: typeof seen }).__hdMouse = seen;
      for (const type of ["mousedown", "mouseup", "auxclick"]) {
        window.addEventListener(type, (e) => {
          const event = e as MouseEvent;
          if (event.button < 3) return;
          const entry = (seen[event.button] ??= { count: 0, prevented: true });
          entry.count += 1;
          entry.prevented &&= event.defaultPrevented;
        });
      }
    });

    const keys = [
      "F5",
      "Control_L+r",
      "Control_L+Shift_L+r",
      "Control_L+F5",
      "Shift_L+F5",
      "Alt_L+Left",
      "Alt_L+Right",
    ];
    for (const keyChord of keys) {
      await realKey(keyChord);
      await settle();
      is(
        await browser.execute(() => sessionStorage.getItem("hd-controls-marker")),
        "still here",
        `${keyChord} reloaded the window`,
      );
      is(await valueOf(notes), "hello", `${keyChord} changed the input`);
      is(await $('[role="dialog"]').isExisting(), true, `${keyChord} closed the form`);
    }

    // The mouse's back (X button 8) and forward (9).
    for (const button of [8, 9]) {
      await realMouseButton(button);
      await settle();
      is(
        await browser.execute(() => sessionStorage.getItem("hd-controls-marker")),
        "still here",
        `button ${button} navigated`,
      );
      is(await valueOf(notes), "hello", `button ${button} changed the input`);
    }
    const seen = await browser.execute(
      () =>
        (window as unknown as { __hdMouse: Record<number, { count: number; prevented: boolean }> })
          .__hdMouse,
    );
    for (const dom of [3, 4]) {
      greater(seen[dom]?.count ?? 0, 0, `the page saw no mouse button ${dom}`);
      is(seen[dom].prevented, true, `mouse button ${dom} was not canceled`);
    }

    // The editing keys, for real: select all, cut, paste, copy, undo.
    await realKey("Control_L+a");
    await realKey("Control_L+x");
    expect(await valueOf(notes)).toBe("");
    await realKey("Control_L+v");
    expect(await valueOf(notes)).toBe("hello");
    await realKey("Control_L+a");
    await realKey("Control_L+c");
    await realKey("End");
    await realKey("Control_L+v");
    expect(await valueOf(notes)).toBe("hellohello");
    // Undo: the web view on Linux (WebKitGTK under Xvfb) does not undo in any
    // text field, not even a bare textarea, so what this checks is that the
    // controls leave the key alone (the page doesn't cancel it).
    await browser.execute(() => {
      const w = window as unknown as { __hdUndoCanceled?: boolean };
      w.__hdUndoCanceled = undefined;
      window.addEventListener("keydown", (e) => {
        if (e.key.toLowerCase() === "z" && e.ctrlKey) w.__hdUndoCanceled = e.defaultPrevented;
      });
    });
    await realKey("Control_L+z");
    is(
      await browser.execute(
        () => (window as unknown as { __hdUndoCanceled?: boolean }).__hdUndoCanceled,
      ),
      false,
      "Ctrl+Z was canceled or never reached the page",
    );
  });

  it("locks with Ctrl/⌘+L from the open form", async () => {
    if (HAS_REAL_INPUT) {
      // The form from the last test is open with unsaved input.
      expect(await $('[role="dialog"]').isExisting()).toBe(true);
    } else {
      await openFirearm("Controlled One");
      await clickButton("Edit");
      await $('[role="dialog"]').waitForExist();
    }
    expect(await keyCanceled({ key: "l", ctrlKey: MOD === "ctrl", metaKey: MOD === "meta" })).toBe(
      true,
    ); // SessionProvider's own listener took it
    await waitForChooser();
    expect(await $('nav[aria-label="Sections"]').isExisting()).toBe(false);
  });
});

/** The layout viewport's width at 100% in the current window. */
async function widthAt100(): Promise<number> {
  await zoomTo(100);
  return browser.execute(() => document.documentElement.clientWidth);
}

describe("033 US1 - Make Everything in the App Larger", () => {
  let base: number;
  before(async () => {
    // The last 008 test locked the database: the chooser is up.
    await waitForChooser();
    base = await widthAt100();
  });
  after(() => zoomTo(100));

  // 033 US1-1 to US1-4, FR-001, FR-002.
  it("steps up to 200% and stops, down to 100% and stops, and returns to 100% on 0", async () => {
    const ratio = await browser.execute(() => window.devicePixelRatio);
    const presses: ["=" | "+" | "-" | "0", number][] = [
      ["=", 110],
      ["+", 125],
      ["=", 150],
      ["=", 175],
      ["=", 200],
      ["=", 200],
    ];
    for (const [key, percent] of presses) {
      is(await pressZoomKey(key), true, `${MOD}+${key} canceled`);
      await waitForZoom(base, percent);
    }
    // The whole page is drawn larger, and the PDF surface's placement follows
    // the ratio (#381).
    expect(await browser.execute(() => window.devicePixelRatio)).toBeCloseTo(2 * ratio, 1);
    for (const percent of [175, 150, 125, 110, 100, 100]) {
      await pressZoomKey("-");
      await waitForZoom(base, percent);
    }
    for (const percent of [110, 125, 150]) {
      await pressZoomKey("=");
      await waitForZoom(base, percent);
    }
    await pressZoomKey("0");
    await waitForZoom(base, 100);
  });

  // 033 US1-6: in a dialog's text field the key zooms and types nothing.
  it("zooms from a text field in a dialog without typing into it", async () => {
    await clickButton("Create a new database…");
    await $('[role="dialog"]').waitForExist();
    const field = '[role="dialog"] input';
    const value = () =>
      browser.execute((css: string) => document.querySelector<HTMLInputElement>(css)!.value, field);
    await browser.execute(
      (css: string) => document.querySelector<HTMLInputElement>(css)!.focus(),
      field,
    );
    const typed = await value();
    is(await pressZoomKey("+"), true, "the key in the field was canceled");
    await waitForZoom(base, 110);
    expect(await value()).toBe(typed);
    await pressZoomKey("0");
    await waitForZoom(base, 100);
    await pressEscape();
  });

  // 033 FR-011: a pinch is kept only where the return to 100% undoes it: on
  // every OS but a Linux whose WebKitGTK is older than 2.54. Windows resets it
  // through an experimental DevTools protocol method (033 research.md §8), so
  // this is the check that fails if a WebView2 runtime stops taking it.
  it("returns a trackpad pinch to 1× with the return to 100%, or ignores it where it can't", async function () {
    const kept = keepsPinch();
    if (kept === null) this.skip();
    const magnified = async () => {
      await browser.waitUntil(async () => (await pinchScale()) > 1.5, {
        timeout: 5000,
        timeoutMsg: "the pinch never magnified the page",
      });
    };
    await pinch(2);
    if (!kept) {
      await browser.pause(1000);
      expect(await pinchScale()).toBe(1);
      return;
    }
    await magnified();
    // At 100% already, 0 still returns the pinch to 1×.
    await pressZoomKey("0");
    await browser.waitUntil(async () => (await pinchScale()) === 1, {
      timeout: 5000,
      timeoutMsg: "0 at 100% left the pinch",
    });
    // A zoom step leaves the pinch alone; 0 undoes both.
    await pinch(2);
    await magnified();
    await pressZoomKey("=");
    await waitForZoom(base, 110);
    expect(await pinchScale()).toBeGreaterThan(1.5);
    await pressZoomKey("0");
    await waitForZoom(base, 100);
    await browser.waitUntil(async () => (await pinchScale()) === 1, {
      timeout: 5000,
      timeoutMsg: "0 left the pinch",
    });
  });

  it("zooms with the real keys", async function () {
    skipWithoutRealInput(this);
    await realKey("Control_L+equal");
    await waitForZoom(base, 110);
    await realKey("Control_L+Shift_L+equal");
    await waitForZoom(base, 125);
    await realKey("Control_L+minus");
    await waitForZoom(base, 110);
    await realKey("Control_L+0");
    await waitForZoom(base, 100);
  });

  // 033 FR-012: Ctrl + the mouse wheel steps the zoom as the keys do, through
  // the same steps and range, and the return to 100% returns it like any other.
  it("zooms with the real mouse wheel while Ctrl is held, and not without it", async function () {
    skipWithoutRealInput(this);
    await realKey("Control_L+0");
    await waitForZoom(base, 100);
    await realWheel("down", "Control_L");
    await browser.pause(300);
    await waitForZoom(base, 100); // not below 100%
    await realWheel("up", "Control_L");
    await waitForZoom(base, 110);
    await realWheel("up", "Control_L");
    await waitForZoom(base, 125);
    await realWheel("down", "Control_L");
    await waitForZoom(base, 110);
    await realWheel("up"); // a wheel with no key held is the page's
    await browser.pause(300);
    await waitForZoom(base, 110);
    // A pinch and the wheel don't fight: each does its own, and 0 undoes both.
    if (keepsPinch()) {
      await pinch(2);
      await browser.waitUntil(async () => (await pinchScale()) > 1.5, { timeout: 5000 });
      await realWheel("up", "Control_L");
      await waitForZoom(base, 125);
      expect(await pinchScale()).toBeGreaterThan(1.5);
    }
    await realKey("Control_L+0");
    await waitForZoom(base, 100);
    expect(await pinchScale()).toBe(1);
    for (let i = 0; i < 7; i++) await realWheel("up", "Control_L");
    await waitForZoom(base, 200); // not above 200%
    await zoomTo(100);
  });
});

describe("033 US2 - The App Remembers the Zoom on This Computer", () => {
  // 033 US2-1, FR-006: the zoom is in effect from the first screen.
  it("starts at the zoom it was left at", async function () {
    this.timeout(120000);
    const base = await widthAt100();
    for (let i = 0; i < 3; i++) await pressZoomKey("=");
    await waitForZoom(base, 150);
    await relaunchApp();
    await waitForChooser();
    expect(await pageZoom(base)).toBe(150);
    await zoomTo(100);
    expect(await pageZoom(base)).toBe(100);
  });
});

describe("033 US3 - The Layout Holds at Every Zoom", () => {
  /** Each screen's overflow, by screen; empty when every screen holds. */
  const found: Record<string, string[]> = {};
  async function check(screen: string) {
    await settle();
    await shot(`033-${screen.replaceAll(" ", "-")}`);
    const overflow = [...(await sidewaysOverflow()), ...(await brokenWords())];
    if (overflow.length > 0) found[screen] = overflow;
  }

  before(async () => {
    await waitForChooser();
    await resizeWindow(800, 600);
    await zoomTo(200);
  });
  after(async () => {
    await zoomTo(100);
    await resizeWindow(1200, 800);
  });

  // 033 US3-1, FR-008, SC-002: 400 CSS px wide, nothing scrolls sideways or
  // is cut off at the right edge.
  it("scrolls no screen sideways at 200% in the smallest window", async function () {
    this.timeout(180000);
    expect(await browser.execute(() => document.documentElement.clientWidth)).toBeLessThanOrEqual(
      400,
    );
    await check("chooser");
    await clickButton("Create a new database…");
    await $('[role="dialog"]').waitForExist();
    await check("create database");
    await pressEscape();

    // A database of its own: the 008 tests leave pending changes in theirs.
    await createDatabase({ folder, name: "Zoomed" });
    await check("collection empty");
    await addFirearm(firearm);
    // Adding it opens its record.
    await check("record");
    // Scrolled, so the pinned strip shows.
    await browser.execute(() => window.scrollTo(0, document.documentElement.scrollHeight));
    await $(".hd-runhead").waitForExist();
    await check("record scrolled");
    await browser.execute(() => window.scrollTo(0, 0));
    await clickButton("Edit");
    await $('[role="dialog"]').waitForExist();
    await check("edit firearm");
    await pressEscape();
    await goTo("Collection");
    await check("collection");
    await browser.execute(() => document.querySelector(".hd-table")?.scrollIntoView());
    await check("collection table");
    await browser.execute(() => window.scrollTo(0, 0));
    await choose("Tiles");
    await check("collection tiles");
    await choose("List");
    await clickButton("Add firearm");
    await $('[role="dialog"]').waitForExist();
    await check("add firearm");
    await pressEscape();
    await goTo("Accessories");
    await check("accessories");
    await goTo("Locations");
    await addLocation("Cabin locked cabinet", "The road is closed in winter.");
    await $('[role="dialog"]').waitForExist({ reverse: true });
    await check("storage locations");
    await goTo("Insurance");
    await check("insurance");
    await chooseMenuItem("button.hd-db-menu", "Database settings…");
    await $('[role="dialog"]').waitForExist();
    await check("database settings");
    await pressEscape();
    await chooseMenuItem("button.hd-db-menu", "About HoploDex");
    await $('[role="dialog"] .hd-about__list').waitForExist({ timeout: 10000 });
    await check("about");
    await pressEscape();
    await goTo("Collection");
    await clickButton("Slideshow");
    await check("slideshow");
    await pressEscape();

    expect(found).toEqual({});
  });

  // 033 US3-1, FR-008 (#468): the tabs' own row stays within the bar.
  it("keeps the top bar's tabs and buttons inside the bar", async () => {
    await goTo("Collection");
    const outside = await browser.execute(() => {
      const bar = document.querySelector(".hd-topbar")!.getBoundingClientRect();
      return [...document.querySelectorAll(".hd-topbar button, .hd-topbar .hd-segmented")]
        .filter((el) => {
          const box = el.getBoundingClientRect();
          return (
            box.top < bar.top ||
            box.bottom > bar.bottom ||
            box.left < bar.left ||
            box.right > bar.right
          );
        })
        .map((el) => el.textContent || el.getAttribute("aria-label"));
    });
    expect(outside).toEqual([]);
  });

  // 033 US3-2, FR-009: the cap is still 100rem of the zoomed page.
  it("keeps the page's width cap at 100rem", async () => {
    const cap = await browser.execute(
      () => getComputedStyle(document.querySelector(".hd-main")!).maxWidth,
    );
    expect(cap).toBe("1600px");
  });
});
