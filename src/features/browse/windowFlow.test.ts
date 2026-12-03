import { describe, expect, it } from "vitest";
import {
  buildFlow,
  groupOf,
  rangesIn,
  segmentsOf,
  slotAt,
  slotUnder,
  spanHeight,
  windowFor,
} from "./windowFlow";

/** Three groups of 4, 0 and 6 slots, each slot 10 px tall (the second slot of
 * the first group 30), a 20 px title on each group, and 5 px before the first. */
function sample() {
  return buildFlow({
    slots: [4, 0, 6],
    heightOf: (group, slot) => (group === 0 && slot === 1 ? 30 : 10),
    chrome: [20, 20, 20],
    origin: 5,
  });
}

describe("buildFlow (issue #109)", () => {
  it("puts each slot below the one before, the chrome of its group and the origin", () => {
    const flow = sample();
    expect(flow.total).toBe(10);
    expect(flow.starts).toEqual([0, 4, 4]);
    // 5 origin + 20 title = 25, then 10, 30, 10, 10.
    expect(Array.from(flow.tops.slice(0, 4))).toEqual([25, 35, 65, 75]);
    expect(flow.ends[0]).toBe(85);
    // The empty group still has its title; the third starts 20 below.
    expect(flow.ends[1]).toBe(105);
    expect(flow.tops[4]).toBe(125);
    expect(flow.ends[2]).toBe(185);
    expect(flow.tops[10]).toBe(185);
  });

  it("is an empty list when there are no groups", () => {
    const flow = buildFlow({ slots: [], heightOf: () => 10, chrome: [], origin: 40 });
    expect(flow.total).toBe(0);
    expect(Array.from(flow.tops)).toEqual([40]);
    expect(windowFor(flow, 0, 800, 10)).toEqual({ first: 0, last: 0 });
  });
});

describe("slotAt", () => {
  it("finds the slot a position falls in, whatever the heights", () => {
    const flow = sample();
    expect(slotAt(flow, 0)).toBe(0);
    expect(slotAt(flow, 25)).toBe(0);
    expect(slotAt(flow, 34.9)).toBe(0);
    expect(slotAt(flow, 35)).toBe(1);
    expect(slotAt(flow, 64)).toBe(1);
    expect(slotAt(flow, 65)).toBe(2);
    expect(slotAt(flow, 1000)).toBe(10);
  });

  it("matches a scan of the slots for every position", () => {
    const flow = sample();
    for (let y = 0; y < 200; y += 0.5) {
      let expected = 0;
      while (expected < flow.total && flow.tops[expected + 1] <= y) expected += 1;
      expect(slotAt(flow, y)).toBe(expected);
    }
  });
});

describe("slotUnder", () => {
  it("is the slot a position falls in, or the first below a title it falls in", () => {
    const flow = sample();
    expect(slotUnder(flow, 30)).toBe(0);
    expect(slotUnder(flow, 84.9)).toBe(3);
    // The first group ends at 85; the titles of the empty group and the third
    // run to 125, where the third's first slot (slot 4) starts.
    expect(slotUnder(flow, 85)).toBe(4);
    expect(slotUnder(flow, 124)).toBe(4);
    expect(slotUnder(flow, 125)).toBe(4);
    expect(slotUnder(flow, 135)).toBe(5);
    // Past the end, the last slot.
    expect(slotUnder(flow, 1000)).toBe(9);
  });

  it("names the group a slot is in, past an empty one", () => {
    const flow = sample();
    expect(groupOf(flow, 0)).toBe(0);
    expect(groupOf(flow, 3)).toBe(0);
    expect(groupOf(flow, 4)).toBe(2);
    expect(groupOf(flow, 9)).toBe(2);
  });
});

describe("windowFor", () => {
  it("rounds the window out to whole steps and keeps it inside the list", () => {
    const flow = buildFlow({
      slots: [1000],
      heightOf: () => 64,
      chrome: [0],
      origin: 0,
    });
    // 1000 px of band over 64 px slots: slots 15 to 31, in steps of 10: 10 to 40.
    expect(windowFor(flow, 1000, 2000, 10)).toEqual({ first: 10, last: 40 });
    expect(windowFor(flow, -5000, 300, 10)).toEqual({ first: 0, last: 10 });
    expect(windowFor(flow, 63000, 90000, 10)).toEqual({ first: 980, last: 1000 });
  });

  it("always names at least one slot of a list that has any", () => {
    const flow = sample();
    const past = windowFor(flow, 5000, 6000, 10);
    expect(past.last).toBeGreaterThan(past.first);
    expect(past.first).toBeLessThan(flow.total);
  });
});

describe("segmentsOf", () => {
  it("leaves a group the window misses to one spacer", () => {
    expect(segmentsOf(6, [[10, 20]])).toEqual([{ from: 0, to: 6, mounted: false }]);
    expect(segmentsOf(6, [[-20, -10]])).toEqual([{ from: 0, to: 6, mounted: false }]);
    expect(segmentsOf(0, [[0, 10]])).toEqual([]);
  });

  it("draws the part of the window in the group and spaces the rest", () => {
    expect(segmentsOf(100, [[40, 60]])).toEqual([
      { from: 0, to: 40, mounted: false },
      { from: 40, to: 60, mounted: true },
      { from: 60, to: 100, mounted: false },
    ]);
    expect(segmentsOf(100, [[-30, 20]])).toEqual([
      { from: 0, to: 20, mounted: true },
      { from: 20, to: 100, mounted: false },
    ]);
    expect(segmentsOf(10, [[0, 50]])).toEqual([{ from: 0, to: 10, mounted: true }]);
  });

  it("merges ranges that touch or overlap, whatever their order", () => {
    expect(
      segmentsOf(100, [
        [60, 70],
        [40, 60],
        [65, 80],
      ]),
    ).toEqual([
      { from: 0, to: 40, mounted: false },
      { from: 40, to: 80, mounted: true },
      { from: 80, to: 100, mounted: false },
    ]);
  });

  it("keeps a separate range, such as the focused slot, beside the window", () => {
    expect(
      segmentsOf(100, [
        [40, 60],
        [2, 9],
      ]),
    ).toEqual([
      { from: 0, to: 2, mounted: false },
      { from: 2, to: 9, mounted: true },
      { from: 9, to: 40, mounted: false },
      { from: 40, to: 60, mounted: true },
      { from: 60, to: 100, mounted: false },
    ]);
    // A range the group no longer has is ignored.
    expect(
      segmentsOf(10, [
        [0, 5],
        [47, 54],
      ]),
    ).toEqual([
      { from: 0, to: 5, mounted: true },
      { from: 5, to: 10, mounted: false },
    ]);
  });
});

describe("rangesIn", () => {
  it("gives the window in the group's own numbers, and the pinned slot with its neighbours", () => {
    const flow = sample();
    // The third group's slots are numbered 4 to 9.
    expect(rangesIn(flow, 2, { first: 2, last: 6 }, null)).toEqual([[-2, 2]]);
    expect(rangesIn(flow, 2, { first: 2, last: 6 }, { group: 2, slot: 5 })).toEqual([
      [-2, 2],
      [2, 9],
    ]);
    expect(rangesIn(flow, 0, { first: 2, last: 6 }, { group: 2, slot: 5 })).toEqual([[2, 6]]);
  });

  it("draws the neighbours of a pinned slot that the window has left", () => {
    const flow = buildFlow({ slots: [100], heightOf: () => 10, chrome: [0], origin: 0 });
    const ranges = rangesIn(flow, 0, { first: 60, last: 90 }, { group: 0, slot: 5 });
    expect(segmentsOf(100, ranges).filter((s) => s.mounted)).toEqual([
      { from: 2, to: 9, mounted: true },
      { from: 60, to: 90, mounted: true },
    ]);
  });
});

describe("spanHeight", () => {
  it("adds up the slots of a stretch, to the end of the group when it runs there", () => {
    const flow = sample();
    expect(spanHeight(flow, 0, 0, 2)).toBe(40);
    expect(spanHeight(flow, 0, 1, 4)).toBe(50);
    expect(spanHeight(flow, 0, 0, 4)).toBe(60);
    expect(spanHeight(flow, 2, 2, 6)).toBe(40);
  });

  it("makes the spacers and the drawn slots add up to the group's height", () => {
    const flow = sample();
    const segments = segmentsOf(4, [[1, 2]]);
    const total = segments.reduce((sum, s) => sum + spanHeight(flow, 0, s.from, s.to), 0);
    expect(total).toBe(flow.ends[0] - flow.tops[0]);
  });
});
