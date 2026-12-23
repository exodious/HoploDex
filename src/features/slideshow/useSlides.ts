import { useEffect, useRef, useState } from "react";
import { getFirearm } from "../firearms/firearmsService";
import { isTooLarge } from "../media/attachmentLimits";
import { bytesToDataUrl } from "../../lib/bytes";
import { getPhotoOriginal, getPhotoThumbnail } from "../media/mediaService";
import { onePhotoAtATime } from "../media/onePhotoAtATime";
import { useSessionScope } from "../session/sessionScope";
import type { SessionScope } from "../session/sessionScope";
import type { PhotoRef } from "./order";

/** A photo ready to show. */
export interface Slide {
  photo: PhotoRef;
  /** Null when the photo can't be read or shown. */
  url: string | null;
  /** What to say in place of a photo that is refused for its pixel count; null for any other
   * failure, which gets the general message. */
  problem: string | null;
  /** The decoded photo, which the caption's color is read from. */
  image: HTMLImageElement | null;
  /** 030 FR-020: a firearm's. */
  year: number | null;
  country: string | null;
  /** The thumbnail, standing in until the photo arrives. */
  waiting?: boolean;
}

/** How long a photo may take before its thumbnail stands in. */
const THUMBNAIL_AFTER_MS = 100;

async function readPhoto(
  scope: SessionScope,
  id: number,
): Promise<{ url: string | null; image: HTMLImageElement | null; problem: string | null }> {
  let url: string | null = null;
  try {
    const bytes = await getPhotoOriginal(scope, id);
    // A photo is a JPEG or a PNG (001 FR-007).
    const type = new Uint8Array(bytes, 0, 1)[0] === 0x89 ? "image/png" : "image/jpeg";
    url = URL.createObjectURL(new Blob([bytes], { type }));
    const image = new Image();
    image.src = url;
    await image.decode?.();
    return { url, image, problem: null };
  } catch (e) {
    if (url) URL.revokeObjectURL(url);
    return { url: null, image: null, problem: isTooLarge(e) ? e.message : null };
  }
}

/** 030 FR-020: a firearm's year and country, which its summary doesn't carry. */
async function readMade(
  scope: SessionScope,
  { owner }: PhotoRef,
): Promise<Pick<Slide, "year" | "country">> {
  const firearm =
    owner.kind === "firearm" ? await getFirearm(scope, owner.id).catch(() => null) : null;
  return {
    year: firearm?.yearOfManufacture ?? null,
    country: firearm?.countryOfManufacture ?? null,
  };
}

/** Null when the photo was no longer wanted by the time its turn to be asked for came. */
async function load(
  scope: SessionScope,
  photo: PhotoRef,
  wanted: () => boolean,
): Promise<Slide | null> {
  const made = readMade(scope, photo);
  const read = await onePhotoAtATime(scope, "slideshow", wanted, () => readPhoto(scope, photo.id));
  return read && { photo, ...read, ...(await made) };
}

/** The slide to show for `current`: the one before it until it is ready, or
 * its thumbnail if that takes a while. Also reads `ahead`, keeps `behind`, and
 * lets go of every other photo (030 research.md §6). `leaving` is the slide a
 * crossfade is fading out. */
export function useSlides(
  current: PhotoRef | undefined,
  ahead: PhotoRef | undefined,
  behind: PhotoRef | undefined,
): { shown: Slide | null; leaving: Slide | null } {
  const scope = useSessionScope();
  const held = useRef(new Map<number, Promise<Slide | null>>());
  // The photos whose turn to be asked for is still worth taking.
  const wantedIds = useRef<(number | undefined)[]>([]);
  const [slides, setSlides] = useState<{ shown: Slide | null; leaving: Slide | null }>({
    shown: null,
    leaving: null,
  });

  useEffect(() => {
    const cache = held.current;
    return () => {
      wantedIds.current = [];
      for (const slide of cache.values()) {
        void slide.then((s) => s?.url && URL.revokeObjectURL(s.url));
      }
      cache.clear();
    };
  }, []);

  useEffect(() => {
    let canceled = false;
    wantedIds.current = [current?.id];
    const read = (photo: PhotoRef) => {
      let slide = held.current.get(photo.id);
      if (!slide) {
        const wanted = () =>
          held.current.get(photo.id) === slide && wantedIds.current.includes(photo.id);
        slide = load(scope, photo, wanted).then((loaded) => {
          if (!loaded && held.current.get(photo.id) === slide) held.current.delete(photo.id);
          return loaded;
        });
        held.current.set(photo.id, slide);
      }
      return slide;
    };
    if (!current) {
      setSlides({ shown: null, leaving: null });
      return;
    }
    const show = (slide: Slide) =>
      setSlides((was) => {
        const same = was.shown?.photo.id === slide.photo.id;
        if (same && !was.shown?.waiting) return was;
        // The photo replacing its own thumbnail starts no second crossfade.
        return { shown: slide, leaving: same ? was.leaving : was.shown };
      });
    let arrived = false;
    const standIn = setTimeout(() => {
      getPhotoThumbnail(scope, current.id)
        .then(async (bytes) => {
          if (canceled || arrived) return;
          const url = bytesToDataUrl(new Uint8Array(bytes), "image/jpeg");
          const none = { image: null, problem: null, year: null, country: null };
          const thumbnail = { photo: current, url, ...none, waiting: true };
          show(thumbnail);
          const made = await readMade(scope, current);
          if (!canceled && !arrived) show({ ...thumbnail, ...made });
        })
        .catch(() => {
          // The photo before stays until the full one arrives.
        });
    }, THUMBNAIL_AFTER_MS);
    void read(current).then((slide) => {
      arrived = true;
      clearTimeout(standIn);
      if (canceled) return;
      if (slide) show(slide);
      if (ahead) {
        wantedIds.current = [current.id, ahead.id];
        void read(ahead);
      }
    });
    return () => {
      canceled = true;
      clearTimeout(standIn);
    };
  }, [scope, current, ahead]);

  useEffect(() => {
    const wanted = new Set(
      [current, ahead, behind, slides.shown?.photo, slides.leaving?.photo].map((p) => p?.id),
    );
    for (const [id, slide] of held.current) {
      if (wanted.has(id)) continue;
      held.current.delete(id);
      void slide.then((s) => s?.url && URL.revokeObjectURL(s.url));
    }
  }, [current, ahead, behind, slides]);

  return slides;
}
