import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useDebounced } from "./searchHooks";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("useDebounced", () => {
  it("is not busy on first render, and passes the value on after the delay", () => {
    const { result, rerender } = renderHook(({ value }) => useDebounced(value, 150), {
      initialProps: { value: "" },
    });
    expect(window.__hoplodexBusy).toBe(0);

    rerender({ value: "colt" });
    expect(result.current).toBe("");
    expect(window.__hoplodexBusy).toBe(1);

    act(() => void vi.advanceTimersByTime(150));
    expect(result.current).toBe("colt");
    expect(window.__hoplodexBusy).toBe(0);
  });

  // A search that reported idle between its delay and the render of its query
  // let an E2E read the list before the search was even sent.
  it("stays busy after the delay until the new value is rendered", async () => {
    const { result, rerender } = renderHook(({ value }) => useDebounced(value, 150), {
      initialProps: { value: "" },
    });
    rerender({ value: "colt" });

    // The delay ends inside act, so React's render waits in act's queue until
    // the scope closes. Outside act the render is a Scheduler task, and
    // `await act(async () => {})` only waits one macrotask for it: a Scheduler
    // that has yielded (it does after 5 ms of real time, which a descheduled
    // thread on a busy runner is enough for) renders after the check below.
    await act(async () => {
      vi.advanceTimersByTime(150);
      expect(result.current).toBe("");
      expect(window.__hoplodexBusy).toBe(1);
    });
    expect(result.current).toBe("colt");
    expect(window.__hoplodexBusy).toBe(0);
  });

  it("stays busy through a burst of typing, counting it once", () => {
    const { result, rerender } = renderHook(({ value }) => useDebounced(value, 150), {
      initialProps: { value: "" },
    });
    rerender({ value: "c" });
    act(() => void vi.advanceTimersByTime(100));
    rerender({ value: "co" });
    expect(window.__hoplodexBusy).toBe(1);
    act(() => void vi.advanceTimersByTime(100));
    expect(result.current).toBe("");
    expect(window.__hoplodexBusy).toBe(1);

    act(() => void vi.advanceTimersByTime(50));
    expect(result.current).toBe("co");
    expect(window.__hoplodexBusy).toBe(0);
  });

  it("stops counting when the field goes away mid-delay", () => {
    const { rerender, unmount } = renderHook(({ value }) => useDebounced(value, 150), {
      initialProps: { value: "" },
    });
    rerender({ value: "colt" });
    expect(window.__hoplodexBusy).toBe(1);

    unmount();

    expect(window.__hoplodexBusy).toBe(0);
  });
});
