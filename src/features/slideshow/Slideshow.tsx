import { useCallback, useEffect, useMemo, useReducer, useRef, useState } from "react";
import type { MouseEvent } from "react";
import { Button, Menu, MenuRadioGroup, MenuRadioItem } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { loadAppearance, saveAppearance } from "../app/appearance";
import type { Appearance } from "../app/appearance";
import { firearmName, useCollection } from "../app/collectionStore";
import { listPhotoRefs } from "../media/mediaService";
import { recordNameText } from "../mounts/recordNames";
import type { RecordRef } from "../mounts/types";
import { useSessionScope } from "../session/sessionScope";
import type { PhotoRef } from "./order";
import { include, move, pickAhead } from "./session";
import type { SlideshowSession } from "./session";
import { SlideCaption } from "./SlideCaption";
import type { CaptionText } from "./SlideCaption";
import { useFullScreen } from "./useFullScreen";
import { useSlides } from "./useSlides";
import "./slideshow.css";

/** How long the controls stay after the last input (030 FR-011). */
const CONTROLS_MS = 3000;
/** The crossfade, as slideshow.css has it (030 FR-010). */
export const CROSSFADE_MS = 800;

const SECONDS: Appearance["slideshowSeconds"][] = [5, 8, 15, 30];

export interface SlideshowProps {
  session: SlideshowSession;
  showDisposed: boolean;
  onShowDisposedChange: (show: boolean) => void;
  onClose: () => void;
  onOpenRecord: (record: RecordRef) => void;
}

function reducedMotion(): boolean {
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}

/** Every photo of every included record, one at a time in random order
 * (030 US1 to US4). It fills the window in place of the app's frame. */
export function Slideshow({
  session,
  showDisposed,
  onShowDisposedChange,
  onClose,
  onOpenRecord,
}: SlideshowProps) {
  const scope = useSessionScope();
  const { firearmsById, accessoriesById, loaded } = useCollection();
  const [refs, setRefs] = useState<PhotoRef[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [seconds, setSeconds] = useState(loadAppearance().slideshowSeconds);
  const [accessories, setAccessories] = useState(loadAppearance().slideshowAccessories);
  // The session is changed in place; this draws it again.
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const [count, setCount] = useState<number | null>(null);
  const { fullScreen, toggle: toggleFullScreen } = useFullScreen();

  useEffect(() => {
    let canceled = false;
    listPhotoRefs(scope)
      .then((found) => !canceled && setRefs(found))
      .catch((e) => {
        if (!canceled && !scope.ended) {
          setError(e instanceof CommandFailure ? e.message : "The photos couldn't be loaded.");
        }
      });
    return () => {
      canceled = true;
    };
  }, [scope]);

  // 030 FR-001, FR-005, FR-006: the options alone decide, never the lists'
  // search or filters.
  const included = useMemo(() => {
    if (!refs || !loaded) return null;
    return refs.filter(({ owner }) => {
      if (owner.kind === "accessory" && !accessories) return false;
      const record = (owner.kind === "firearm" ? firearmsById : accessoriesById).get(owner.id);
      return record != null && (showDisposed || record.status === "active");
    });
  }, [refs, loaded, accessories, showDisposed, firearmsById, accessoriesById]);

  useEffect(() => {
    if (!included) return;
    include(session, included, `${seconds}/${accessories}/${showDisposed}`);
    pickAhead(session, included.length);
    setCount(included.length);
    redraw();
    // The options change `included` or are named here.
  }, [session, included, seconds, accessories, showDisposed]);

  const ready = count != null;
  const current = ready ? session.history[session.at] : undefined;
  const { shown, leaving } = useSlides(
    current,
    ready ? session.history[session.at + 1] : undefined,
    ready ? session.history[session.at - 1] : undefined,
  );

  const go = useCallback(
    (by: -1 | 1) => {
      if (count == null) return;
      move(session, by, count);
      redraw();
    },
    [session, count],
  );
  const togglePlaying = useCallback(() => {
    session.playing = !session.playing;
    redraw();
  }, [session]);
  const toggleCaption = useCallback(() => {
    session.caption = !session.caption;
    redraw();
  }, [session]);

  // 030 FR-009: the time counts from when the photo is on screen.
  const onScreen = shown != null && !shown.waiting && shown.photo.id === current?.id;
  useEffect(() => {
    if (!session.playing || !onScreen || (count ?? 0) < 2) return;
    const timer = setTimeout(() => go(1), seconds * 1000);
    return () => clearTimeout(timer);
  }, [session.playing, session.at, onScreen, count, seconds, go, session]);

  const [fading, setFading] = useState<number | null>(null);
  useEffect(() => {
    if (!leaving || reducedMotion()) return;
    setFading(leaving.photo.id);
    const timer = setTimeout(() => setFading(null), CROSSFADE_MS);
    return () => clearTimeout(timer);
  }, [leaving]);

  // 030 FR-011: the controls come with input and go when it stops.
  const [awake, setAwake] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const pointerOnControl = useRef(false);
  const lastInput = useRef<"pointer" | "keyboard" | null>(null);
  const sleep = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const wake = useCallback(() => {
    setAwake(true);
    clearTimeout(sleep.current);
    const rest = () => {
      const focused =
        lastInput.current === "keyboard" &&
        document.activeElement?.closest(".hd-show__control") != null;
      if (pointerOnControl.current || focused || document.querySelector('[role="menu"]')) {
        sleep.current = setTimeout(rest, CONTROLS_MS);
      } else {
        setAwake(false);
      }
    };
    sleep.current = setTimeout(rest, CONTROLS_MS);
  }, []);

  useEffect(() => root.current?.focus(), []);

  useEffect(() => {
    function onPointer(event: Event) {
      if (event.type === "pointerdown") lastInput.current = "pointer";
      pointerOnControl.current =
        event.target instanceof Element && event.target.closest(".hd-show__control") != null;
      wake();
    }
    window.addEventListener("pointermove", onPointer);
    window.addEventListener("pointerdown", onPointer);
    return () => {
      clearTimeout(sleep.current);
      window.removeEventListener("pointermove", onPointer);
      window.removeEventListener("pointerdown", onPointer);
    };
  }, [wake]);

  useEffect(() => {
    // 030 FR-014.
    function onKeyDown(event: KeyboardEvent) {
      lastInput.current = "keyboard";
      wake();
      if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
      if (document.querySelector('[role="menu"], [role="dialog"], [role="alertdialog"]')) return;
      const onControl =
        event.target instanceof Element && event.target.closest("button, a") != null;
      const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
      if ((key === " " || key === "Enter") && onControl) return;
      const actions: Record<string, () => void> = {
        ArrowLeft: () => go(-1),
        ArrowRight: () => go(1),
        " ": togglePlaying,
        i: toggleCaption,
        Enter: toggleCaption,
        f: toggleFullScreen,
        Escape: () =>
          root.current?.querySelector(".hd-show__caption") ? toggleCaption() : onClose(),
      };
      const action = actions[key];
      if (!action) return;
      event.preventDefault();
      if (!event.repeat || key.startsWith("Arrow")) action();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [wake, go, togglePlaying, toggleCaption, toggleFullScreen, onClose, session]);

  const record = shown
    ? shown.photo.owner.kind === "firearm"
      ? firearmsById.get(shown.photo.owner.id)
      : accessoriesById.get(shown.photo.owner.id)
    : undefined;

  // 030 FR-020: these fields and no others.
  const caption = useMemo<CaptionText | null>(() => {
    if (!shown) return null;
    const { kind, id } = shown.photo.owner;
    const join = (parts: (string | number | null)[]) => parts.filter(Boolean).join(" · ");
    if (kind === "firearm") {
      const firearm = firearmsById.get(id);
      if (!firearm) return null;
      return {
        name: firearmName(firearm),
        disposed: firearm.status === "disposed",
        lines: [
          join([firearm.firearmTypeName, firearm.cartridge, firearm.actionTypeName]),
          join([shown.year, shown.country && `Made in ${shown.country}`]),
        ].filter(Boolean),
      };
    }
    const accessory = accessoriesById.get(id);
    if (!accessory) return null;
    return {
      name: `${accessory.make} ${accessory.model}`.trim(),
      disposed: accessory.status === "disposed",
      lines: [
        join([accessory.kindName, accessory.cartridge]),
        accessory.mountedOn ? `Mounted on ${recordNameText(accessory.mountedOn)}` : "",
      ].filter(Boolean),
    };
  }, [shown, firearmsById, accessoriesById]);

  const empty = ready && count === 0;
  const name = caption?.name ?? "";
  const single = (count ?? 0) < 2;

  function onClick(event: MouseEvent) {
    const target = event.target as Element;
    // The menu is drawn elsewhere on the page, but its clicks arrive here too.
    if (!root.current?.contains(target) || target.closest("button, a")) return;
    if (shown) toggleCaption();
  }

  return (
    // The keys do all a click does (030 FR-014).
    <div
      ref={root}
      className="hd-show"
      data-controls={awake || empty || error ? "shown" : "hidden"}
      tabIndex={-1}
      onClick={onClick}
      // A menu gives focus back to its button. After a mouse or touch choice,
      // take it from there, so Space still pauses (030 FR-014).
      onFocus={(event) => {
        if (lastInput.current === "pointer" && event.target.closest(".hd-show__control")) {
          root.current?.focus();
        }
      }}
    >
      <h1 className="hd-sr-only">Slideshow</h1>
      {leaving?.url && fading === leaving.photo.id && (
        <img
          key={leaving.photo.id}
          className="hd-show__photo hd-show__photo--leaving"
          src={leaving.url}
          alt=""
        />
      )}
      {shown?.url && (
        <img
          key={shown.photo.id}
          className={reducedMotion() ? "hd-show__photo" : "hd-show__photo hd-show__photo--entering"}
          src={shown.url}
          alt={record ? name : ""}
          data-photo={shown.photo.id}
        />
      )}
      {shown && !shown.url && (
        <p className="hd-show__message" data-photo={shown.photo.id}>
          {shown.problem ?? "This photo can’t be shown."}
        </p>
      )}
      {(empty || error) && (
        <p className="hd-show__message" role="status">
          {error ?? "There are no photos to show."}
        </p>
      )}

      {session.caption && shown && caption && (
        <SlideCaption
          text={caption}
          slide={shown}
          onOpenRecord={() => {
            session.playing = false;
            onOpenRecord(shown.photo.owner);
          }}
        />
      )}

      {/* A mouse press leaves focus where it is, so Space still pauses. */}
      <div className="hd-show__controls" onMouseDown={(event) => event.preventDefault()}>
        {!empty && (
          <>
            <Button
              className="hd-show__control hd-show__step hd-show__step--back"
              icon="chevronLeft"
              aria-label="Back"
              title="Back (←)"
              disabled={!ready || session.at === 0}
              onClick={() => go(-1)}
            />
            <Button
              className="hd-show__control hd-show__step hd-show__step--forward"
              icon="chevronRight"
              aria-label="Forward"
              title="Forward (→)"
              disabled={!ready || single}
              onClick={() => go(1)}
            />
          </>
        )}
        <div className="hd-show__bar hd-show__bar--top">
          <Button
            className="hd-show__control"
            size="sm"
            icon={fullScreen ? "shrink" : "expand"}
            title={fullScreen ? "Exit full screen (F)" : "Full screen (F)"}
            onClick={toggleFullScreen}
          >
            {fullScreen ? "Exit full screen" : "Full screen"}
          </Button>
          <Menu
            align="end"
            trigger={
              <Button className="hd-show__control hd-show__options" size="sm" icon="chevronDown">
                Options
              </Button>
            }
          >
            <MenuRadioGroup
              label="Time per photo"
              value={String(seconds)}
              onValueChange={(value) => {
                const next = Number(value) as Appearance["slideshowSeconds"];
                setSeconds(next);
                saveAppearance({ slideshowSeconds: next });
              }}
            >
              {SECONDS.map((s) => (
                <MenuRadioItem key={s} value={String(s)}>
                  {s} seconds
                </MenuRadioItem>
              ))}
            </MenuRadioGroup>
            <MenuRadioGroup
              label="Accessory photos"
              value={accessories ? "show" : "hide"}
              onValueChange={(value) => {
                setAccessories(value === "show");
                saveAppearance({ slideshowAccessories: value === "show" });
              }}
            >
              <MenuRadioItem value="hide">Hide</MenuRadioItem>
              <MenuRadioItem value="show">Show</MenuRadioItem>
            </MenuRadioGroup>
            <MenuRadioGroup
              label="Disposed"
              value={showDisposed ? "show" : "hide"}
              onValueChange={(value) => onShowDisposedChange(value === "show")}
            >
              <MenuRadioItem value="hide">Hide</MenuRadioItem>
              <MenuRadioItem value="show">Show</MenuRadioItem>
            </MenuRadioGroup>
          </Menu>
          <Button
            className="hd-show__control"
            size="sm"
            icon="close"
            title="Close (Esc)"
            onClick={onClose}
          >
            Close
          </Button>
        </div>
        {!empty && (
          <div className="hd-show__bar hd-show__bar--bottom">
            <Button
              className="hd-show__control"
              size="sm"
              icon={session.playing ? "pause" : "play"}
              title={session.playing ? "Pause (Space)" : "Play (Space)"}
              onClick={togglePlaying}
            >
              {session.playing ? "Pause" : "Play"}
            </Button>
            <Button
              className="hd-show__control"
              size="sm"
              icon="eye"
              title="Details (I)"
              aria-pressed={session.caption}
              disabled={!shown}
              onClick={toggleCaption}
            >
              Details
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}
