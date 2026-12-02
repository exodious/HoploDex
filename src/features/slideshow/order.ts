import type { RecordRef } from "../mounts/types";

/** A photo and whose it is, as `list_photo_refs` gives it. */
export interface PhotoRef {
  id: number;
  owner: RecordRef;
}

/** 030 FR-016: how many other photos come between two of one item's. */
export const MAX_GAP = 10;

export function itemKey(owner: RecordRef): string {
  return `${owner.kind}:${owner.id}`;
}

function byItem(photos: PhotoRef[]): Map<string, PhotoRef[]> {
  const items = new Map<string, PhotoRef[]>();
  for (const photo of photos) {
    const key = itemKey(photo.owner);
    const held = items.get(key);
    if (held) held.push(photo);
    else items.set(key, [photo]);
  }
  return items;
}

/** The slideshow's random order (030 FR-015 to FR-017, research.md §1). Each
 * pick comes from the items the gap allows that the round has shown fewest
 * times, so a round of a balanced collection never strands a photo. */
export class SlideshowOrder {
  /** Counts the rounds begun since the last `reset`, from 1. */
  rounds = 1;
  private items = new Map<string, PhotoRef[]>();
  /** The round's photos not yet picked, by item. */
  private left = new Map<string, PhotoRef[]>();
  /** How many of each item's photos the round has picked. */
  private picked = new Map<string, number>();
  /** The items of the last `MAX_GAP` photos, newest last. */
  private recent: string[] = [];

  constructor(private readonly random: () => number = Math.random) {}

  /** A new round over `photos` (030 FR-007). The gap holds from `shown`,
   * whose last photo, if still among them, counts as the round's first. */
  reset(photos: PhotoRef[], shown: PhotoRef[]): void {
    this.items = byItem(photos);
    this.rounds = 1;
    this.beginRound();
    this.recall(shown);
    const current = shown.at(-1);
    if (current) {
      const key = itemKey(current.owner);
      const held = this.left.get(key);
      const index = held?.findIndex((photo) => photo.id === current.id) ?? -1;
      if (held && index >= 0) {
        held.splice(index, 1);
        this.picked.set(key, 1);
      }
    }
  }

  /** The same round over a changed set of photos: ones gone leave it and new
   * ones join it. `unshown` were picked and never put on screen, so they go
   * back into it, and the gap holds from `shown`. */
  update(photos: PhotoRef[], shown: PhotoRef[], unshown: PhotoRef[]): void {
    const before = new Set([...this.items.values()].flat().map((photo) => photo.id));
    const waiting = new Set([...this.left.values()].flat().map((photo) => photo.id));
    for (const photo of unshown) {
      waiting.add(photo.id);
      const key = itemKey(photo.owner);
      this.picked.set(key, Math.max(0, (this.picked.get(key) ?? 0) - 1));
    }
    this.items = byItem(photos);
    this.left = byItem(photos.filter((p) => waiting.has(p.id) || !before.has(p.id)));
    this.recall(shown);
  }

  /** The next photo, or null when there is none. */
  next(): PhotoRef | null {
    if (this.items.size === 0) return null;
    let photo = this.pick();
    if (!photo) {
      this.rounds += 1;
      this.beginRound();
      photo = this.pick();
    }
    return photo;
  }

  private beginRound() {
    this.left = new Map([...this.items].map(([key, photos]) => [key, [...photos]]));
    this.picked = new Map();
  }

  private recall(shown: PhotoRef[]) {
    this.recent = shown.slice(-MAX_GAP).map((photo) => itemKey(photo.owner));
  }

  /** A pick from this round, or null when the gap rules out all that is left. */
  private pick(): PhotoRef | null {
    const gap = Math.min(MAX_GAP, this.items.size - 1);
    const blocked = new Set(gap > 0 ? this.recent.slice(-gap) : []);
    let fewest = Infinity;
    let candidates: [string, PhotoRef[]][] = [];
    let weight = 0;
    for (const [key, photos] of this.left) {
      if (photos.length === 0 || blocked.has(key)) continue;
      const times = this.picked.get(key) ?? 0;
      if (times > fewest) continue;
      if (times < fewest) {
        fewest = times;
        candidates = [];
        weight = 0;
      }
      candidates.push([key, photos]);
      weight += photos.length;
    }
    let at = Math.floor(this.random() * weight);
    for (const [key, photos] of candidates) {
      if (at >= photos.length) {
        at -= photos.length;
        continue;
      }
      const [photo] = photos.splice(at, 1);
      this.picked.set(key, fewest + 1);
      this.recent = [...this.recent, key].slice(-MAX_GAP);
      return photo;
    }
    return null;
  }
}
