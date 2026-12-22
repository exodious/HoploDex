import { useContext, useEffect, useRef, useState } from "react";
import { onePhotoAtATime } from "./onePhotoAtATime";
import { useSessionScope } from "../session/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { pauseIdleForFileInput } from "../session/useIdleActivity";
import type { ChangeEvent } from "react";
import { Button, ConfirmDialog, Dialog, DialogLoading, Icon, useToast } from "../../components";
import { bytesToDataUrl, fileToByteArray } from "../../lib/bytes";
import { formatDate } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import type { RecordRef } from "../mounts/types";
import * as databasesService from "../databases/databasesService";
import { SessionContext } from "../session/sessionStore";
import * as mediaService from "./mediaService";
import { PhotoStorageQuestion } from "./PhotoStorageQuestion";
import type { PhotoStorageRefusal } from "./PhotoStorageQuestion";
import type { PhotoSummary } from "./types";
import { fileName, isPhotoPath } from "./filePaths";
import { useFileDrop } from "./useFileDrop";
import {
  MAX_PHOTOS_PER_RECORD,
  MAX_PHOTO_BYTES,
  fullNote,
  isLimitReached,
  isTooLarge,
  limitRefusal,
  sizeRefusals,
  tooLarge,
} from "./attachmentLimits";
import "./media.css";

export interface PhotoGalleryProps {
  /** The firearm or accessory the photos belong to (006 FR-007a). */
  owner: RecordRef;
  /** The owner's current thumbnail photo, tagged in the gallery. */
  thumbnailPhotoId: number | null;
  /** Called after photos change, since the owner's thumbnail may have. */
  onChanged: () => Promise<void>;
}

const ACCEPTED_MIME_TYPES = ["image/jpeg", "image/png"];

function failureMessage(e: unknown, fallback: string): string {
  return e instanceof CommandFailure ? e.message : fallback;
}

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** Photos for a firearm or an accessory (001 US4). The first photo added becomes the
 * thumbnail automatically (001 FR-008); the viewer lets the user pick another,
 * see the full-resolution original, or delete it. */
export function PhotoGallery({ owner, thumbnailPhotoId, onChanged }: PhotoGalleryProps) {
  const scope = useSessionScope();
  const notify = useToast();
  const [photos, setPhotos] = useState<PhotoSummary[] | null>(null);
  const [adding, setAdding] = useState(0);
  const [viewing, setViewing] = useState<number | null>(null);
  const [deleting, setDeleting] = useState<PhotoSummary | null>(null);
  useRecordFormOpen(scope, deleting != null);
  const [question, setQuestion] = useState<{
    refusal: PhotoStorageRefusal;
    answer: (saved: boolean) => void;
  } | null>(null);
  // Absent in this component's own tests.
  const session = useContext(SessionContext);
  const revision = useContext(CollectionContext)?.revision;
  const inputRef = useRef<HTMLInputElement>(null);
  // The system's file chooser gives the window no input while it is open
  // (003 research.md §15).
  useEffect(() => (inputRef.current ? pauseIdleForFileInput(inputRef.current) : undefined), []);

  async function load() {
    try {
      const list = await mediaService.listPhotos(scope, owner);
      setPhotos(list);
      setViewing((id) => (list.some((p) => p.id === id) ? id : null));
    } catch (e) {
      // A load that fails because the session ended says nothing: its page is gone.
      if (scope.ended) return;
      notify(failureMessage(e, "Photos couldn't be loaded."), "error");
      setPhotos([]);
    }
  }

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [owner.kind, owner.id, revision]);

  /** Asks how the database stores photos; `false` when canceled (040 FR-001,
   * FR-006). */
  function ask(refusal: PhotoStorageRefusal) {
    return new Promise<boolean>((resolve) =>
      setQuestion({
        refusal,
        answer: (saved) => {
          setQuestion(null);
          resolve(saved);
        },
      }),
    );
  }

  /** Adds each photo in turn, carrying on past one that fails so a bad file
   * doesn't cost the rest of a batch. A batch stops at the scope's end (008 FR-002,
   * 008 research.md §5): what was added stays added, and nothing more is sent. It
   * also stops once the record is full (001 FR-007, amended 2026-10-11): the photos
   * up to the limit stay, and the rest are named as not added. */
  async function addAll(pending: { name: string; add: () => Promise<unknown> }[]) {
    if (pending.length === 0) return;
    setAdding(pending.length);
    let added = 0;
    let failure: string | null = null;
    let full: string | null = null;
    const oversized = sizeRefusals();
    for (const [index, { name, add }] of pending.entries()) {
      if (scope.ended) break;
      try {
        try {
          await add();
        } catch (e) {
          if (!(e instanceof CommandFailure && e.code === "PHOTO_STORAGE_UNDECIDED")) throw e;
          // Nothing was stored. Asked once: the rest of the batch finds the answers saved.
          if (!(await ask(e.details as unknown as PhotoStorageRefusal)) || scope.ended) break;
          await add();
        }
        added += 1;
      } catch (e) {
        if (scope.ended) break;
        if (isLimitReached(e)) {
          const left = pending.slice(index).map((p) => p.name);
          full = limitRefusal(left, "photos", "added", e);
          break;
        }
        if (isTooLarge(e)) {
          oversized.add(name, e);
          continue;
        }
        failure ??= failureMessage(e, `${name} couldn't be added.`);
      }
    }
    setAdding(0);
    if (scope.ended) return;
    await load();
    if (added > 0) {
      await onChanged();
      notify(`Added ${plural(added, "photo", "photos")}.`);
    }
    if (full) notify(full, "error");
    for (const message of oversized.messages("photos", "added")) notify(message, "error");
    if (failure) notify(failure, "error");
  }

  async function addFiles(files: File[]) {
    const accepted = files.filter((f) => ACCEPTED_MIME_TYPES.includes(f.type));
    const rejected = files.filter((f) => !ACCEPTED_MIME_TYPES.includes(f.type));
    if (rejected.length > 0) {
      notify(
        `${rejected.map((f) => f.name).join(", ")} ${rejected.length === 1 ? "isn't a JPEG or PNG photo, so it wasn't" : "aren't JPEG or PNG photos, so they weren't"} added.`,
        "error",
      );
    }
    await addAll(
      accepted.map((file) => ({
        name: file.name,
        add: async () => {
          // Refused from its size before any of it is read (001 FR-007, amended 2026-11-04).
          if (file.size > MAX_PHOTO_BYTES) throw tooLarge("photo", MAX_PHOTO_BYTES);
          return mediaService.addPhoto(scope, owner, await fileToByteArray(file), file.name);
        },
      })),
    );
  }

  async function addPaths(paths: string[]) {
    await addAll(
      paths.map((path) => ({
        name: fileName(path),
        add: () => mediaService.addPhotoFromPath(scope, owner, path),
      })),
    );
  }

  async function setThumbnail(photo: PhotoSummary) {
    try {
      await mediaService.setThumbnailPhoto(scope, owner, photo.id);
      await onChanged();
      notify("Thumbnail updated.");
    } catch (e) {
      notify(failureMessage(e, "The thumbnail couldn't be changed."), "error");
    }
  }

  async function deletePhoto(photo: PhotoSummary) {
    try {
      await mediaService.deletePhoto(scope, photo.id, true);
      setViewing(null);
      await load();
      await onChanged();
      notify("Photo deleted.");
    } catch (e) {
      notify(failureMessage(e, "The photo couldn't be deleted."), "error");
    }
  }

  function handleInput(event: ChangeEvent<HTMLInputElement>) {
    const files = Array.from(event.target.files ?? []);
    event.target.value = "";
    void addFiles(files);
  }

  const viewIndex = photos?.findIndex((p) => p.id === viewing) ?? -1;
  const dragging = useFileDrop(isPhotoPath, (paths) => void addPaths(paths));
  const pick = () => inputRef.current?.click();
  const full = photos != null && photos.length >= MAX_PHOTOS_PER_RECORD;
  const note = fullNote(owner, MAX_PHOTOS_PER_RECORD, "photos");

  return (
    <section className="hd-panel hd-dropzone-host" aria-labelledby="photos-title">
      <header className="hd-panel__head">
        <h2 className="hd-panel__title" id="photos-title">
          Photos
          {photos && photos.length > 0 && (
            <span className="hd-panel__count hd-num">{photos.length}</span>
          )}
        </h2>
        <Button
          size="sm"
          icon="plus"
          pending={adding > 0}
          disabled={full}
          title={full ? note : undefined}
          onClick={pick}
        >
          {adding > 0 ? `Adding ${adding}…` : "Add photos"}
        </Button>
        <input
          ref={inputRef}
          type="file"
          accept={ACCEPTED_MIME_TYPES.join(",")}
          multiple
          className="hd-sr-only"
          tabIndex={-1}
          aria-label="Add photos"
          onChange={handleInput}
        />
      </header>

      {photos && photos.length === 0 && (
        <button type="button" className="hd-dropzone" onClick={pick}>
          <Icon name="image" size={24} />
          <span>
            Drop photos here, or <span className="hd-link">choose files</span>
          </span>
          <span className="hd-dropzone__hint">
            JPEG or PNG. The first photo becomes the thumbnail; until then the record uses its
            type’s drawing.
          </span>
        </button>
      )}

      {photos && photos.length > 0 && (
        <ul className="hd-photos">
          {photos.map((photo) => (
            <li key={photo.id}>
              <button
                type="button"
                className="hd-photo"
                onClick={() => setViewing(photo.id)}
                aria-label={`View ${photo.originalFilename}`}
              >
                <img src={bytesToDataUrl(photo.thumbnailBytes, "image/jpeg")} alt="" />
                {thumbnailPhotoId === photo.id && (
                  <span className="hd-photo__tag">
                    <Icon name="star" size={12} strokeWidth={2} />
                    <span>Thumbnail</span>
                  </span>
                )}
              </button>
            </li>
          ))}
        </ul>
      )}

      {photos && photos.length > 0 && !full && (
        <button type="button" className="hd-dropzone hd-dropzone--compact" onClick={pick}>
          <span>
            Drop more photos here, or <span className="hd-link">choose files</span>
          </span>
        </button>
      )}

      {full && (
        <p className="hd-dropzone hd-dropzone--compact hd-dropzone--full" role="note">
          {note}
        </p>
      )}

      {dragging && (
        <div className="hd-dropzone-overlay" aria-hidden>
          {full ? note : "Drop to add photos"}
        </div>
      )}

      {question && (
        <PhotoStorageQuestion
          refusal={question.refusal}
          onSave={async (settings) => {
            await databasesService.updatePhotoSettings(scope, settings);
            // Database settings reads its answers from the session's status.
            await session?.refreshStatus();
            question.answer(true);
          }}
          onCancel={() => question.answer(false)}
        />
      )}

      {photos && viewIndex >= 0 && (
        <PhotoViewer
          photos={photos}
          index={viewIndex}
          onIndexChange={(next) => setViewing(photos[next].id)}
          onClose={() => setViewing(null)}
          isThumbnail={thumbnailPhotoId === viewing}
          onSetThumbnail={() => setThumbnail(photos[viewIndex])}
          onDelete={() => setDeleting(photos[viewIndex])}
        />
      )}

      <ConfirmDialog
        open={deleting != null}
        onOpenChange={(open) => !open && setDeleting(null)}
        title="Delete this photo?"
        description={`${deleting?.originalFilename ?? "The photo"} will be permanently removed from this record.`}
        confirmLabel="Delete photo"
        onConfirm={() => (deleting ? deletePhoto(deleting) : undefined)}
      />
    </section>
  );
}

function PhotoViewer({
  photos,
  index,
  onIndexChange,
  onClose,
  isThumbnail,
  onSetThumbnail,
  onDelete,
}: {
  photos: PhotoSummary[];
  index: number;
  onIndexChange: (index: number) => void;
  onClose: () => void;
  isThumbnail: boolean;
  onSetThumbnail: () => void;
  onDelete: () => void;
}) {
  const scope = useSessionScope();
  const photo = photos[index];
  const [originalUrl, setOriginalUrl] = useState<string | null>(null);
  const [cantShow, setCantShow] = useState<string | null>(null);
  const [drawnUrl, setDrawnUrl] = useState<string | null>(null);
  const viewerRef = useRef<HTMLDivElement>(null);
  const [heldHeight, setHeldHeight] = useState<string | null>(null);
  const hasPrev = index > 0;
  const hasNext = index < photos.length - 1;

  useEffect(() => {
    let url: string | null = null;
    let canceled = false;
    setOriginalUrl(null);
    setCantShow(null);
    onePhotoAtATime(
      scope,
      "viewer",
      () => !canceled,
      () => mediaService.getPhotoOriginal(scope, photo.id),
    )
      .then((buffer) => {
        if (canceled || !buffer) return;
        url = URL.createObjectURL(new Blob([buffer], { type: photo.mimeType }));
        setOriginalUrl(url);
      })
      .catch((e) => {
        if (canceled) return;
        setHeldHeight(null);
        // A photo with too many pixels is said so; any other failure leaves the thumbnail on screen.
        if (isTooLarge(e)) setCantShow(e.message);
      });
    return () => {
      canceled = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [scope, photo.id, photo.mimeType]);

  // The frame keeps its height until the next original is drawn (#400).
  function show(next: number) {
    if (viewerRef.current) setHeldHeight(getComputedStyle(viewerRef.current).height);
    onIndexChange(next);
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={photo.originalFilename}
      description={`Photo ${index + 1} of ${photos.length} · added ${formatDate(photo.createdAt.slice(0, 10))}`}
      size="lg"
      footer={
        <>
          <div className="hd-viewer__nav">
            <Button
              size="sm"
              icon="chevronLeft"
              aria-label="Previous photo"
              disabled={!hasPrev}
              onClick={() => show(index - 1)}
            />
            <Button
              size="sm"
              icon="chevronRight"
              aria-label="Next photo"
              disabled={!hasNext}
              onClick={() => show(index + 1)}
            />
          </div>
          <Button variant="ghost" icon="trash" onClick={onDelete}>
            Delete photo
          </Button>
          <Button
            variant={isThumbnail ? "secondary" : "primary"}
            icon="star"
            disabled={isThumbnail}
            onClick={onSetThumbnail}
          >
            {isThumbnail ? "Current thumbnail" : "Use as thumbnail"}
          </Button>
        </>
      }
    >
      <div
        ref={viewerRef}
        className={heldHeight === null ? "hd-viewer" : "hd-viewer hd-viewer--held"}
        style={heldHeight === null ? undefined : { height: heldHeight }}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft" && hasPrev) show(index - 1);
          if (e.key === "ArrowRight" && hasNext) show(index + 1);
        }}
      >
        <DialogLoading when={!cantShow && (!originalUrl || drawnUrl !== originalUrl)} />
        {cantShow ? (
          <div className="hd-preview__state">
            <Icon name="alert" size={28} className="hd-preview__state-icon" />
            <p role="status">{cantShow}</p>
          </div>
        ) : (
          <img
            src={originalUrl ?? bytesToDataUrl(photo.thumbnailBytes, "image/jpeg")}
            alt={`Photo ${index + 1} of ${photos.length}`}
            onLoad={() => {
              setDrawnUrl(originalUrl);
              if (originalUrl) setHeldHeight(null);
            }}
            className={
              originalUrl ? "hd-viewer__image" : "hd-viewer__image hd-viewer__image--loading"
            }
          />
        )}
      </div>
    </Dialog>
  );
}
