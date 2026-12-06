import { useState } from "react";
import { act, screen, waitFor, within } from "@testing-library/react";
import { render } from "../../test/sessionScope";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Button, ConfirmDialog, Menu, MenuItem, ToastProvider, useToast } from "../../components";
import { PreviewSurface } from "./PreviewSurface";

// 007 contracts/ui-document-preview.md §2 ("Page area"), 007 T039. The component is
// `<PreviewSurface previewId name />`:
// the placeholder the PDF surface is placed over. It talks to the backend
// through `set_preview_bounds` ({ previewId, bounds, devicePixelRatio, visible })
// and listens for
// `preview:pdf-ready` ({ previewId }); both are pinned here at the IPC
// boundary (`invoke` and `listen` of tauriClient), so the service's own names
// are free. It finds out that something is drawn over it (a ConfirmDialog, a
// Menu, a toast) from the page itself, so a screen has nothing to pass it.

const backend = vi.hoisted(() => {
  const handlers = new Map<string, Set<(payload: unknown) => void>>();
  return {
    invoke: vi.fn(),
    listen: vi.fn((event: string, handler: (payload: unknown) => void) => {
      if (!handlers.has(event)) handlers.set(event, new Set());
      handlers.get(event)!.add(handler);
      return () => handlers.get(event)?.delete(handler);
    }),
    emit(event: string, payload: unknown) {
      handlers.get(event)?.forEach((handler) => handler(payload));
    },
    listeners(event: string) {
      return handlers.get(event)?.size ?? 0;
    },
    reset() {
      handlers.clear();
    },
  };
});
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: backend.invoke,
  listen: backend.listen,
}));

const NAME = "Purchase receipt.pdf";
const PREVIEW_ID = 5;

let rect: { x: number; y: number; width: number; height: number };
const resizeObservers: (() => void)[] = [];

function boundsCalls() {
  return backend.invoke.mock.calls
    .filter(([command]) => command === "set_preview_bounds")
    .map(
      ([, args]) =>
        args as {
          previewId: number;
          bounds: typeof rect;
          devicePixelRatio: number;
          visible: boolean;
        },
    );
}
const lastBounds = () => boundsCalls().at(-1);

beforeEach(() => {
  backend.reset();
  backend.invoke.mockReset().mockResolvedValue(null);
  rect = { x: 20, y: 30, width: 640, height: 480 };
  resizeObservers.length = 0;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(
    () =>
      ({
        ...rect,
        left: rect.x,
        top: rect.y,
        right: rect.x + rect.width,
        bottom: rect.y + rect.height,
        toJSON: () => ({}),
      }) as DOMRect,
  );
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: ResizeObserverCallback) {
        resizeObservers.push(() => callback([], this as unknown as ResizeObserver));
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** The surface with the three things that can be drawn over it. */
function Harness() {
  const [confirming, setConfirming] = useState(false);
  const notify = useToast();
  return (
    <>
      <PreviewSurface previewId={PREVIEW_ID} name={NAME} />
      <Button onClick={() => setConfirming(true)}>Delete</Button>
      <Menu trigger={<Button>Actions</Button>}>
        <MenuItem onSelect={() => {}}>One</MenuItem>
      </Menu>
      <Button onClick={() => notify("Opened Purchase receipt.pdf in another app.")}>Toast</Button>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title="Delete this document?"
        description="It will be removed."
        confirmLabel="Delete document"
        onConfirm={() => {}}
      />
    </>
  );
}

function renderHarness() {
  return render(
    <ToastProvider>
      <Harness />
    </ToastProvider>,
  );
}

describe("PreviewSurface: bounds (007 contracts/ui-document-preview.md §2, 007 contracts/tauri-commands.md set_preview_bounds)", () => {
  it("sends its rectangle on mount", async () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);

    await waitFor(() => expect(lastBounds()).toBeDefined());
    expect(lastBounds()).toEqual({
      previewId: PREVIEW_ID,
      bounds: { x: 20, y: 30, width: 640, height: 480 },
      devicePixelRatio: 1,
      visible: true,
    });
  });

  it("sends the page's devicePixelRatio, and sends again when only that changes (#381)", async () => {
    vi.stubGlobal("devicePixelRatio", 1.5);
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
    await waitFor(() => expect(lastBounds()?.devicePixelRatio).toBe(1.5));
    const sent = boundsCalls().length;

    // An OS text size changed while the viewer is open: the same CSS
    // rectangle now covers more of the window.
    vi.stubGlobal("devicePixelRatio", 1.25);
    act(() => {
      window.dispatchEvent(new Event("resize"));
    });

    await waitFor(() => expect(boundsCalls().length).toBeGreaterThan(sent));
    expect(lastBounds()).toMatchObject({
      bounds: { x: 20, y: 30, width: 640, height: 480 },
      devicePixelRatio: 1.25,
    });
  });

  it("asks again when the document is ready, so the backend shows the surface it kept hidden", async () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
    await waitFor(() => expect(boundsCalls()).toHaveLength(1));

    act(() => backend.emit("preview:pdf-ready", { previewId: PREVIEW_ID }));

    await waitFor(() => expect(boundsCalls()).toHaveLength(2));
    expect(lastBounds()).toMatchObject({ previewId: PREVIEW_ID, visible: true });
  });

  it("sends the new rectangle when the page area is resized", async () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
    await waitFor(() => expect(lastBounds()).toBeDefined());
    const sent = boundsCalls().length;

    rect = { x: 20, y: 30, width: 500, height: 400 };
    act(() => resizeObservers.forEach((resize) => resize()));

    await waitFor(() => expect(boundsCalls().length).toBeGreaterThan(sent));
    expect(lastBounds()?.bounds).toEqual({ x: 20, y: 30, width: 500, height: 400 });
  });

  it("sends the new rectangle when the window is resized", async () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
    await waitFor(() => expect(lastBounds()).toBeDefined());
    const sent = boundsCalls().length;

    rect = { x: 0, y: 48, width: 900, height: 700 };
    act(() => {
      window.dispatchEvent(new Event("resize"));
    });

    await waitFor(() => expect(boundsCalls().length).toBeGreaterThan(sent));
    expect(lastBounds()?.bounds).toEqual({ x: 0, y: 48, width: 900, height: 700 });
  });

  // 033 FR-008: in a short window the viewer scrolls, taking the page area
  // past the window's top, where the surface can't go (the backend refuses a
  // place outside the window).
  it("sends the part inside the window when a scroll takes it past an edge, and again on each scroll", async () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
    await waitFor(() => expect(lastBounds()).toBeDefined());

    rect = { x: 20, y: -100, width: 640, height: 480 };
    act(() => {
      document.body.dispatchEvent(new Event("scroll"));
    });
    await waitFor(() =>
      expect(lastBounds()?.bounds).toEqual({ x: 20, y: 0, width: 640, height: 380 }),
    );
    expect(lastBounds()?.visible).toBe(true);

    rect = { x: 20, y: 600, width: 640, height: 480 };
    act(() => {
      document.body.dispatchEvent(new Event("scroll"));
    });
    await waitFor(() =>
      expect(lastBounds()?.bounds).toEqual({ x: 20, y: 600, width: 640, height: 168 }),
    );
  });

  // 033 FR-011: a pinch magnifies the view of the page and moves it.
  it("sends its place in the pinched view of the page, and again when the view moves", async () => {
    const view = Object.assign(new EventTarget(), {
      offsetLeft: 0,
      offsetTop: 0,
      width: 1024,
      height: 768,
      scale: 1,
    });
    Object.defineProperty(window, "visualViewport", { value: view, configurable: true });
    try {
      render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
      await waitFor(() => expect(lastBounds()).toBeDefined());

      rect = { x: 20, y: 100, width: 640, height: 480 };
      Object.assign(view, { offsetLeft: 100, offsetTop: 50, width: 400, height: 300, scale: 2 });
      act(() => {
        view.dispatchEvent(new Event("resize"));
      });
      await waitFor(() =>
        expect(lastBounds()?.bounds).toEqual({ x: 0, y: 50, width: 400, height: 250 }),
      );
      expect(lastBounds()?.visible).toBe(true);

      Object.assign(view, { offsetLeft: 0, offsetTop: 0 });
      act(() => {
        view.dispatchEvent(new Event("scroll"));
      });
      await waitFor(() =>
        expect(lastBounds()?.bounds).toEqual({ x: 20, y: 100, width: 380, height: 200 }),
      );
    } finally {
      Reflect.deleteProperty(window, "visualViewport");
    }
  });

  // 033 FR-011: WebView2 keeps a pinch's magnification out of devicePixelRatio,
  // in the visual viewport's scale, with the window's width as it was; WebKitGTK
  // and WKWebView put it in the ratio and shrink the window's width.
  it("allows for a pinch the pixel ratio doesn't hold, and not for one it does", async () => {
    const view = Object.assign(new EventTarget(), {
      offsetLeft: 0,
      offsetTop: 0,
      width: 512,
      height: 384,
      scale: 2,
    });
    Object.defineProperty(window, "visualViewport", { value: view, configurable: true });
    const inner = Object.getOwnPropertyDescriptor(window, "innerWidth");
    const client = Object.getOwnPropertyDescriptor(Element.prototype, "clientWidth");
    // The layout is 1008 wide (a scrollbar's 16 px off 1024) either way.
    Object.defineProperty(Element.prototype, "clientWidth", { value: 1008, configurable: true });
    Object.defineProperty(window, "innerWidth", { value: 1024, configurable: true });
    try {
      render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
      await waitFor(() => expect(lastBounds()).toBeDefined());
      // Window 1024 wide, as before the pinch: the ratio is apart.
      expect(lastBounds()?.devicePixelRatio).toBe(2);
      // The window's width is half, and the ratio holds the pinch.
      Object.defineProperty(window, "innerWidth", { value: 512, configurable: true });
      act(() => {
        view.dispatchEvent(new Event("resize"));
      });
      await waitFor(() => expect(lastBounds()?.devicePixelRatio).toBe(1));
    } finally {
      Reflect.deleteProperty(window, "visualViewport");
      if (inner) Object.defineProperty(window, "innerWidth", inner);
      if (client) Object.defineProperty(Element.prototype, "clientWidth", client);
    }
  });

  it("is hidden while a scroll has taken it out of the window", async () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
    await waitFor(() => expect(lastBounds()).toBeDefined());

    rect = { x: 20, y: -600, width: 640, height: 480 };
    act(() => {
      document.body.dispatchEvent(new Event("scroll"));
    });

    await waitFor(() => expect(lastBounds()?.visible).toBe(false));
    expect(lastBounds()?.bounds.width).toBeGreaterThanOrEqual(1);
    expect(lastBounds()?.bounds.height).toBeGreaterThanOrEqual(1);
  });
});

describe("PreviewSurface: hidden while something is drawn over the viewer (007 contracts/ui-document-preview.md §2)", () => {
  it("is hidden while a ConfirmDialog is open, and shown once it is gone", async () => {
    const user = userEvent.setup();
    renderHarness();
    await waitFor(() => expect(lastBounds()?.visible).toBe(true));

    await user.click(screen.getByRole("button", { name: "Delete" }));
    const confirm = await screen.findByRole("alertdialog");
    await waitFor(() => expect(lastBounds()?.visible).toBe(false));

    await user.click(within(confirm).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(lastBounds()?.visible).toBe(true));
  });

  it("is hidden while a Menu is open, and shown once it is closed", async () => {
    const user = userEvent.setup();
    renderHarness();
    await waitFor(() => expect(lastBounds()?.visible).toBe(true));

    await user.click(screen.getByRole("button", { name: "Actions" }));
    await screen.findByRole("menu");
    await waitFor(() => expect(lastBounds()?.visible).toBe(false));

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    await waitFor(() => expect(lastBounds()?.visible).toBe(true));
  });

  it("is hidden while a toast is showing, and shown once it is dismissed", async () => {
    const user = userEvent.setup();
    renderHarness();
    await waitFor(() => expect(lastBounds()?.visible).toBe(true));

    await user.click(screen.getByRole("button", { name: "Toast" }));
    await screen.findByText("Opened Purchase receipt.pdf in another app.");
    await waitFor(() => expect(lastBounds()?.visible).toBe(false));

    await user.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(lastBounds()?.visible).toBe(true));
  });
});

describe("PreviewSurface: progress and accessibility (007 contracts/ui-document-preview.md §2, §8)", () => {
  it("shows Preparing with a spinner, announced politely, until preview:pdf-ready for its id", async () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);

    const preparing = screen.getByText(`Preparing ${NAME}…`);
    const live = preparing.closest('[aria-live="polite"]');
    expect(live).not.toBeNull();
    expect(live!.querySelector(".hd-spinner")).not.toBeNull();

    // Another preview's event is not ours.
    act(() => backend.emit("preview:pdf-ready", { previewId: PREVIEW_ID + 1 }));
    expect(screen.getByText(`Preparing ${NAME}…`)).toBeInTheDocument();

    act(() => backend.emit("preview:pdf-ready", { previewId: PREVIEW_ID }));
    await waitFor(() => expect(screen.queryByText(`Preparing ${NAME}…`)).not.toBeInTheDocument());
  });

  it("is a region named for the document, with the F6 hint visually hidden inside it", () => {
    render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);

    const region = screen.getByRole("region", { name: `${NAME}, PDF` });
    const hint = within(region).getByText(
      "Press F6 to move into the document, and F6 again to come back.",
    );
    expect(hint).toHaveClass("hd-sr-only");
  });

  it("stops listening when it unmounts", () => {
    const { unmount } = render(<PreviewSurface previewId={PREVIEW_ID} name={NAME} />);
    expect(backend.listeners("preview:pdf-ready")).toBeGreaterThan(0);

    unmount();

    expect(backend.listeners("preview:pdf-ready")).toBe(0);
  });
});
