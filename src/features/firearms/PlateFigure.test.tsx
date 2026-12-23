import { act, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bytesToDataUrl } from "../../lib/bytes";
import * as tauriClient from "../../services/tauriClient";
import { CommandFailure } from "../../services/tauriClient";
import { SessionScopeContext, createSessionScope } from "../session/sessionScope";
import { PlateFigure } from "./FirearmRecordPage";

// 001 FR-007: a photo over the pixel limit is refused by the backend when its
// original is asked for. The plate keeps the small thumbnail and shows no
// original, rather than a broken image. The backend is pinned at the IPC
// boundary; the scope and the thumbnail are real.

vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: vi.fn(),
}));

const THUMBNAIL = [1, 2, 3];
const ORIGINAL = [4, 5, 6, 7];

function renderPlate(photoId: number) {
  return render(
    <SessionScopeContext.Provider value={createSessionScope(1)}>
      <PlateFigure thumbnailPhotoId={photoId} typeKey="pistol" />
    </SessionScopeContext.Provider>,
  );
}

function backendAnswering(original: () => Promise<ArrayBuffer>) {
  vi.mocked(tauriClient.invoke).mockImplementation(async (command) => {
    if (command === "get_photo_thumbnail") return new Uint8Array(THUMBNAIL).buffer;
    if (command === "get_photo_original") return original();
    throw new Error(`unexpected command ${command}`);
  });
}

const originalCalls = () =>
  vi.mocked(tauriClient.invoke).mock.calls.filter(([c]) => c === "get_photo_original");

beforeEach(() => {
  vi.mocked(tauriClient.invoke).mockReset();
  URL.createObjectURL = vi.fn(() => "blob:original");
  URL.revokeObjectURL = vi.fn();
});

afterEach(() => vi.restoreAllMocks());

describe("PlateFigure: a photo with too many pixels (001 FR-007)", () => {
  it("keeps the thumbnail and shows no original when the original is refused", async () => {
    backendAnswering(async () => {
      throw new CommandFailure({
        code: "ATTACHMENT_TOO_LARGE",
        message: "This photo has too many pixels to show.",
      });
    });
    const { container } = renderPlate(7);

    await waitFor(() => expect(originalCalls()).toHaveLength(1));
    await waitFor(() =>
      expect(container.querySelector("img.hd-thumb__photo")).toHaveAttribute(
        "src",
        bytesToDataUrl(THUMBNAIL, "image/jpeg"),
      ),
    );
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(container.querySelector("img.hd-plate__photo")).toBeNull();
  });

  it("still shows the original of an ordinary photo over the thumbnail", async () => {
    backendAnswering(async () => new Uint8Array(ORIGINAL).buffer);
    const { container } = renderPlate(7);

    await waitFor(() =>
      expect(container.querySelector("img.hd-plate__photo")).toHaveAttribute(
        "src",
        "blob:original",
      ),
    );
  });
});

/** Answers each request for an original only when the test says so. */
function holdOriginals() {
  const held: { id: number; answer: () => void }[] = [];
  vi.mocked(tauriClient.invoke).mockImplementation(async (command, args) => {
    if (command === "get_photo_thumbnail") return new Uint8Array(THUMBNAIL).buffer;
    if (command !== "get_photo_original") throw new Error(`unexpected command ${command}`);
    const id = (args as { photoId: number }).photoId;
    // Its length says whose it is.
    return new Promise((resolve) =>
      held.push({ id, answer: () => resolve(new ArrayBuffer(10 + id)) }),
    );
  });
  URL.createObjectURL = vi.fn((blob: Blob) => `blob:original-${blob.size - 10}`);
  return held;
}

const settle = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)));

describe("PlateFigure: a photo that takes a while (001 FR-007)", () => {
  it("asks for one original at a time, skipping records moved past", async () => {
    const held = holdOriginals();
    const scope = createSessionScope(1);
    // Keyed, as AppShell keys a record page: each record mounts its own.
    const page = (id: number) => (
      <SessionScopeContext.Provider value={scope}>
        <PlateFigure key={id} thumbnailPhotoId={id} typeKey="pistol" />
      </SessionScopeContext.Provider>
    );
    const { container, rerender } = render(page(1));
    await settle();
    rerender(page(2));
    await settle();
    rerender(page(3));
    await settle();

    expect(held.map((request) => request.id)).toEqual([1]);
    held[0].answer();
    await settle();
    expect(held.map((request) => request.id)).toEqual([1, 3]);
    expect(container.querySelector("img.hd-plate__photo")).toBeNull();
    expect(container.querySelector("img.hd-thumb__photo")).not.toBeNull();

    held[1].answer();
    await waitFor(() =>
      expect(container.querySelector("img.hd-plate__photo")).toHaveAttribute(
        "src",
        "blob:original-3",
      ),
    );
  });
});
