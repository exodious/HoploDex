import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { SessionScopeWrapper } from "../../test/sessionScope";
import { createSessionScope } from "../session/sessionScope";
import type { PhotoRef } from "./order";
import { useSlides } from "./useSlides";

const backend = vi.hoisted(() => ({
  getPhotoOriginal: vi.fn(),
  getPhotoThumbnail: vi.fn(),
  getFirearm: vi.fn(),
}));

vi.mock("../media/mediaService", () => ({
  getPhotoOriginal: (_scope: unknown, id: number) => backend.getPhotoOriginal(id),
  getPhotoThumbnail: () => backend.getPhotoThumbnail(),
}));
vi.mock("../firearms/firearmsService", () => ({
  getFirearm: () => backend.getFirearm(),
}));

const settle = () => act(() => vi.advanceTimersByTimeAsync(0));

/** A hook over `photos` at position `at`, with originals answered by hand. */
function slidesOver(photos: PhotoRef[]) {
  const asked: number[] = [];
  const answers: (() => void)[] = [];
  backend.getPhotoOriginal.mockImplementation(
    (id: number) =>
      new Promise((resolve) => {
        asked.push(id);
        answers.push(() => resolve(new ArrayBuffer(4)));
      }),
  );
  const scope = createSessionScope(1);
  const view = renderHook((at: number) => useSlides(photos[at], photos[at + 1], photos[at - 1]), {
    initialProps: 0,
    wrapper: ({ children }) => <SessionScopeWrapper scope={scope}>{children}</SessionScopeWrapper>,
  });
  const go = async (at: number) => {
    view.rerender(at);
    await settle();
  };
  const answer = async (request: number) => {
    answers[request]();
    await settle();
  };
  return { ...view, asked, go, answer };
}

beforeEach(() => {
  vi.useFakeTimers();
  backend.getPhotoThumbnail.mockReset().mockResolvedValue(new ArrayBuffer(3));
  backend.getFirearm.mockReset();
  URL.createObjectURL = vi.fn(() => "blob:photo");
  URL.revokeObjectURL = vi.fn();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("030 US1 - photos that take a while (001 FR-007)", () => {
  it("asks for the current photo next after going forward and back, and skips the rest", async () => {
    const photos: PhotoRef[] = [1, 2, 3, 4, 5].map((id) => ({
      id,
      owner: { kind: "accessory", id },
    }));
    const { result, asked, go, answer } = slidesOver(photos);
    await settle();
    for (const at of [1, 2, 3, 2, 1]) await go(at);
    expect(asked).toEqual([1]);

    await answer(0);
    expect(asked).toEqual([1, 2]);
    await answer(1);
    expect(result.current.shown?.photo.id).toBe(2);
    expect(asked).toEqual([1, 2, 3]);
    await answer(2);
  });

  // 030 FR-020.
  it("gives the thumbnail its year and country without waiting for them", async () => {
    let read!: (firearm: object) => void;
    backend.getFirearm.mockReturnValue(new Promise((resolve) => (read = resolve)));
    const { result, answer } = slidesOver([{ id: 1, owner: { kind: "firearm", id: 1 } }]);
    await act(() => vi.advanceTimersByTimeAsync(110));
    expect(result.current.shown).toMatchObject({ waiting: true, year: null, country: null });

    read({ yearOfManufacture: 1944, countryOfManufacture: "Italy" });
    await settle();
    expect(result.current.shown).toMatchObject({ waiting: true, year: 1944, country: "Italy" });
    await answer(0);
  });
});
