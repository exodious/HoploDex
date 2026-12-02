import { useEffect, useRef, useState } from "react";
import { getFirearm } from "../firearms/firearmsService";
import { isTooLarge } from "../media/attachmentLimits";
import { getPhotoOriginal } from "../media/mediaService";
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
  /** 030 FR-020: a firearm's, which its summary doesn't carry. */
  year: number | null;
  country: string | null;
}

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

async function load(scope: SessionScope, photo: PhotoRef): Promise<Slide> {
  const [read, firearm] = await Promise.all([
    readPhoto(scope, photo.id),
    photo.owner.kind === "firearm"
      ? getFirearm(scope, photo.owner.id).catch(() => null)
      : Promise.resolve(null),
  ]);
  return {
    photo,
    ...read,
    year: firearm?.yearOfManufacture ?? null,
    country: firearm?.countryOfManufacture ?? null,
  };
}

/** The slide to show for `current`: the one before it until it is ready. Also
 * reads `ahead` and `behind`, and lets go of every other photo
 * (030 research.md §6). `leaving` is the slide a crossfade is fading out. */
export function useSlides(
  current: PhotoRef | undefined,
  ahead: PhotoRef | undefined,
  behind: PhotoRef | undefined,
): { shown: Slide | null; leaving: Slide | null } {
  const scope = useSessionScope();
  const held = useRef(new Map<number, Promise<Slide>>());
  const [slides, setSlides] = useState<{ shown: Slide | null; leaving: Slide | null }>({
    shown: null,
    leaving: null,
  });

  useEffect(() => {
    const cache = held.current;
    return () => {
      for (const slide of cache.values()) {
        void slide.then((s) => s.url && URL.revokeObjectURL(s.url));
      }
      cache.clear();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const read = (photo: PhotoRef) => {
      let slide = held.current.get(photo.id);
      if (!slide) {
        slide = load(scope, photo);
        held.current.set(photo.id, slide);
      }
      return slide;
    };
    if (!current) {
      setSlides({ shown: null, leaving: null });
      return;
    }
    void read(current).then((slide) => {
      if (cancelled) return;
      setSlides((was) =>
        was.shown?.photo.id === slide.photo.id ? was : { shown: slide, leaving: was.shown },
      );
    });
    if (ahead) void read(ahead);
    return () => {
      cancelled = true;
    };
  }, [scope, current, ahead]);

  useEffect(() => {
    const wanted = new Set(
      [current, ahead, behind, slides.shown?.photo, slides.leaving?.photo].map((p) => p?.id),
    );
    for (const [id, slide] of held.current) {
      if (wanted.has(id)) continue;
      held.current.delete(id);
      void slide.then((s) => s.url && URL.revokeObjectURL(s.url));
    }
  }, [current, ahead, behind, slides]);

  return slides;
}
