import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import type { FileDropEvent } from "../../services/tauriClient";
import { SessionScopeContext, createSessionScope } from "../session/sessionScope";
import { PhotoGallery } from "./PhotoGallery";
import type { PhotoSummary } from "./types";

// 040 US1: the first photo added to a database asks how it should store photos.
// The backend refuses the add until both answers are saved; the page asks,
// saves and sends the add again. Pinned at the IPC boundary.

const backend = vi.hoisted(() => {
  const drops = new Set<(event: FileDropEvent) => void>();
  return {
    invoke: vi.fn(),
    listenForFileDrops: vi.fn((handler: (event: FileDropEvent) => void) => {
      drops.add(handler);
      return () => drops.delete(handler);
    }),
    drop(paths: string[]) {
      drops.forEach((handler) => handler({ type: "drop", paths }));
    },
    reset() {
      drops.clear();
    },
  };
});
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: backend.invoke,
  listenForFileDrops: backend.listenForFileDrops,
}));

const owner = { kind: "firearm", id: 1 } as const;

const TITLE = "How should this database store photos?";
const EVERY = "This applies to every photo you add from now on.";
const UNCHANGED = "Photos already in this database are not changed.";

interface Answers {
  size: "full" | "smaller" | null;
  details: "keep" | "removeLocation" | "remove" | null;
  hasPhotos: boolean;
}

const UNANSWERED: Answers = { size: null, details: null, hasPhotos: false };

function photo(id: number): PhotoSummary {
  return {
    id,
    owner,
    originalFilename: `${id}.jpg`,
    mimeType: "image/jpeg",
    thumbnailBytes: [1, 2, 3],
    sortOrder: id,
    createdAt: "2026-03-14 09:30:00",
  };
}

function calls(command: string) {
  return backend.invoke.mock.calls.filter(([name]) => name === command);
}

/** A backend that refuses every add until the answers are saved. */
function undecidedBackend(answers: Answers = UNANSWERED) {
  let saved = false;
  let added = 0;
  backend.invoke.mockImplementation(async (command: string) => {
    if (command === "list_photos") return [];
    if (command === "update_photo_settings") {
      saved = true;
      return {};
    }
    if (command === "add_photo" || command === "add_photo_from_path") {
      if (!saved) {
        throw new CommandFailure({
          code: "PHOTO_STORAGE_UNDECIDED",
          message: "How this database stores photos hasn't been chosen.",
          details: { ...answers },
        });
      }
      return photo(++added);
    }
    throw new Error(`unexpected command ${command}`);
  });
}

async function renderGallery() {
  render(
    <ToastProvider>
      <SessionScopeContext.Provider value={createSessionScope(1)}>
        <PhotoGallery owner={owner} thumbnailPhotoId={null} onChanged={vi.fn()} />
      </SessionScopeContext.Provider>
    </ToastProvider>,
  );
  await waitFor(() => expect(calls("list_photos")).toHaveLength(1));
}

const dropThree = () => act(() => backend.drop(["/p/one.jpg", "/p/two.jpg", "/p/three.jpg"]));
const radio = (name: RegExp) => screen.getByRole("radio", { name });
const addButton = () => screen.getByRole("button", { name: "Add photo" });
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 30))));

beforeEach(() => {
  backend.reset();
  backend.invoke.mockReset();
});

describe("PhotoGallery: how the database stores photos (040 US1)", () => {
  // 040 US1-1, US1-2, FR-002 to FR-004.
  it("asks once for a batch, saves both answers, then adds every photo", async () => {
    const user = userEvent.setup();
    undecidedBackend();
    await renderGallery();

    dropThree();
    expect(await screen.findByRole("dialog", { name: TITLE })).toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Photo size" })).toBeInTheDocument();
    expect(
      screen.getByRole("radiogroup", { name: "Details saved inside photos" }),
    ).toBeInTheDocument();
    // Nothing is preselected, and both must be answered.
    for (const choice of screen.getAllByRole("radio")) expect(choice).not.toBeChecked();
    expect(addButton()).toBeDisabled();
    await user.click(radio(/^Smaller copies/));
    expect(addButton()).toBeDisabled();
    await user.click(radio(/^Remove location only/));
    expect(calls("update_photo_settings")).toHaveLength(0);
    await user.click(addButton());

    expect(await screen.findByText("Added 3 photos.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: TITLE })).not.toBeInTheDocument();
    expect(calls("update_photo_settings")).toHaveLength(1);
    expect(calls("update_photo_settings")[0][1]).toEqual({
      size: "smaller",
      details: "removeLocation",
    });
    expect(calls("add_photo_from_path").map(([, args]) => (args as { path: string }).path)).toEqual(
      ["/p/one.jpg", "/p/one.jpg", "/p/two.jpg", "/p/three.jpg"],
    );
  });

  // 040 US1-1, FR-001.
  it("asks for a photo chosen with the file chooser too", async () => {
    const user = userEvent.setup();
    undecidedBackend();
    await renderGallery();

    await user.upload(
      screen.getByLabelText("Add photos", { selector: "input" }),
      new File(["jpeg"], "chosen.jpg", { type: "image/jpeg" }),
    );
    await screen.findByRole("dialog", { name: TITLE });
    await user.click(radio(/^Full size/));
    await user.click(radio(/^Keep all/));
    await user.click(addButton());

    expect(await screen.findByText("Added 1 photo.")).toBeInTheDocument();
    expect(calls("add_photo")).toHaveLength(2);
  });

  // 040 US1-3, FR-006.
  it("adds nothing and saves nothing when canceled", async () => {
    const user = userEvent.setup();
    undecidedBackend();
    await renderGallery();

    dropThree();
    await screen.findByRole("dialog", { name: TITLE });
    await user.click(radio(/^Full size/));
    await user.click(radio(/^Remove all/));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await settle();

    expect(screen.queryByRole("dialog", { name: TITLE })).not.toBeInTheDocument();
    expect(calls("update_photo_settings")).toHaveLength(0);
    expect(calls("add_photo_from_path")).toHaveLength(1);
    expect(screen.queryByText(/Added \d/)).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  // 040 FR-005.
  it("doesn't speak of existing photos when the database has none", async () => {
    undecidedBackend();
    await renderGallery();

    dropThree();
    const dialog = await screen.findByRole("dialog", { name: TITLE });

    expect(dialog).toHaveTextContent(EVERY);
    expect(dialog).not.toHaveTextContent(UNCHANGED);
  });

  // 040 US1-4, FR-005.
  it("says existing photos are not changed when the database has some", async () => {
    undecidedBackend({ ...UNANSWERED, hasPhotos: true });
    await renderGallery();

    dropThree();
    const dialog = await screen.findByRole("dialog", { name: TITLE });

    expect(dialog).toHaveTextContent(EVERY);
    expect(dialog).toHaveTextContent(UNCHANGED);
  });

  // 040 US5-2, FR-007.
  it("preselects the one question already answered", async () => {
    const user = userEvent.setup();
    undecidedBackend({ size: null, details: "keep", hasPhotos: false });
    await renderGallery();

    dropThree();
    await screen.findByRole("dialog", { name: TITLE });
    expect(radio(/^Keep all/)).toBeChecked();
    expect(addButton()).toBeDisabled();
    await user.click(radio(/^Full size/));
    await user.click(addButton());

    expect(await screen.findByText("Added 3 photos.")).toBeInTheDocument();
    expect(calls("update_photo_settings")[0][1]).toEqual({ size: "full", details: "keep" });
  });
});
