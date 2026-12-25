import { describe, expect, it } from "vitest";
import { expectWithinBudget } from "../../../e2e/support/budgets";
import { MAX_GAP, SlideshowOrder, itemKey } from "./order";
import type { PhotoRef } from "./order";

/** A small seeded generator, so a failing order can be rerun. */
function seeded(seed: number): () => number {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** `counts[i]` photos for firearm `i + 1`. */
function photos(counts: number[]): PhotoRef[] {
  let id = 0;
  return counts.flatMap((count, item) =>
    Array.from({ length: count }, () => ({
      id: ++id,
      owner: { kind: "firearm" as const, id: item + 1 },
    })),
  );
}

function take(order: SlideshowOrder, n: number): PhotoRef[] {
  return Array.from({ length: n }, () => order.next()!);
}

/** 030 SC-003: no two photos of one item closer than the gap. */
function expectGap(sequence: PhotoRef[], items: number) {
  const gap = Math.min(MAX_GAP, items - 1);
  sequence.forEach((photo, i) => {
    const before = sequence.slice(Math.max(0, i - gap), i).map((p) => itemKey(p.owner));
    expect(before, `pick ${i}`).not.toContain(itemKey(photo.owner));
  });
}

describe("the slideshow's order (030 research.md §1)", () => {
  // 030 US1-4, US1-5, US1-6, FR-017: rounds of a balanced collection are whole.
  it.each([1, 2, 3, 10, 11, 12, 13, 21, 25])(
    "shows every photo once a round and keeps the gap over reshuffles, with %i items",
    (items) => {
      for (const each of [1, 3, 7]) {
        for (let seed = 0; seed < 40; seed++) {
          const pool = photos(Array<number>(items).fill(each));
          const order = new SlideshowOrder(seeded(seed));
          order.reset(pool, []);
          const sequence = take(order, pool.length * 4);
          for (let round = 0; round < 4; round++) {
            const slice = sequence.slice(round * pool.length, (round + 1) * pool.length);
            expect(new Set(slice.map((p) => p.id)).size, `seed ${seed}`).toBe(pool.length);
          }
          expectGap(sequence, items);
        }
      }
    },
  );

  // 030 US1-7, FR-016, FR-017: the gap is never shortened; a round ends early.
  it("never shortens the gap for an item with many more photos, and shows them all in time", () => {
    for (let seed = 0; seed < 100; seed++) {
      const pool = photos([10, 1, 1]);
      const order = new SlideshowOrder(seeded(seed));
      order.reset(pool, []);
      const sequence = take(order, 600);
      expectGap(sequence, 3);
      expect(new Set(sequence.map((p) => p.id)).size).toBe(pool.length);
    }
  });

  it("keeps the gap over any mix of photo counts, and repeats no photo in a round", () => {
    for (let seed = 0; seed < 300; seed++) {
      const random = seeded(seed);
      const items = 1 + Math.floor(random() * 16);
      const pool = photos(Array.from({ length: items }, () => 1 + Math.floor(random() ** 3 * 12)));
      const order = new SlideshowOrder(random);
      order.reset(pool, []);
      const round = new Set<number>();
      const sequence: PhotoRef[] = [];
      for (let i = 0; i < pool.length * 3; i++) {
        const rounds = order.rounds;
        const photo = order.next()!;
        if (order.rounds !== rounds) round.clear();
        expect(round.has(photo.id), `seed ${seed}`).toBe(false);
        round.add(photo.id);
        sequence.push(photo);
      }
      expectGap(sequence, items);
    }
  });

  // 030 US1-8 and the one-photo edge case.
  it("lets one item's photos follow each other, each once a round", () => {
    const order = new SlideshowOrder(seeded(1));
    order.reset(photos([4]), []);
    expect(new Set(take(order, 4).map((p) => p.id)).size).toBe(4);
    order.reset(photos([1]), []);
    expect(take(order, 3).map((p) => p.id)).toEqual([1, 1, 1]);
  });

  it("is random", () => {
    const first = (seed: number) => {
      const order = new SlideshowOrder(seeded(seed));
      order.reset(photos(Array<number>(8).fill(2)), []);
      return take(order, 16)
        .map((p) => p.id)
        .join();
    };
    expect(new Set(Array.from({ length: 20 }, (_, i) => first(i))).size).toBe(20);
  });

  it("has nothing to bring up without photos", () => {
    const order = new SlideshowOrder(seeded(1));
    order.reset([], []);
    expect(order.next()).toBeNull();
  });

  // 030 FR-007, FR-016: an option's new round keeps the gap from what was shown.
  it("starts a new round that holds the gap and leaves out the photo on screen", () => {
    for (let seed = 0; seed < 100; seed++) {
      const order = new SlideshowOrder(seeded(seed));
      const before = photos(Array<number>(12).fill(2));
      order.reset(before, []);
      const shown = take(order, 15);
      const wider = photos([...Array<number>(12).fill(2), 2, 2]);
      order.reset(wider, shown);
      const after = take(order, wider.length - 1);
      expect(after.map((p) => p.id)).not.toContain(shown.at(-1)!.id);
      expect(new Set(after.map((p) => p.id)).size).toBe(wider.length - 1);
      expectGap([...shown, ...after], 12);
    }
  });

  // 030 US3-10: photos deleted or added while a record page was open.
  it("keeps its round when photos come and go, and gives back one picked but never shown", () => {
    for (let seed = 0; seed < 100; seed++) {
      const order = new SlideshowOrder(seeded(seed));
      const pool = photos(Array<number>(14).fill(1));
      order.reset(pool, []);
      const shown = take(order, 5);
      const unshown = order.next()!;
      const gone = pool.find((p) => ![...shown, unshown].includes(p))!;
      const added: PhotoRef = { id: 100, owner: { kind: "accessory", id: 1 } };
      order.update([...pool.filter((p) => p !== gone), added], shown, [unshown]);
      const rest = take(order, pool.length - 5);
      expect(order.rounds).toBe(1);
      expect([...shown, ...rest].map((p) => p.id).sort((a, b) => a - b)).toEqual(
        [...pool.filter((p) => p !== gone), added].map((p) => p.id),
      );
    }
  });

  // 030 SC-001: 10,000 items.
  it("starts within 1 s and picks within 100 ms at 10,000 items", async () => {
    const pool = photos(Array<number>(10_000).fill(3));
    const order = new SlideshowOrder(seeded(1));
    await expectWithinBudget("030 SC-001: the start", 1000, () => {
      const started = performance.now();
      order.reset(pool, []);
      order.next();
      return performance.now() - started;
    });
    await expectWithinBudget("030 SC-001: a pick", 100, () => {
      const started = performance.now();
      take(order, 20);
      return (performance.now() - started) / 20;
    });
  });
});
