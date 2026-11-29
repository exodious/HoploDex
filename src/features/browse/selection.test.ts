import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { RecordRef } from "../mounts/types";
import { selectedRecords, selectionKey, useSelection } from "./selection";

const a: RecordRef = { kind: "firearm", id: 1 };
const b: RecordRef = { kind: "firearm", id: 2 };
const c: RecordRef = { kind: "accessory", id: 1 };

describe("useSelection (023 FR-007, research.md §7)", () => {
  it("selects and unselects records, keyed by kind and id", () => {
    const { result } = renderHook(({ listed }) => useSelection(listed), {
      initialProps: { listed: [a, b, c] },
    });
    act(() => result.current.toggle(a, true));
    act(() => result.current.toggle(c, true));
    expect(result.current.isSelected(a)).toBe(true);
    expect(result.current.isSelected({ kind: "accessory", id: 1 })).toBe(true);
    expect(result.current.isSelected(b)).toBe(false);
    act(() => result.current.toggle(a, false));
    expect([...result.current.selected]).toEqual([selectionKey(c)]);
  });

  it("selects every record the list holds, and clears (023 US3-6)", () => {
    const { result } = renderHook(() => useSelection([a, b, c]));
    act(() => result.current.selectAll());
    expect(result.current.selected.size).toBe(3);
    act(() => result.current.clear());
    expect(result.current.selected.size).toBe(0);
  });

  it("drops a record the list no longer holds (023 US3-6)", () => {
    const { result, rerender } = renderHook(({ listed }) => useSelection(listed), {
      initialProps: { listed: [a, b] },
    });
    act(() => result.current.selectAll());
    rerender({ listed: [b] });
    expect([...result.current.selected]).toEqual([selectionKey(b)]);
  });

  it("lists the selected records in the list's order", () => {
    expect(selectedRecords([a, b, c], new Set([selectionKey(c), selectionKey(a)]))).toEqual([a, c]);
  });
});
