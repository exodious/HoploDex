import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { ToastProvider } from "../../components";
import { render } from "../../test/sessionScope";
import { AccessoryRecordPage } from "../accessories/AccessoryRecordPage";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import { SelectionBar } from "../browse/SelectionBar";
import { FirearmRecordPage } from "../firearms/FirearmRecordPage";
import { DocumentList } from "../media/DocumentList";
import { PhotoGallery } from "../media/PhotoGallery";

// 042 FR-007: a confirmation that writes records is a dialog that saves records,
// so incoming changes wait while it is up.

const backend = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn(() => () => {}) }));
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: backend.invoke,
  listen: backend.listen,
  listenForFileDrops: backend.listen,
}));

const record = {
  id: 1,
  make: "Colt",
  model: "Python",
  status: "active",
  accessoryKindId: 1,
  firearmTypeId: 1,
  dispositionHistory: [],
  createdAt: "2026-01-01 00:00:00",
  updatedAt: "2026-01-01 00:00:00",
  mountedOn: null,
  mount: { chain: [], mounted: [] },
};

const answers: Record<string, unknown> = {
  get_firearm: record,
  get_accessory: record,
  list_photos: [
    {
      id: 1,
      originalFilename: "left.jpg",
      mimeType: "image/jpeg",
      thumbnailBytes: [1],
      createdAt: "2026-01-01 00:00:00",
    },
  ],
  get_photo_original: new ArrayBuffer(1),
  list_documents: [
    { id: 1, originalFilename: "receipt.pdf", createdAt: "2026-01-01 00:00:00", byteSize: 1 },
  ],
  list_document_types: [],
};

const collection = {
  firearms: [],
  firearmsById: new Map(),
  accessories: [],
  accessoriesById: new Map(),
  policies: [],
  policiesById: new Map(),
  locations: [],
  summary: null,
  actionTypes: { actions: [], allowedByFirearmType: {} },
  firearmTypes: { types: [] },
  accessoryKinds: { kinds: [] },
  registrationClasses: { classes: [] },
  refresh: vi.fn(),
} as unknown as CollectionState;

const navigation: Navigation = {
  route: { page: "accessory", id: 1, from: "accessories" },
  navigate: () => {},
  open: () => {},
  back: { label: "Back", go: () => {} },
  openDialog: () => {},
};

const reports = () =>
  backend.invoke.mock.calls
    .filter(([command]) => command === "set_record_form_open")
    .map(([, args]) => (args as { open: boolean }).open);

const owner = { kind: "firearm", id: 1 } as const;
const rifle = { kind: "firearm", id: 1 } as const;

beforeEach(() => {
  backend.invoke.mockReset();
  backend.invoke.mockImplementation(async (command: string) => answers[command]);
  URL.createObjectURL = () => "blob:x";
  URL.revokeObjectURL = () => {};
});

const confirmations: [string, ReactElement, string[]][] = [
  [
    "Mark verified",
    <SelectionBar
      selection={
        {
          selected: new Set(["firearm:1"]),
          toggle: () => {},
          selectAll: () => {},
          clear: () => {},
        } as never
      }
      listed={[rifle]}
      isDisposed={() => false}
      onChanged={async () => {}}
    />,
    ["Mark verified"],
  ],
  ["a firearm's delete", <FirearmRecordPage id={1} />, ["Delete"]],
  ["an accessory's delete", <AccessoryRecordPage id={1} />, ["Delete"]],
  [
    "a photo's delete",
    <PhotoGallery owner={owner} thumbnailPhotoId={null} onChanged={async () => {}} />,
    ["View left.jpg", "Delete photo"],
  ],
  ["a document's delete", <DocumentList owner={owner} />, ["Delete receipt.pdf"]],
];

describe("042 US2 - record-writing confirmations hold incoming changes (042 FR-007)", () => {
  it.each(confirmations)("%s reports open only while asked", async (_, ui, presses) => {
    const user = userEvent.setup();
    render(
      <ToastProvider>
        <CollectionContext.Provider value={collection}>
          <NavigationContext.Provider value={navigation}>{ui}</NavigationContext.Provider>
        </CollectionContext.Provider>
      </ToastProvider>,
    );
    for (const name of presses) {
      // The record page draws the media panels too, whose buttons are named more fully.
      const [button] = await screen.findAllByRole("button", { name });
      await act(() => user.click(button!));
    }
    const dialog = await screen.findByRole("alertdialog");
    await waitFor(() => expect(reports()).toEqual([true]));

    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(reports()).toEqual([true, false]));
  });
});
