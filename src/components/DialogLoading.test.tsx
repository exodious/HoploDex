import { act, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DialogLoading } from "./Dialog";
import { LOAD_WAIT_MS } from "./useShownOnceLoaded";

const held = () => document.querySelector("[data-dialog-loading]") !== null;

describe("DialogLoading (#400)", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("holds its dialog unseen until what it shows has loaded", () => {
    const view = render(<DialogLoading when />);
    expect(held()).toBe(true);
    view.rerender(<DialogLoading when={false} />);
    expect(held()).toBe(false);
  });

  it("stops holding a dialog whose load is slow, and doesn't hide it again", () => {
    vi.useFakeTimers();
    const view = render(<DialogLoading when />);
    act(() => void vi.advanceTimersByTime(LOAD_WAIT_MS));
    expect(held()).toBe(false);
    view.rerender(<DialogLoading when={false} />);
    view.rerender(<DialogLoading when />);
    expect(held()).toBe(false);
  });
});
