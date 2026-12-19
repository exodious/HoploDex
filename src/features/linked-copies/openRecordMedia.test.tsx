import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ToastProvider } from "../../components";
import { render } from "../../test/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { DocumentList } from "../media/DocumentList";
import { PhotoGallery } from "../media/PhotoGallery";

// 042 US2-2: an open record's photos and documents follow applied changes. The
// collection's revision is what moves when `collection:changed` is heard.

const backend = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn(() => () => {}) }));
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: backend.invoke,
  listen: backend.listen,
  listenForFileDrops: backend.listen,
}));

const photo = (id: number, originalFilename: string) => ({
  id,
  originalFilename,
  mimeType: "image/jpeg",
  thumbnailBytes: [1],
  createdAt: "2026-01-01 00:00:00",
});
const owner = { kind: "firearm", id: 1 } as const;
let photos = [photo(1, "left.jpg"), photo(2, "right.jpg")];
let documents = [
  { id: 1, originalFilename: "receipt.pdf", createdAt: "2026-01-01 00:00:00", byteSize: 1 },
];

beforeEach(() => {
  backend.invoke.mockImplementation(async (command: string) => {
    if (command === "list_photos") return photos;
    if (command === "list_documents") return documents;
    if (command === "get_photo_original") return new ArrayBuffer(1);
    return [];
  });
  URL.createObjectURL = () => "blob:x";
  URL.revokeObjectURL = () => {};
});

const page = (revision: number) => (
  <ToastProvider>
    <CollectionContext.Provider value={{ revision } as CollectionState}>
      <PhotoGallery owner={owner} thumbnailPhotoId={null} onChanged={async () => {}} />
      <DocumentList owner={owner} />
    </CollectionContext.Provider>
  </ToastProvider>
);

describe("042 US2 - an open record shows applied photos and documents (042 FR-003)", () => {
  it("reloads both, and the viewer stays on its photo", async () => {
    const user = userEvent.setup();
    const { rerender } = render(page(1));
    await user.click(await screen.findByRole("button", { name: "View right.jpg" }));

    photos = [photo(2, "right.jpg"), photo(3, "added.jpg")];
    documents = [{ ...documents[0], id: 2, originalFilename: "added.pdf" }];
    rerender(page(2));

    expect(
      await screen.findByRole("button", { name: "Delete added.pdf", hidden: true }),
    ).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Delete receipt.pdf", hidden: true })).toBeNull();
    expect(
      await screen.findByRole("button", { name: "View added.jpg", hidden: true }),
    ).toBeTruthy();
    expect(screen.getByRole("dialog", { name: "right.jpg" })).toBeTruthy();
  });
});
