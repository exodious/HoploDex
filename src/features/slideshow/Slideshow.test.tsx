import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { act, fireEvent, screen, within } from "@testing-library/react";
import type { AccessorySummary } from "../accessories/types";
import type { FirearmSummary } from "../browse/types";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { loadAppearance, saveAppearance } from "../app/appearance";
import { CommandFailure } from "../../services/tauriClient";
import { render } from "../../test/sessionScope";
import type { PhotoRef } from "./order";
import { newSlideshow } from "./session";
import type { SlideshowSession } from "./session";
import { CROSSFADE_MS, Slideshow } from "./Slideshow";

const backend = vi.hoisted(() => ({
  listPhotoRefs: vi.fn(),
  getPhotoOriginal: vi.fn(),
  getPhotoThumbnail: vi.fn(),
  getFirearm: vi.fn(),
  fullScreen: false,
  setWindowFullscreen: vi.fn(),
}));

vi.mock("../media/mediaService", () => ({
  listPhotoRefs: () => backend.listPhotoRefs(),
  getPhotoOriginal: (_scope: unknown, id: number) => backend.getPhotoOriginal(id),
  getPhotoThumbnail: (_scope: unknown, id: number) => backend.getPhotoThumbnail(id),
}));
vi.mock("../firearms/firearmsService", () => ({
  getFirearm: (_scope: unknown, id: number) => backend.getFirearm(id),
}));
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: async () => undefined,
  isWindowFullscreen: async () => backend.fullScreen,
  setWindowFullscreen: async (on: boolean) => {
    backend.setWindowFullscreen(on);
    backend.fullScreen = on;
  },
}));

function firearm(id: number, over: Partial<FirearmSummary> = {}): FirearmSummary {
  return {
    id,
    storageLocationId: null,
    make: "Make",
    model: `Firearm ${id}`,
    nickname: null,
    serialNumber: `SERIAL-${id}`,
    caliber: "CALIBER-X",
    cartridge: "9x19mm Parabellum",
    firearmTypeName: "Handgun",
    actionTypeName: "Semi-automatic",
    registeredAs: null,
    status: "active",
    thumbnailPhotoId: null,
    genericThumbnailKey: "handgun",
    estimatedValue: 98765,
    valueUpdatedOn: null,
    verifiedOn: null,
    valueOverdue: false,
    verificationDue: false,
    insuranceWarning: "uninsured",
    insurancePolicyId: null,
    scheduledCoverageAmount: null,
    mountedOn: null,
    mountedCounts: { firearms: 0, accessories: 0 },
    ...over,
  };
}

const optic: AccessorySummary = {
  id: 1,
  storageLocationId: null,
  accessoryKindId: 1,
  kindName: "Optic",
  genericThumbnailKey: "optic",
  make: "Trijicon",
  model: "ACOG",
  serialNumber: "SERIAL-A",
  caliber: "CALIBER-Y",
  cartridge: "5.56x45mm NATO",
  status: "active",
  thumbnailPhotoId: null,
  estimatedValue: 54321,
  valueUpdatedOn: null,
  verifiedOn: null,
  valueOverdue: false,
  verificationDue: false,
  insuranceWarning: "none",
  insurancePolicyId: null,
  scheduledCoverageAmount: null,
  mountedOn: {
    record: { kind: "firearm", id: 1 },
    make: "Make",
    model: "Firearm 1",
    nickname: "Host",
    typeName: "Handgun",
  } as AccessorySummary["mountedOn"],
  mountedCounts: { firearms: 0, accessories: 0 },
};

const photoOf = (id: number, kind: "firearm" | "accessory", owner: number): PhotoRef => ({
  id,
  owner: { kind, id: owner },
});

/** Three firearms with a photo each: ids 11, 12 and 13. */
const THREE = [photoOf(11, "firearm", 1), photoOf(12, "firearm", 2), photoOf(13, "firearm", 3)];

interface Setup {
  firearms?: FirearmSummary[];
  accessories?: AccessorySummary[];
  session?: SlideshowSession;
}

const onClose = vi.fn();
const onOpenRecord = vi.fn();

async function start({ firearms, accessories = [optic], session }: Setup = {}) {
  const list = firearms ?? [firearm(1), firearm(2), firearm(3)];
  const shown = session ?? newSlideshow(() => 0);
  const state = {
    loaded: true,
    firearmsById: new Map(list.map((f) => [f.id, f])),
    accessoriesById: new Map(accessories.map((a) => [a.id, a])),
  } as unknown as CollectionState;
  function Harness() {
    const [disposed, setDisposed] = useState(false);
    return (
      <CollectionContext.Provider value={state}>
        <Slideshow
          session={shown}
          showDisposed={disposed}
          onShowDisposedChange={setDisposed}
          onClose={onClose}
          onOpenRecord={onOpenRecord}
        />
      </CollectionContext.Provider>
    );
  }
  const view = render(<Harness />);
  await settle();
  return { ...view, session: shown };
}

const settle = () => act(() => vi.advanceTimersByTimeAsync(0));
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

async function press(key: string, target: Element | Window = window) {
  fireEvent.keyDown(target, { key });
  await settle();
}

/** The id of the photo on screen. */
function onScreen(): number | null {
  const found = document.querySelectorAll("[data-photo]");
  expect(found.length).toBeLessThan(2);
  return found.length ? Number(found[0].getAttribute("data-photo")) : null;
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const controls = () => document.querySelector(".hd-show")!.getAttribute("data-controls");
const caption = () => screen.queryByRole("group", { name: "Details" });

async function choose(group: string, item: string) {
  // The menu is Radix's: the keyboard opens it and picks from it, with no
  // waiting, which fake timers would stall.
  fireEvent.keyDown(button("Options"), { key: "Enter" });
  await wait(50);
  const menu = screen.getByRole("group", { name: group });
  fireEvent.click(within(menu).getByRole("menuitemradio", { name: item }));
  await wait(50);
}

let reduce = false;

beforeEach(() => {
  vi.useFakeTimers();
  saveAppearance({ slideshowSeconds: 8, slideshowAccessories: false });
  backend.listPhotoRefs.mockReset().mockResolvedValue(THREE);
  backend.getPhotoOriginal.mockReset().mockImplementation(async () => new ArrayBuffer(4));
  backend.getPhotoThumbnail.mockReset().mockImplementation(async () => new ArrayBuffer(3));
  backend.getFirearm
    .mockReset()
    .mockResolvedValue({ yearOfManufacture: 1944, countryOfManufacture: "Italy" });
  backend.fullScreen = false;
  backend.setWindowFullscreen.mockReset();
  onClose.mockReset();
  onOpenRecord.mockReset();
  reduce = false;
  window.matchMedia = ((query: string) => ({
    matches: reduce && query.includes("prefers-reduced-motion"),
    addEventListener() {},
    removeEventListener() {},
  })) as unknown as typeof window.matchMedia;
  let made = 0;
  URL.createObjectURL = vi.fn(() => `blob:photo-${++made}`);
  URL.revokeObjectURL = vi.fn();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("030 US1 - Watch the Collection as a Slideshow", () => {
  // 030 US1-1, US1-2, FR-009.
  it("starts playing at once and moves on when the photo's time is up", async () => {
    await start();
    const first = onScreen();
    expect(first).not.toBeNull();
    expect(button("Pause")).toBeInTheDocument();
    await wait(7900);
    expect(onScreen()).toBe(first);
    await wait(200);
    expect(onScreen()).not.toBe(first);
    expect(screen.getByRole("img").getAttribute("alt")).toMatch(/^Make Firearm \d$/);
  });

  // 030 FR-009, FR-021: only a move or a new photo starts the time over.
  it("counts the photo's time from when it came up, whatever the caption does", async () => {
    await start();
    const first = onScreen();
    await wait(6000);
    await press("i");
    await press("i");
    await wait(2100);
    expect(onScreen()).not.toBe(first);
  });

  // 030 FR-014: with nothing to caption, Esc has only the slideshow to close.
  it("closes on the first Esc when the caption has nothing to show", async () => {
    saveAppearance({ slideshowAccessories: true });
    backend.listPhotoRefs.mockResolvedValue([photoOf(21, "accessory", 1)]);
    await start();
    await press("i");
    await choose("Accessory photos", "Hide");
    await press("Escape");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  // 030 SC-002.
  it("reads the next photo while the current one is up, and lets go of old ones", async () => {
    await start();
    expect(backend.getPhotoOriginal).toHaveBeenCalledTimes(2);
    for (let i = 0; i < 6; i++) await press("ArrowRight");
    const made = vi.mocked(URL.createObjectURL).mock.calls.length;
    const freed = vi.mocked(URL.revokeObjectURL).mock.calls.length;
    expect(made - freed).toBeLessThanOrEqual(3);
  });

  it("frees every photo it read when it goes", async () => {
    const { unmount } = await start();
    unmount();
    await settle();
    expect(vi.mocked(URL.revokeObjectURL).mock.calls.length).toBe(
      vi.mocked(URL.createObjectURL).mock.calls.length,
    );
  });

  // 030 US1-2, FR-010.
  it("crossfades from one photo to the next", async () => {
    await start();
    await press("ArrowRight");
    expect(document.querySelector(".hd-show__photo--leaving")).not.toBeNull();
    expect(document.querySelector(".hd-show__photo--entering")).not.toBeNull();
    await wait(CROSSFADE_MS);
    expect(document.querySelector(".hd-show__photo--leaving")).toBeNull();
  });

  // 030 US1-3.
  it("changes photos with no animation under reduced motion", async () => {
    reduce = true;
    await start();
    await press("ArrowRight");
    expect(document.querySelector(".hd-show__photo--leaving")).toBeNull();
    expect(document.querySelector(".hd-show__photo--entering")).toBeNull();
  });

  // 030 US1-5, US1-6: three records, so two others come between one's photos.
  it("never repeats a record until the others have had their turn", async () => {
    await start();
    const seen = [onScreen()];
    for (let i = 0; i < 12; i++) {
      await wait(8000);
      seen.push(onScreen());
    }
    seen.forEach((id, i) => expect(seen.slice(Math.max(0, i - 2), i)).not.toContain(id));
  });

  // 030 US1-9, FR-005.
  it("leaves disposed records out until Options shows them", async () => {
    await start({ firearms: [firearm(1), firearm(2, { status: "disposed" }), firearm(3)] });
    const seen = new Set([onScreen()]);
    for (let i = 0; i < 6; i++) {
      await press("ArrowRight");
      seen.add(onScreen());
    }
    expect([...seen].sort()).toEqual([11, 13]);
    await choose("Disposed", "Show");
    for (let i = 0; i < 6; i++) {
      await press("ArrowRight");
      seen.add(onScreen());
    }
    expect([...seen].sort()).toEqual([11, 12, 13]);
  });

  // 030 US1-10, FR-004.
  it("says when there are no photos, with Options and Close at hand", async () => {
    backend.listPhotoRefs.mockResolvedValue([]);
    await start();
    expect(screen.getByRole("status")).toHaveTextContent("There are no photos to show.");
    expect(controls()).toBe("shown");
    expect(button("Options")).toBeInTheDocument();
    fireEvent.click(button("Close"));
    expect(onClose).toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Forward" })).toBeNull();
  });

  // 030 US1-11, FR-009.
  it("keeps the time per photo chosen in Options on this computer", async () => {
    await start();
    await choose("Time per photo", "15 seconds");
    expect(loadAppearance().slideshowSeconds).toBe(15);
    const first = onScreen();
    await wait(14_000);
    expect(onScreen()).toBe(first);
    await wait(1100);
    expect(onScreen()).not.toBe(first);
  });

  it("keeps one photo alone on screen, with nowhere to go", async () => {
    backend.listPhotoRefs.mockResolvedValue([THREE[0]]);
    await start();
    expect(button("Forward")).toBeDisabled();
    await press("ArrowRight");
    await wait(20_000);
    expect(onScreen()).toBe(11);
    expect(backend.getPhotoOriginal).toHaveBeenCalledTimes(1);
  });

  it("says when a photo can't be shown, and goes on", async () => {
    backend.getPhotoOriginal.mockImplementation(async (id: number) => {
      if (id === 11) throw new Error("too large");
      return new ArrayBuffer(4);
    });
    await start();
    for (let i = 0; i < 3 && onScreen() !== 11; i++) await press("ArrowRight");
    expect(screen.getByText("This photo can’t be shown.")).toBeInTheDocument();
    await wait(8000);
    expect(onScreen()).not.toBe(11);
  });

  it("says a photo has too many pixels when the backend refuses it for that, and goes on", async () => {
    backend.getPhotoOriginal.mockImplementation(async (id: number) => {
      if (id === 11) {
        throw new CommandFailure({
          code: "ATTACHMENT_TOO_LARGE",
          message: "This photo has too many pixels to show.",
        });
      }
      return new ArrayBuffer(4);
    });
    await start();
    for (let i = 0; i < 3 && onScreen() !== 11; i++) await press("ArrowRight");
    expect(screen.getByText("This photo has too many pixels to show.")).toBeInTheDocument();
    expect(screen.queryByText("This photo can’t be shown.")).not.toBeInTheDocument();
    await wait(8000);
    expect(onScreen()).not.toBe(11);
  });

  it("goes to the last photo asked for when keys outrun the photos", async () => {
    const waiting: (() => void)[] = [];
    backend.getPhotoOriginal.mockImplementation(
      () => new Promise((done) => waiting.push(() => done(new ArrayBuffer(4)))),
    );
    const { session } = await start();
    fireEvent.keyDown(window, { key: "ArrowRight" });
    fireEvent.keyDown(window, { key: "ArrowRight" });
    while (waiting.length) {
      waiting.pop()!();
      await settle();
    }
    expect(onScreen()).toBe(session.history[2].id);
  });
});

describe("030 US2 - Move Through It by Hand", () => {
  // 030 US2-1, FR-012.
  it("moves on at once, and starts the photo's time over", async () => {
    await start();
    await wait(6000);
    await press("ArrowRight");
    const second = onScreen();
    await wait(7000);
    expect(onScreen()).toBe(second);
    fireEvent.click(button("Forward"));
    await settle();
    expect(onScreen()).not.toBe(second);
  });

  // 030 US2-2, US2-3.
  it("goes back through what was shown and forward again, then on", async () => {
    const { session } = await start();
    expect(button("Back")).toBeDisabled();
    await press("ArrowLeft");
    const a = onScreen();
    const seen: (number | null)[] = [];
    await press("ArrowRight");
    const b = onScreen();
    await press("ArrowRight");
    const c = onScreen();
    for (const key of ["ArrowLeft", "ArrowLeft", "ArrowRight", "ArrowRight", "ArrowRight"]) {
      await press(key);
      seen.push(onScreen());
    }
    expect(seen.slice(0, 4)).toEqual([b, a, b, c]);
    expect(session.at).toBe(3);
    fireEvent.click(button("Back"));
    await settle();
    expect(onScreen()).toBe(c);
  });

  // 030 US2-4.
  it("pauses and plays with Space, and stays paused while moved by hand", async () => {
    await start();
    await press(" ");
    const first = onScreen();
    await wait(30_000);
    expect(onScreen()).toBe(first);
    await press("ArrowRight");
    const second = onScreen();
    await wait(30_000);
    expect(onScreen()).toBe(second);
    fireEvent.click(button("Play"));
    await wait(8100);
    expect(onScreen()).not.toBe(second);
  });

  // 030 FR-014: the Options menu gives focus back to its button. After a mouse
  // choice that would make Space open the menu again instead of pausing.
  it.each([
    ["the mouse", "pointer"],
    ["the keyboard", "keyboard"],
  ])("leaves focus right after an option is chosen with %s", async (_name, by) => {
    await start();
    fireEvent.keyDown(button("Options"), { key: "Enter" });
    await wait(50);
    const item = within(screen.getByRole("group", { name: "Time per photo" })).getByRole(
      "menuitemradio",
      { name: "30 seconds" },
    );
    if (by === "pointer") fireEvent.pointerDown(item);
    else fireEvent.keyDown(item, { key: "Enter" });
    fireEvent.click(item);
    await wait(50);
    expect(screen.queryByRole("menu")).toBeNull();
    if (by === "pointer") {
      expect(document.activeElement).toBe(document.querySelector(".hd-show"));
      await press(" ", document.activeElement!);
      expect(button("Play")).toBeInTheDocument();
    } else {
      expect(document.activeElement).toBe(button("Options"));
    }
  });

  // 030 US2-5, FR-011.
  it("shows the controls on input and lets them fade", async () => {
    await start();
    expect(controls()).toBe("hidden");
    fireEvent.pointerMove(window);
    await settle();
    expect(controls()).toBe("shown");
    await wait(3100);
    expect(controls()).toBe("hidden");
    await press("Shift");
    expect(controls()).toBe("shown");
  });

  // 030 US2-5.
  it("keeps the controls while one has keyboard focus or the pointer is on one", async () => {
    await start();
    button("Close").focus();
    await press("Tab", button("Close"));
    await wait(10_000);
    expect(controls()).toBe("shown");
    (document.activeElement as HTMLElement).blur();
    await wait(3100);
    expect(controls()).toBe("hidden");
    fireEvent.pointerMove(button("Close"));
    await wait(10_000);
    expect(controls()).toBe("shown");
    fireEvent.pointerMove(window);
    await wait(3100);
    expect(controls()).toBe("hidden");
  });

  // 030 US2-6, FR-014.
  it("leaves Space and Enter on a button to the button, and modified keys alone", async () => {
    const { session } = await start();
    await press(" ", button("Close"));
    await press("Enter", button("Close"));
    expect(session.playing).toBe(true);
    expect(caption()).toBeNull();
    fireEvent.keyDown(window, { key: "f", ctrlKey: true });
    fireEvent.keyDown(window, { key: "i", metaKey: true });
    await settle();
    expect(caption()).toBeNull();
    expect(backend.setWindowFullscreen).not.toHaveBeenCalled();
  });

  // 030 US2-7, FR-013.
  it("goes to full screen and back with F and the button", async () => {
    await start();
    await press("f");
    expect(backend.fullScreen).toBe(true);
    fireEvent.click(button("Exit full screen"));
    await settle();
    expect(backend.fullScreen).toBe(false);
    expect(button("Full screen")).toBeInTheDocument();
  });

  // 030 US2-7, FR-013: also what a lock does, which takes the slideshow away.
  it("ends the full screen it started when it goes", async () => {
    const { unmount } = await start();
    await press("f");
    unmount();
    await settle();
    expect(backend.fullScreen).toBe(false);
  });

  it("leaves a full screen the window already had", async () => {
    backend.fullScreen = true;
    const { unmount } = await start();
    unmount();
    await settle();
    expect(backend.fullScreen).toBe(true);
    expect(backend.setWindowFullscreen).not.toHaveBeenCalled();
  });

  // 030 US2-8, US3-3.
  it("takes the caption down on Esc, and closes on the next", async () => {
    await start();
    await press("i");
    await press("Escape");
    expect(caption()).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
    await press("Escape");
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("030 US3 - See What a Photo Is, and Open Its Record", () => {
  // 030 US3-1, US3-3, FR-018.
  it.each([
    ["I", () => press("i")],
    ["Enter", () => press("Enter")],
    ["a click on the photo", async () => void fireEvent.click(screen.getByRole("img"))],
    ["Details", async () => void fireEvent.click(button("Details"))],
  ])("shows and hides the caption with %s, and plays on", async (_name, toggle) => {
    const { session } = await start();
    expect(caption()).toBeNull();
    await toggle();
    await settle();
    expect(caption()).toBeInTheDocument();
    expect(session.playing).toBe(true);
    const first = onScreen();
    await wait(8100);
    expect(onScreen()).not.toBe(first);
    await toggle();
    await settle();
    expect(caption()).toBeNull();
  });

  // 030 US3-2.
  it("follows each photo with that photo's record", async () => {
    await start();
    await press("i");
    for (let i = 0; i < 4; i++) {
      expect(caption()).toHaveTextContent(`Make Firearm ${onScreen()! - 10}`);
      await press("ArrowRight");
    }
  });

  // 030 US3-4, FR-020.
  it("shows a firearm's few details and nothing private", async () => {
    backend.listPhotoRefs.mockResolvedValue([THREE[0]]);
    await start({ firearms: [firearm(1, { nickname: "Range bag" })] });
    await press("i");
    expect([...caption()!.children].map((c) => c.textContent)).toEqual([
      "Make Firearm 1 “Range bag”",
      "Handgun · 9x19mm Parabellum · Semi-automatic",
      "1944 · Made in Italy",
      "Open record",
    ]);
    const whole = document.body.innerHTML;
    for (const never of ["CALIBER-X", "SERIAL-1", "98765", "98,765", "ninsured"]) {
      expect(whole).not.toContain(never);
    }
  });

  // 030 US3-6, US3-7.
  it("leaves blank values out and tags a disposed record", async () => {
    backend.listPhotoRefs.mockResolvedValue([THREE[0]]);
    backend.getFirearm.mockResolvedValue({ yearOfManufacture: null, countryOfManufacture: null });
    await start({
      firearms: [firearm(1, { status: "disposed", cartridge: null, actionTypeName: null })],
    });
    await choose("Disposed", "Show");
    await press("i");
    expect([...caption()!.children].map((c) => c.textContent)).toEqual([
      "Make Firearm 1",
      "Disposed",
      "Handgun",
      "Open record",
    ]);
  });

  // 030 US3-9, FR-021.
  it("pauses for the record, and comes back to the same photo with the caption", async () => {
    const first = await start();
    await press("ArrowRight");
    await press("i");
    const left = onScreen();
    fireEvent.click(button("Open record"));
    expect(onOpenRecord).toHaveBeenCalledWith({ kind: "firearm", id: left! - 10 });
    first.unmount();
    await start({ session: first.session });
    expect(onScreen()).toBe(left);
    expect(button("Play")).toBeInTheDocument();
    expect(caption()).toBeInTheDocument();
    await wait(20_000);
    expect(onScreen()).toBe(left);
    await press("ArrowLeft");
    expect(onScreen()).not.toBe(left);
  });

  // 030 US3-10.
  it("shows another photo, paused, when the one left behind is gone", async () => {
    const first = await start();
    const left = onScreen()!;
    first.session.playing = false;
    first.unmount();
    backend.listPhotoRefs.mockResolvedValue(THREE.filter((p) => p.id !== left));
    await start({ session: first.session });
    expect(onScreen()).not.toBeNull();
    expect(onScreen()).not.toBe(left);
    expect(button("Play")).toBeInTheDocument();
  });
});

describe("030 US4 - Include Accessory Photos", () => {
  const WITH_ACCESSORY = [...THREE, photoOf(21, "accessory", 1)];

  async function allSeen() {
    const seen = new Set([onScreen()]);
    for (let i = 0; i < 8; i++) {
      await press("ArrowRight");
      seen.add(onScreen());
    }
    return [...seen].sort();
  }

  // 030 US4-1, US4-2, US4-3, FR-006.
  it("leaves accessory photos out until Options shows them, and remembers that", async () => {
    backend.listPhotoRefs.mockResolvedValue(WITH_ACCESSORY);
    await start();
    expect(await allSeen()).toEqual([11, 12, 13]);
    await choose("Accessory photos", "Show");
    expect(await allSeen()).toEqual([11, 12, 13, 21]);
    expect(loadAppearance().slideshowAccessories).toBe(true);
  });

  // 030 US3-5, US4-4, US4-5.
  it("captions an accessory, opens its record, and replaces it when turned off", async () => {
    saveAppearance({ slideshowAccessories: true });
    backend.listPhotoRefs.mockResolvedValue([photoOf(21, "accessory", 1), THREE[0]]);
    await start({ firearms: [firearm(1)] });
    if (onScreen() !== 21) await press("ArrowRight");
    await press("i");
    expect([...caption()!.children].map((c) => c.textContent)).toEqual([
      "Trijicon ACOG",
      "Optic · 5.56x45mm NATO",
      "Mounted on Make Firearm 1 “Host”",
      "Open record",
    ]);
    expect(document.body.innerHTML).not.toMatch(/CALIBER-Y|SERIAL-A|54321|54,321/);
    fireEvent.click(button("Open record"));
    expect(onOpenRecord).toHaveBeenCalledWith({ kind: "accessory", id: 1 });
    await choose("Accessory photos", "Hide");
    expect(onScreen()).toBe(11);
  });

  // 030 US4-4, FR-004.
  it("says there is nothing to show when only accessories had photos", async () => {
    saveAppearance({ slideshowAccessories: true });
    backend.listPhotoRefs.mockResolvedValue([photoOf(21, "accessory", 1)]);
    await start();
    expect(onScreen()).toBe(21);
    await choose("Accessory photos", "Hide");
    expect(onScreen()).toBeNull();
    expect(screen.getByRole("status")).toHaveTextContent("There are no photos to show.");
  });
});

/** Answers each request for an original (4 bytes; a thumbnail is 3) only when
 * the test says so. */
function holdOriginals() {
  const held: { id: number; answer: () => Promise<void> }[] = [];
  backend.getPhotoOriginal.mockImplementation(
    (id: number) =>
      new Promise((resolve) =>
        held.push({
          id,
          answer: async () => {
            resolve(new ArrayBuffer(4));
            await settle();
          },
        }),
      ),
  );
  const sizes = new Map<string, number>();
  let made = 0;
  URL.createObjectURL = vi.fn((blob: Blob) => {
    const url = `blob:sized-${++made}`;
    sizes.set(url, blob.size);
    return url;
  });
  /** The byte length of each picture on screen. */
  const pictures = () =>
    [...document.querySelectorAll(".hd-show img")].map((img) => {
      const src = img.getAttribute("src")!;
      return src.startsWith("data:") ? atob(src.split(",")[1]).length : sizes.get(src);
    });
  return { held, pictures };
}

describe("030 US1 - a photo that takes a while (001 FR-007)", () => {
  it("asks for the current photo before the next", async () => {
    const { held } = holdOriginals();
    await start();
    expect(held).toHaveLength(1);
    await held[0].answer();
    expect(held).toHaveLength(2);
    expect(onScreen()).toBe(held[0].id);
    await held[1].answer();
  });

  it("shows the thumbnail after 0.1 s and counts the time from the full photo (030 FR-009)", async () => {
    const { held, pictures } = holdOriginals();
    await start();
    await wait(90);
    expect(pictures()).toEqual([]);
    await wait(20);
    expect(pictures()).toEqual([3]);
    expect(backend.getPhotoThumbnail).toHaveBeenCalledWith(held[0].id);

    await wait(20_000);
    expect(held).toHaveLength(1);
    await held[0].answer();
    expect(pictures()).toEqual([4]);
    await held[1].answer();

    await wait(7_900);
    expect(onScreen()).toBe(held[0].id);
    await wait(200);
    expect(onScreen()).toBe(held[1].id);
    // Nothing is left unanswered for the next test.
    for (const request of held.slice(2)) await request.answer();
  });
});
