import { act, screen, waitFor, within } from "@testing-library/react";
import { render } from "../../test/sessionScope";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, afterAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../../components";
import { formatDate } from "../../lib/dates";
import type { FileDropEvent } from "../../services/tauriClient";
import { DocumentList } from "./DocumentList";
import { chooseDocumentOpening, loadDocumentOpening, useDocumentOpening } from "./documentOpening";
import { SessionScopeContext, createSessionScope } from "../session/sessionScope";
import type { SessionScope } from "../session/sessionScope";
import type { DocumentSummary, DocumentType, PreviewInfo } from "./types";

// 007 contracts/ui-document-preview.md §1 and §2,
// 007 T041 (007 US1). The list is `<DocumentList owner />` and hosts
// the viewer over the record. The backend is pinned at the IPC boundary
// (`invoke`, `listen`) with the command names of 007 contracts/tauri-commands.md.
// The 007 US2 part (007 T084) adds the picker's `accept`, drops (`listenForFileDrops`,
// routed by 007 contracts/ui-document-preview.md §6), "Open in another app…" and its
// results; toasts are read through a ToastProvider around the list. The 007 US3 part
// (007 T097) adds the name following this computer's setting, held in the store of
// documentOpening.ts: `loadDocumentOpening()` reads it with
// `get_document_opening`, `chooseDocumentOpening(value)` sends
// `set_document_opening` `{ value }` and resolves with `changed`, and
// `useDocumentOpening()` is the value a component follows.

const backend = vi.hoisted(() => {
  const handlers = new Map<string, Set<(payload: unknown) => void>>();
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
    listen: vi.fn((event: string, handler: (payload: unknown) => void) => {
      if (!handlers.has(event)) handlers.set(event, new Set());
      handlers.get(event)!.add(handler);
      return () => handlers.get(event)?.delete(handler);
    }),
    emit(event: string, payload: unknown) {
      handlers.get(event)?.forEach((handler) => handler(payload));
    },
    reset() {
      handlers.clear();
      drops.clear();
    },
  };
});
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: backend.invoke,
  listen: backend.listen,
  listenForFileDrops: backend.listenForFileDrops,
}));

import { CommandFailure } from "../../services/tauriClient";

// The label of the PDF type is made up, to show the list takes it from
// list_document_types and not from a table of its own.
const types: DocumentType[] = [
  {
    label: "Portable document",
    extensions: ["pdf"],
    mimeType: "application/pdf",
    previewKind: "pdf",
  },
  { label: "TIFF", extensions: ["tif", "tiff"], mimeType: "image/tiff", previewKind: "tiff" },
  { label: "Plain text", extensions: ["txt"], mimeType: "text/plain", previewKind: "text" },
  {
    label: "Word",
    extensions: ["docx"],
    mimeType: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    previewKind: null,
  },
];

function doc(
  id: number,
  originalFilename: string,
  mimeType: string,
  previewKind: DocumentSummary["previewKind"],
  extra: Partial<DocumentSummary> = {},
): DocumentSummary {
  return {
    id,
    owner: { kind: "firearm", id: 1 },
    originalFilename,
    mimeType,
    createdAt: "2026-03-14 09:30:00",
    previewKind,
    previewAvailable: true,
    openable: true,
    ...extra,
  };
}

const ADDED = formatDate("2026-03-14");
const receipt = () => doc(1, "Purchase receipt.pdf", "application/pdf", "pdf");
const scan = () => doc(2, "Appraisal scan.tif", "image/tiff", "tiff");
const notes = () => doc(3, "Notes.txt", "text/plain", "text");
const billDocx = () => doc(4, "Bill of sale.docx", types[3].mimeType, null);
const oldScan = () => doc(5, "Old scan.jpg", "image/jpeg", null, { openable: false });

let docs: DocumentSummary[];

/** What `get_document_opening` answers, and what `set_document_opening` sets. */
let opening: "preview" | "external";
/** What `set_document_opening` answers with `changed`, for a test to change
 * (false: the user cancelled the native dialog). */
let settingChanges: boolean;

function calls(command: string): Record<string, unknown>[] {
  return backend.invoke.mock.calls
    .filter(([name]) => name === command)
    .map(([, args]) => args as Record<string, unknown>);
}

function previewOf(document: DocumentSummary): PreviewInfo {
  const base = { previewId: 100 + document.id, documentId: document.id };
  if (document.previewKind === "pdf") return { ...base, kind: "pdf" };
  if (document.previewKind === "tiff") {
    return { ...base, kind: "tiff", pages: [{ width: 612, height: 792 }] };
  }
  return { ...base, kind: "text", text: `Contents of ${document.originalFilename}` };
}

beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "clientWidth", {
    configurable: true,
    get: () => 1000,
  });
  Object.defineProperty(HTMLElement.prototype, "clientHeight", {
    configurable: true,
    get: () => 800,
  });
});
afterAll(() => {
  Reflect.deleteProperty(HTMLElement.prototype, "clientWidth");
  Reflect.deleteProperty(HTMLElement.prototype, "clientHeight");
});

beforeEach(async () => {
  backend.reset();
  docs = [receipt(), scan(), notes(), billDocx(), oldScan()];
  openAnswer = () => ({ opened: true });
  opening = "preview";
  settingChanges = true;
  backend.invoke.mockReset().mockImplementation(async (command: string, args = {}) => {
    switch (command) {
      case "get_document_opening":
        return opening;
      case "set_document_opening":
        if (settingChanges) opening = args.value as typeof opening;
        return { changed: settingChanges };
      case "list_documents":
        return docs.map((d) => ({ ...d }));
      case "list_document_types":
        return types;
      case "open_preview": {
        const document = docs.find((d) => d.id === args.documentId)!;
        if (document.previewKind === null) {
          throw new CommandFailure({ code: "PREVIEW_UNSUPPORTED", message: "Not previewed." });
        }
        return previewOf(document);
      }
      case "open_document":
        return openAnswer(args);
      case "delete_document":
        docs = docs.filter((d) => d.id !== args.id);
        return { deleted: true };
      case "render_preview_page":
        return new ArrayBuffer(8);
      case "add_document":
        return doc(9, args.originalFilename as string, "application/pdf", "pdf");
      case "add_document_from_path":
        return doc(9, (args.path as string).split("/").pop()!, "application/pdf", "pdf");
      case "close_preview":
      case "set_preview_bounds":
      case "focus_preview":
        return null;
    }
    throw new Error(`unexpected command ${command}`);
  });
  // The store is shared by the whole module: every test starts from "preview".
  await loadDocumentOpening();
  URL.createObjectURL = vi.fn(() => "blob:test/1");
  URL.revokeObjectURL = vi.fn();
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(
    () =>
      ({
        x: 0,
        y: 0,
        left: 0,
        top: 0,
        right: 1000,
        bottom: 800,
        width: 1000,
        height: 800,
        toJSON: () => ({}),
      }) as DOMRect,
  );
});
afterEach(() => vi.restoreAllMocks());

async function renderList() {
  const user = userEvent.setup();
  render(
    <ToastProvider>
      <DocumentList owner={{ kind: "firearm", id: 1 }} />
    </ToastProvider>,
  );
  await screen.findByRole("button", { name: "Purchase receipt.pdf" });
  return user;
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** What the backend answers `open_document` with, for a test to change. */
let openAnswer: (args: Record<string, unknown>) => unknown;

/** The list item for the document named `name`. */
const row = (name: string) => screen.getByRole("button", { name }).closest("li") as HTMLElement;

/** The list item for `name`, whether its name is a button or plain text. */
const rowOf = (name: string) =>
  screen.getByText(name, { selector: ".hd-doc__name" }).closest("li") as HTMLElement;

/** A row's "More actions for {name}" button (017 FR-001). */
const moreActions = (name: string) =>
  screen.getByRole("button", { name: `More actions for ${name}` });

/** The open menu's item whose label is `label` (an item's text is its label, then its note). */
const menuItem = (label: string) => {
  const item = screen.getAllByRole("menuitem").find((m) => m.textContent?.startsWith(label));
  if (!item) throw new Error(`no menu item "${label}"`);
  return item;
};

/** Opens the row's "More actions" menu. */
async function openRowMenu(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(moreActions(name));
  return screen.findByRole("menu");
}

/** Chooses `label` from the row's "More actions" menu. */
async function chooseFromRow(
  user: ReturnType<typeof userEvent.setup>,
  name: string,
  label: string,
) {
  await openRowMenu(user, name);
  await user.click(menuItem(label));
}

/** The open menu's items: each label with its note, and whether it can be used. */
const menuItems = () =>
  screen.getAllByRole("menuitem").map((item) => ({
    text: item.textContent,
    usable: item.getAttribute("aria-disabled") !== "true",
  }));

describe("DocumentList: kind labels and the meta line (007 contracts/ui-document-preview.md §1)", () => {
  it("takes the kind label from list_document_types, and a pre-007 row's from its extension", async () => {
    await renderList();

    expect(row("Purchase receipt.pdf")).toHaveTextContent(`Portable document · added ${ADDED}`);
    expect(row("Appraisal scan.tif")).toHaveTextContent(`TIFF · added ${ADDED}`);
    expect(row("Old scan.jpg")).toHaveTextContent(`JPG · added ${ADDED}`);
  });

  it("says a document with no preview opens in another app", async () => {
    await renderList();

    expect(row("Bill of sale.docx")).toHaveTextContent(
      `Word · added ${ADDED} · opens in another app`,
    );
    expect(row("Purchase receipt.pdf")).not.toHaveTextContent("opens in another app");
  });

  it("says a PDF can't be previewed on this computer while PDF preview is off", async () => {
    docs = [{ ...receipt(), previewAvailable: false }, scan()];
    await renderList();

    expect(row("Purchase receipt.pdf")).toHaveTextContent(
      `Portable document · added ${ADDED} · can't be previewed on this computer`,
    );
    expect(row("Appraisal scan.tif")).not.toHaveTextContent("can't be previewed");
  });

  it("says a row that isn't a document type can't be opened, and not that it opens elsewhere", async () => {
    await renderList();

    const meta = row("Old scan.jpg");
    expect(meta).toHaveTextContent("· can't be opened: not a document type");
    expect(meta).not.toHaveTextContent("opens in another app");
  });
});

describe("DocumentList: the row's menu and the name (017 contracts/ui-document-opening.md §1)", () => {
  const PDF_OFF = "PDFs can't be previewed on this computer.";
  const NOT_OPENABLE = "This can't be opened: it is not a document type.";

  /** Renders the list with this computer's setting loaded as `value`. */
  async function renderListWith(value: "preview" | "external") {
    opening = value;
    await loadDocumentOpening();
    return renderList();
  }

  // 017 US1-1 to US1-6, 017 FR-001, 017 SC-001
  it.each(["preview", "external"] as const)(
    "with '%s', every row has exactly its name, More actions and Delete",
    async (value) => {
      docs = [
        ...docs,
        { ...receipt(), id: 6, originalFilename: "Off.pdf", previewAvailable: false },
      ];
      await renderListWith(value);

      for (const d of docs) {
        const name = d.originalFilename;
        const controls = within(rowOf(name))
          .getAllByRole("button")
          .map((b) => b.getAttribute("aria-label") ?? b.textContent?.trim());
        // With "Open in another app", a row that can't be opened shows its name as text.
        const nameButton = value === "external" && !d.openable ? [] : [name];
        expect(controls).toEqual([...nameButton, `More actions for ${name}`, `Delete ${name}`]);
        expect(moreActions(name)).toHaveClass("hd-button--ghost");
        expect(moreActions(name)).toHaveAttribute("aria-haspopup", "menu");
      }
      expect(screen.queryByRole("button", { name: "Preview" })).not.toBeInTheDocument();
      expect(
        screen.queryByRole("button", { name: "Open in another app…" }),
      ).not.toBeInTheDocument();
    },
  );

  // 017 FR-001, FR-003, US1-5, US1-6
  it.each(["preview", "external"] as const)(
    "with '%s', the menu lists Preview for a previewable kind, then Open in another app…, with each unavailable one's reason",
    async (value) => {
      docs = [
        ...docs,
        { ...receipt(), id: 6, originalFilename: "Off.pdf", previewAvailable: false },
      ];
      const user = await renderListWith(value);
      const expected: Record<string, { text: string; usable: boolean }[]> = {
        "Purchase receipt.pdf": [
          { text: "Preview", usable: true },
          { text: "Open in another app…", usable: true },
        ],
        "Appraisal scan.tif": [
          { text: "Preview", usable: true },
          { text: "Open in another app…", usable: true },
        ],
        "Notes.txt": [
          { text: "Preview", usable: true },
          { text: "Open in another app…", usable: true },
        ],
        "Bill of sale.docx": [{ text: "Open in another app…", usable: true }],
        "Old scan.jpg": [{ text: `Open in another app…${NOT_OPENABLE}`, usable: false }],
        "Off.pdf": [
          { text: `Preview${PDF_OFF}`, usable: false },
          { text: "Open in another app…", usable: true },
        ],
      };

      for (const [name, items] of Object.entries(expected)) {
        await openRowMenu(user, name);
        expect(menuItems(), name).toEqual(items);
        await user.keyboard("{Escape}");
        await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
      }
    },
  );

  it("keeps the meta line beside the menu (017 FR-004)", async () => {
    await renderList();

    expect(row("Bill of sale.docx")).toHaveTextContent("· opens in another app");
    expect(row("Old scan.jpg")).toHaveTextContent("· can't be opened: not a document type");
  });

  it("does nothing when Preview is chosen while PDF preview is off (017 US1-5)", async () => {
    docs = [{ ...receipt(), previewAvailable: false }];
    const user = await renderList();

    await chooseFromRow(user, "Purchase receipt.pdf", "Preview");

    expect(calls("open_preview")).toEqual([]);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  // 007 US3-1, 017 US1-1
  it("titles the name for what it does, and opens the viewer on it", async () => {
    const user = await renderList();
    const name = screen.getByRole("button", { name: "Purchase receipt.pdf" });
    expect(name).toHaveAttribute("title", "Preview Purchase receipt.pdf");

    await user.click(name);

    const dialog = await screen.findByRole("dialog", { name: "Purchase receipt.pdf" });
    expect(calls("open_preview")).toEqual([{ documentId: 1 }]);
    expect(dialog).toHaveAccessibleDescription(/Document 1 of 5/);
  });

  // 017 FR-002
  it("opens the viewer from the menu's Preview too, on the document it belongs to", async () => {
    const user = await renderList();

    await chooseFromRow(user, "Notes.txt", "Preview");

    const dialog = await screen.findByRole("dialog", { name: "Notes.txt" });
    expect(dialog).toHaveAccessibleDescription(/Document 3 of 5/);
    expect(await screen.findByText("Contents of Notes.txt")).toBeInTheDocument();
    expect(calls("open_document")).toEqual([]);
  });

  // 017 US1-7, 017 FR-005
  it("works by keyboard: Tab reaches the name, More actions and Delete; the menu opens on its first usable item", async () => {
    docs = [{ ...receipt(), previewAvailable: false }, notes()];
    const user = await renderList();
    screen.getByRole("button", { name: "Purchase receipt.pdf" }).focus();

    await user.tab();
    expect(moreActions("Purchase receipt.pdf")).toHaveFocus();
    await user.tab();
    expect(screen.getByRole("button", { name: "Delete Purchase receipt.pdf" })).toHaveFocus();

    await user.tab({ shift: true });
    await user.keyboard("{Enter}");
    await screen.findByRole("menu");
    // "Preview" can't be used while PDF preview is off, so it is skipped.
    await waitFor(() => expect(menuItem("Open in another app…")).toHaveFocus());
    await user.keyboard("{ArrowDown}");
    expect(menuItem("Open in another app…")).toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    expect(moreActions("Purchase receipt.pdf")).toHaveFocus();
    expect(calls("open_document")).toEqual([]);
  });

  // 017 FR-005
  it.each(["{Enter}", " ", "{ArrowDown}"])(
    "opens the menu with %s, moves with the arrows and chooses with Enter",
    async (key) => {
      const answer = deferred<{ opened: boolean }>();
      openAnswer = () => answer.promise;
      const user = await renderList();
      moreActions("Notes.txt").focus();

      await user.keyboard(key);
      await screen.findByRole("menu");
      await waitFor(() => expect(menuItem("Preview")).toHaveFocus());
      await user.keyboard("{ArrowDown}");
      expect(menuItem("Open in another app…")).toHaveFocus();
      await user.keyboard("{Enter}");

      await waitFor(() => expect(calls("open_document")).toEqual([{ id: 3 }]));
      expect(calls("open_preview")).toEqual([]);
      await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());

      // 017 contracts/ui-document-opening.md §1: focus is on the menu's button once it's done.
      await act(async () => answer.resolve({ opened: true }));
      await waitFor(() => expect(moreActions("Notes.txt")).toHaveFocus());
    },
  );

  // 017 contracts/ui-document-opening.md §1 ("After Preview")
  it("gives focus back to the row's More actions button when the viewer opened from it closes", async () => {
    const user = await renderList();

    await chooseFromRow(user, "Notes.txt", "Preview");
    await screen.findByRole("dialog", { name: "Notes.txt" });
    await user.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(moreActions("Notes.txt")).toHaveFocus());
  });

  it("opens the viewer on a document that can't be previewed, on the matching state", async () => {
    const user = await renderList();

    await user.click(screen.getByRole("button", { name: "Bill of sale.docx" }));

    await screen.findByRole("dialog", { name: "Bill of sale.docx" });
    await waitFor(() =>
      expect(screen.getAllByRole("status").map((el) => el.textContent)).toContain(
        "Bill of sale.docx can't be previewed here. Word documents open in another app.",
      ),
    );
  });
});

describe("DocumentList: after the PDF preview ends (007 contracts/tauri-commands.md events)", () => {
  async function openReceipt() {
    const user = await renderList();
    await user.click(screen.getByRole("button", { name: "Purchase receipt.pdf" }));
    await screen.findByRole("region", { name: "Purchase receipt.pdf, PDF" });
    return user;
  }

  it.each(["copyCaught", "noViewer"] as const)(
    "reloads the list on preview:pdf-ended %s, so PDFs show as not previewable",
    async (reason) => {
      await openReceipt();
      expect(calls("list_documents")).toHaveLength(1);
      docs = docs.map((d) => (d.previewKind === "pdf" ? { ...d, previewAvailable: false } : d));

      act(() => backend.emit("preview:pdf-ended", { previewId: 101, reason }));

      await waitFor(() => expect(calls("list_documents")).toHaveLength(2));
    },
  );

  it("doesn't reload for a PDF that merely failed", async () => {
    await openReceipt();

    act(() => backend.emit("preview:pdf-ended", { previewId: 101, reason: "failed" }));
    await act(async () => {});

    expect(calls("list_documents")).toHaveLength(1);
  });
});

describe("DocumentList: deleting from the viewer (007 contracts/ui-document-preview.md §2 Footer)", () => {
  async function deleteFromViewer(name: string) {
    const user = await renderList();
    await user.click(screen.getByRole("button", { name }));
    await screen.findByRole("dialog", { name });
    await user.click(
      within(screen.getByRole("dialog", { name })).getByRole("button", { name: "Delete document" }),
    );
    const confirm = await screen.findByRole("alertdialog", { name: "Delete this document?" });
    await user.click(within(confirm).getByRole("button", { name: "Delete document" }));
    return user;
  }

  it("moves to the next document after deleting one in the middle", async () => {
    await deleteFromViewer("Appraisal scan.tif");

    expect(calls("delete_document")).toEqual([{ id: 2, confirmed: true }]);
    expect(await screen.findByRole("dialog", { name: "Notes.txt" })).toHaveAccessibleDescription(
      /Document 2 of 4/,
    );
  });

  it("moves to the previous document after deleting the last", async () => {
    docs = [receipt(), scan(), notes()];
    await deleteFromViewer("Notes.txt");

    expect(calls("delete_document")).toEqual([{ id: 3, confirmed: true }]);
    expect(await screen.findByRole("dialog", { name: "Appraisal scan.tif" })).toBeInTheDocument();
  });

  it("closes the viewer after deleting the only document", async () => {
    docs = [receipt()];
    await deleteFromViewer("Purchase receipt.pdf");

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(calls("delete_document")).toEqual([{ id: 1, confirmed: true }]);
  });
});

describe("DocumentList: the viewer's messages while a PDF is shown (007 contracts/ui-document-preview.md §2, 007 T149)", () => {
  async function deleteFromViewer(name: string) {
    const user = await renderList();
    await user.click(screen.getByRole("button", { name }));
    await screen.findByRole("dialog", { name });
    await user.click(
      within(screen.getByRole("dialog", { name })).getByRole("button", { name: "Delete document" }),
    );
    const confirm = await screen.findByRole("alertdialog", { name: "Delete this document?" });
    await user.click(within(confirm).getByRole("button", { name: "Delete document" }));
  }

  it("says 'Deleted …' in the footer, not a toast, when the viewer moves on to a PDF", async () => {
    docs = [scan(), receipt(), notes()];
    await deleteFromViewer("Appraisal scan.tif");

    const dialog = await screen.findByRole("dialog", { name: "Purchase receipt.pdf" });
    expect(await within(dialog).findByText("Deleted Appraisal scan.tif.")).toHaveAttribute(
      "role",
      "status",
    );
    await act(async () => {});
    expect(noToasts()).toBeNull();
  });

  it("toasts 'Deleted …' when the viewer moves on to something that isn't a PDF", async () => {
    await deleteFromViewer("Appraisal scan.tif");

    await screen.findByRole("dialog", { name: "Notes.txt" });
    expect(await toastWith("Deleted Appraisal scan.tif.")).toBeInTheDocument();
  });

  it("toasts 'Deleted …' when the viewer closes", async () => {
    docs = [receipt()];
    await deleteFromViewer("Purchase receipt.pdf");

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await toastWith("Deleted Purchase receipt.pdf.")).toBeInTheDocument();
  });

  it("puts a failed deletion in the footer, as an error, while the PDF is shown", async () => {
    const answer = backend.invoke.getMockImplementation()!;
    backend.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === "delete_document") {
        throw new CommandFailure({ code: "INTERNAL_ERROR", message: "The disk is full." });
      }
      return answer(command, args);
    });
    await deleteFromViewer("Purchase receipt.pdf");

    const dialog = await screen.findByRole("dialog", { name: "Purchase receipt.pdf" });
    const status = await within(dialog).findByText("The disk is full.");
    expect(status).toHaveClass("hd-preview__footer-status--error");
    await act(async () => {});
    expect(noToasts()).toBeNull();
  });

  it("toasts a failed deletion when the viewer shows something that isn't a PDF", async () => {
    const answer = backend.invoke.getMockImplementation()!;
    backend.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === "delete_document") {
        throw new CommandFailure({ code: "INTERNAL_ERROR", message: "The disk is full." });
      }
      return answer(command, args);
    });
    await deleteFromViewer("Notes.txt");

    expect(await toastWith("The disk is full.")).toHaveClass("hd-toast--error");
  });

  it("drops the footer's message when the user moves to another document", async () => {
    docs = [scan(), receipt(), notes()];
    const user = await renderList();
    await user.click(screen.getByRole("button", { name: "Appraisal scan.tif" }));
    const first = await screen.findByRole("dialog", { name: "Appraisal scan.tif" });
    await user.click(within(first).getByRole("button", { name: "Delete document" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Delete this document?" });
    await user.click(within(confirm).getByRole("button", { name: "Delete document" }));
    const dialog = await screen.findByRole("dialog", { name: "Purchase receipt.pdf" });
    await within(dialog).findByText("Deleted Appraisal scan.tif.");

    await user.click(within(dialog).getByRole("button", { name: "Next document" }));

    await screen.findByRole("dialog", { name: "Notes.txt" });
    expect(screen.queryByText("Deleted Appraisal scan.tif.")).not.toBeInTheDocument();
  });
});

// --- 007 US2 (007 T084) -------------------------------------------------------

const REFUSED =
  "wasn't attached. Documents can be PDF, TIFF, text, CSV, RTF, Word, spreadsheet or OpenDocument files.";

/** The toast showing `text`, or fails. */
async function toastWith(text: string | RegExp): Promise<HTMLElement> {
  return (await screen.findByText(text)).closest(".hd-toast") as HTMLElement;
}

const noToasts = () => document.querySelector(".hd-toast");

/** The list with its document types loaded, which routing a drop and the
 * picker's `accept` depend on. */
async function renderListWithTypes() {
  const user = await renderList();
  await waitFor(() => expect(calls("list_document_types").length).toBeGreaterThan(0));
  await act(async () => {});
  return user;
}

describe("DocumentList: the picker (007 contracts/ui-document-preview.md §6)", () => {
  it("accepts the extensions of list_document_types, in its order, and no others", async () => {
    await renderList();

    await waitFor(() =>
      expect(screen.getByLabelText("Attach documents")).toHaveAttribute(
        "accept",
        ".pdf,.tif,.tiff,.txt,.docx",
      ),
    );
  });

  it("sends a chosen file's bytes and name to add_document", async () => {
    const user = await renderList();

    await user.upload(
      screen.getByLabelText("Attach documents"),
      new File(["%PDF-1.4"], "Receipt two.pdf", { type: "application/pdf" }),
    );

    await waitFor(() => expect(calls("add_document")).toHaveLength(1));
    expect(calls("add_document")[0]).toMatchObject({
      owner: { kind: "firearm", id: 1 },
      originalFilename: "Receipt two.pdf",
    });
    expect(await toastWith("Attached 1 document.")).toBeInTheDocument();
  });

  it("shows '{name} is a photo. Add it under Photos instead.' when the backend refuses a photo", async () => {
    backend.invoke.mockImplementation(async (command: string, args = {}) => {
      if (command === "add_document") {
        throw new CommandFailure({
          code: "DOCUMENT_TYPE_NOT_ALLOWED",
          message: "That isn't a document type HoploDex keeps.",
        });
      }
      if (command === "list_documents") return docs.map((d) => ({ ...d }));
      if (command === "list_document_types") return types;
      throw new Error(`unexpected command ${command} ${JSON.stringify(args)}`);
    });
    // The input's own filter would keep the photo from being chosen at all.
    const user = userEvent.setup({ applyAccept: false });
    render(
      <ToastProvider>
        <DocumentList owner={{ kind: "firearm", id: 1 }} />
      </ToastProvider>,
    );
    await screen.findByRole("button", { name: "Purchase receipt.pdf" });

    await user.upload(
      screen.getByLabelText("Attach documents"),
      new File(["x"], "Range day.jpg", { type: "image/jpeg" }),
    );

    const toast = await toastWith("Range day.jpg is a photo. Add it under Photos instead.");
    expect(toast).toHaveClass("hd-toast--error");
  });

  it("shows the backend's own message for another refusal, and carries on past it", async () => {
    let added = 0;
    backend.invoke.mockImplementation(async (command: string, args = {}) => {
      if (command === "add_document") {
        if ((args.originalFilename as string).endsWith(".bin")) {
          throw new CommandFailure({
            code: "DOCUMENT_CONTENT_MISMATCH",
            message: "data.bin's content isn't a PDF document.",
          });
        }
        added += 1;
        return doc(9, args.originalFilename as string, "application/pdf", "pdf");
      }
      if (command === "list_documents") return docs.map((d) => ({ ...d }));
      if (command === "list_document_types") return types;
      throw new Error(`unexpected command ${command}`);
    });
    const user = userEvent.setup({ applyAccept: false });
    render(
      <ToastProvider>
        <DocumentList owner={{ kind: "firearm", id: 1 }} />
      </ToastProvider>,
    );
    await screen.findByRole("button", { name: "Purchase receipt.pdf" });

    await user.upload(screen.getByLabelText("Attach documents"), [
      new File(["x"], "data.bin", { type: "" }),
      new File(["%PDF"], "Second.pdf", { type: "application/pdf" }),
    ]);

    expect(await toastWith("data.bin's content isn't a PDF document.")).toHaveClass(
      "hd-toast--error",
    );
    expect(added).toBe(1);
    expect(await toastWith("Attached 1 document.")).toBeInTheDocument();
  });
});

describe("DocumentList: drops (007 contracts/ui-document-preview.md §6)", () => {
  it("attaches a dropped document of an allowed type through add_document_from_path", async () => {
    await renderListWithTypes();

    act(() => backend.drop(["/home/sam/Receipts/Bill of sale.DOCX"]));

    await waitFor(() => expect(calls("add_document_from_path")).toHaveLength(1));
    expect(calls("add_document_from_path")).toEqual([
      { owner: { kind: "firearm", id: 1 }, path: "/home/sam/Receipts/Bill of sale.DOCX" },
    ]);
  });

  it("refuses a dropped .exe before any command, with the toast of 007 contracts/ui-document-preview.md §6", async () => {
    await renderListWithTypes();
    const before = backend.invoke.mock.calls.length;

    act(() => backend.drop(["/home/sam/Downloads/setup.exe"]));

    const toast = await toastWith(`setup.exe ${REFUSED}`);
    expect(toast).toHaveClass("hd-toast--error");
    await act(async () => {});
    const commandsSince = backend.invoke.mock.calls.slice(before).map(([name]) => name);
    expect(commandsSince.filter((name) => name.startsWith("add_"))).toEqual([]);
  });

  it("names a Windows path's file in the refusal", async () => {
    await renderListWithTypes();

    act(() => backend.drop(["C:\\Users\\Sam\\Downloads\\setup.exe"]));

    expect(await toastWith(`setup.exe ${REFUSED}`)).toBeInTheDocument();
  });

  it("leaves a dropped JPEG to Photos: no command from here, and no refusal", async () => {
    await renderListWithTypes();
    const before = backend.invoke.mock.calls.length;

    act(() => backend.drop(["/home/sam/Pictures/Range day.jpg", "/home/sam/Pictures/Two.PNG"]));
    await act(async () => {});

    expect(backend.invoke.mock.calls.slice(before)).toEqual([]);
    expect(noToasts()).toBeNull();
  });

  it("attaches the documents of a mixed drop, refuses the other, and leaves the photo alone", async () => {
    await renderListWithTypes();

    act(() => backend.drop(["/a/Receipt.pdf", "/a/Range day.jpg", "/a/virus.exe", "/a/Scan.tiff"]));

    await waitFor(() => expect(calls("add_document_from_path")).toHaveLength(2));
    expect(calls("add_document_from_path").map((args) => args.path)).toEqual([
      "/a/Receipt.pdf",
      "/a/Scan.tiff",
    ]);
    expect(await toastWith(`virus.exe ${REFUSED}`)).toBeInTheDocument();
    expect(screen.queryByText(/Range day\.jpg/)).not.toBeInTheDocument();
  });
});

describe("DocumentList: a drop before the document types have loaded (007 contracts/ui-document-preview.md §6, 007 T158)", () => {
  /** The list with `list_document_types` held until the test lets it answer. */
  async function renderListHoldingTypes() {
    const types$ = deferred<DocumentType[]>();
    const answer = backend.invoke.getMockImplementation()!;
    backend.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) =>
      command === "list_document_types" ? types$.promise : answer(command, args),
    );
    await renderList();
    return types$;
  }

  it("waits for the types, then attaches a document of an allowed type", async () => {
    const types$ = await renderListHoldingTypes();

    act(() => backend.drop(["/home/sam/Receipts/Bill of sale.docx"]));
    await act(async () => {});
    expect(calls("add_document_from_path")).toEqual([]);
    expect(noToasts()).toBeNull();

    await act(async () => types$.resolve(types));

    await waitFor(() => expect(calls("add_document_from_path")).toHaveLength(1));
    expect(noToasts()?.textContent ?? "").not.toContain("wasn't attached");
  });

  it("waits for the types, then refuses what isn't a document type, before any command", async () => {
    const types$ = await renderListHoldingTypes();

    act(() => backend.drop(["/home/sam/Downloads/setup.exe", "/home/sam/Receipts/Scan.tiff"]));
    await act(async () => {});
    expect(noToasts()).toBeNull();

    await act(async () => types$.resolve(types));

    expect(await toastWith(`setup.exe ${REFUSED}`)).toHaveClass("hd-toast--error");
    await waitFor(() => expect(calls("add_document_from_path")).toHaveLength(1));
    expect(calls("add_document_from_path")[0].path).toBe("/home/sam/Receipts/Scan.tiff");
  });

  it("if the types can't be loaded, sends each non-photo to the backend, which decides", async () => {
    const types$ = await renderListHoldingTypes();

    act(() => backend.drop(["/a/Receipt.pdf", "/a/Range day.jpg"]));
    await act(async () =>
      types$.reject(new CommandFailure({ code: "INTERNAL_ERROR", message: "No types." })),
    );

    await waitFor(() => expect(calls("add_document_from_path")).toHaveLength(1));
    expect(calls("add_document_from_path")[0].path).toBe("/a/Receipt.pdf");
    expect(noToasts()?.textContent ?? "").not.toContain("wasn't attached");
  });
});

describe("DocumentList: the empty state (007 contracts/ui-document-preview.md §6)", () => {
  it("says what can be dropped, and offers choose files", async () => {
    docs = [];
    render(
      <ToastProvider>
        <DocumentList owner={{ kind: "firearm", id: 1 }} />
      </ToastProvider>,
    );

    const zone = await screen.findByRole("button", { name: /^Drop receipts/ });

    expect(zone).toHaveTextContent(
      "Drop receipts, bills of sale, registration forms or service records here (PDF, TIFF, text, Word or spreadsheet), or choose files",
    );
    expect(within(zone).getByText("choose files")).toHaveClass("hd-link");
  });
});

describe("DocumentList: Open in another app… (007 contracts/ui-document-preview.md §1, 017 contracts/ui-document-opening.md §1)", () => {
  const OPEN = "Open in another app…";
  /** Chooses "Open in another app…" from the row's menu. */
  const openFromRow = (user: ReturnType<typeof userEvent.setup>, name: string) =>
    chooseFromRow(user, name, OPEN);

  it("calls open_document with just the id, and the row's menu button shows pending while the dialog is up", async () => {
    const answer = deferred<{ opened: boolean }>();
    openAnswer = () => answer.promise;
    const user = await renderList();

    await openFromRow(user, "Bill of sale.docx");

    expect(calls("open_document")).toEqual([{ id: 4 }]);
    expect(moreActions("Bill of sale.docx")).toBeDisabled();
    expect(moreActions("Bill of sale.docx")).toHaveAttribute("aria-busy", "true");
    // Another row's menu is not held up by it.
    expect(moreActions("Purchase receipt.pdf")).toBeEnabled();

    await act(async () => answer.resolve({ opened: true }));
    await waitFor(() => expect(moreActions("Bill of sale.docx")).toBeEnabled());
    expect(moreActions("Bill of sale.docx")).not.toHaveAttribute("aria-busy");
  });

  it("toasts 'Opened {name} in another app.' on success", async () => {
    const user = await renderList();

    await openFromRow(user, "Bill of sale.docx");

    const toast = await toastWith("Opened Bill of sale.docx in another app.");
    expect(toast).not.toHaveClass("hd-toast--error");
  });

  it("says nothing when the user cancelled the native dialog ({ opened: false })", async () => {
    openAnswer = () => ({ opened: false });
    const user = await renderList();

    await openFromRow(user, "Bill of sale.docx");
    await waitFor(() => expect(moreActions("Bill of sale.docx")).toBeEnabled());
    await act(async () => {});

    expect(calls("open_document")).toEqual([{ id: 4 }]);
    expect(noToasts()).toBeNull();
  });

  it("toasts the NO_APP_FOR_DOCUMENT message as an error", async () => {
    const message =
      "This computer has no app that opens Word documents. HoploDex deleted the copy it made.";
    openAnswer = () => {
      throw new CommandFailure({ code: "NO_APP_FOR_DOCUMENT", message });
    };
    const user = await renderList();

    await openFromRow(user, "Bill of sale.docx");

    expect(await toastWith(message)).toHaveClass("hd-toast--error");
    await waitFor(() => expect(moreActions("Bill of sale.docx")).toBeEnabled());
  });

  it.each(["DOCUMENT_TYPE_NOT_ALLOWED", "DOCUMENT_CONTENT_MISMATCH"])(
    "toasts the backend's message for %s as an error",
    async (code) => {
      const message = `Bill of sale.docx can't be opened (${code}).`;
      openAnswer = () => {
        throw new CommandFailure({ code, message });
      };
      const user = await renderList();

      await openFromRow(user, "Bill of sale.docx");

      expect(await toastWith(message)).toHaveClass("hd-toast--error");
    },
  );

  // 007 US2-7 (007 FR-017), 017 FR-003
  it("is unavailable, with its reason beneath it, for a row that isn't a document type", async () => {
    const user = await renderList();

    await openRowMenu(user, "Old scan.jpg");
    const item = menuItem(OPEN);
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveTextContent(/not a document type/i);

    await user.click(item);
    expect(calls("open_document")).toEqual([]);
  });
});

// --- 007 US3 (007 T097) -------------------------------------------------------

describe("DocumentList: the name follows the setting (007 contracts/ui-document-preview.md §1, US3-5, US3-6)", () => {
  /** Renders the list with this computer's setting loaded as `value`. */
  async function renderListWith(value: "preview" | "external") {
    opening = value;
    await loadDocumentOpening();
    return renderList();
  }

  it("with 'external', the name calls open_document, titled 'Open {name} in another app'", async () => {
    const user = await renderListWith("external");
    const name = screen.getByRole("button", { name: "Bill of sale.docx" });
    expect(name).toHaveAttribute("title", "Open Bill of sale.docx in another app");

    await user.click(name);

    expect(calls("open_document")).toEqual([{ id: 4 }]);
    expect(calls("open_preview")).toEqual([]);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await toastWith("Opened Bill of sale.docx in another app.")).toBeInTheDocument();
  });

  it("with 'external', every row's name is titled for opening, a previewable one too", async () => {
    await renderListWith("external");

    for (const name of ["Purchase receipt.pdf", "Appraisal scan.tif", "Notes.txt"]) {
      expect(screen.getByRole("button", { name })).toHaveAttribute(
        "title",
        `Open ${name} in another app`,
      );
    }
  });

  it("with 'external', the name of a previewable document opens it in another app, and the menu's 'Preview' still previews it (007 US3-5, 017 US1-3, US1-4)", async () => {
    const user = await renderListWith("external");

    await user.click(screen.getByRole("button", { name: "Purchase receipt.pdf" }));
    await waitFor(() => expect(calls("open_document")).toEqual([{ id: 1 }]));
    expect(calls("open_preview")).toEqual([]);

    await chooseFromRow(user, "Purchase receipt.pdf", "Preview");

    const dialog = await screen.findByRole("dialog", { name: "Purchase receipt.pdf" });
    expect(dialog).toHaveAccessibleDescription(/Document 1 of 5/);
    expect(calls("open_preview")).toEqual([{ documentId: 1 }]);
    expect(calls("open_document")).toEqual([{ id: 1 }]);
  });

  // 017 research.md §1 ("Busy state")
  it("with 'external', the row's menu button shows pending while an open started from the name waits", async () => {
    const answer = deferred<{ opened: boolean }>();
    openAnswer = () => answer.promise;
    const user = await renderListWith("external");

    await user.click(screen.getByRole("button", { name: "Bill of sale.docx" }));

    expect(moreActions("Bill of sale.docx")).toHaveAttribute("aria-busy", "true");
    await act(async () => answer.resolve({ opened: false }));
    await waitFor(() => expect(moreActions("Bill of sale.docx")).not.toHaveAttribute("aria-busy"));
  });

  it("with 'external', the name of a row that can't be opened is plain text with the reason as its title", async () => {
    const user = await renderListWith("external");

    expect(screen.queryByRole("button", { name: "Old scan.jpg" })).not.toBeInTheDocument();
    const name = screen.getByText("Old scan.jpg");
    expect(name.tagName).toBe("SPAN");
    expect(name.getAttribute("title")).toMatch(/not a document type/i);
    // Like the menu's unavailable item, which gives the same reason (017 FR-003).
    await openRowMenu(user, "Old scan.jpg");
    expect(menuItem("Open in another app…")).toHaveTextContent(name.getAttribute("title")!);
    await user.keyboard("{Escape}");

    await user.click(name);
    expect(calls("open_document")).toEqual([]);
    expect(calls("open_preview")).toEqual([]);
    // Every other row's name is still a button.
    expect(screen.getByRole("button", { name: "Notes.txt" })).toBeInTheDocument();
  });

  it("with 'preview', the name of a row that can't be opened is still a button, which opens the viewer", async () => {
    const user = await renderList();

    await user.click(screen.getByRole("button", { name: "Old scan.jpg" }));

    await screen.findByRole("dialog", { name: "Old scan.jpg" });
  });

  it("changes back to 'preview': the name previews again, with its title (007 US3-6)", async () => {
    const user = await renderListWith("external");
    expect(screen.getByRole("button", { name: "Notes.txt" })).toHaveAttribute(
      "title",
      "Open Notes.txt in another app",
    );

    let changed: boolean | undefined;
    await act(async () => {
      changed = await chooseDocumentOpening("preview");
    });

    expect(changed).toBe(true);
    expect(calls("set_document_opening")).toEqual([{ value: "preview" }]);
    expect(screen.getByRole("button", { name: "Notes.txt" })).toHaveAttribute(
      "title",
      "Preview Notes.txt",
    );
    await user.click(screen.getByRole("button", { name: "Notes.txt" }));
    expect(await screen.findByRole("dialog", { name: "Notes.txt" })).toBeInTheDocument();
    expect(calls("open_preview")).toEqual([{ documentId: 3 }]);
    expect(calls("open_document")).toEqual([]);
  });

  it("changes to 'external' while the list is shown: the name opens in another app from then on", async () => {
    const user = await renderList();
    expect(screen.getByRole("button", { name: "Notes.txt" })).toHaveAttribute(
      "title",
      "Preview Notes.txt",
    );

    await act(async () => {
      await chooseDocumentOpening("external");
    });

    expect(calls("set_document_opening")).toEqual([{ value: "external" }]);
    expect(screen.getByRole("button", { name: "Notes.txt" })).toHaveAttribute(
      "title",
      "Open Notes.txt in another app",
    );
    await user.click(screen.getByRole("button", { name: "Notes.txt" }));
    await waitFor(() => expect(calls("open_document")).toEqual([{ id: 3 }]));
    expect(calls("open_preview")).toEqual([]);
  });

  it("keeps 'preview' when the setting's confirmation is cancelled ({ changed: false })", async () => {
    settingChanges = false;
    await renderList();

    let changed: boolean | undefined;
    await act(async () => {
      changed = await chooseDocumentOpening("external");
    });

    expect(changed).toBe(false);
    expect(calls("set_document_opening")).toEqual([{ value: "external" }]);
    expect(screen.getByRole("button", { name: "Notes.txt" })).toHaveAttribute(
      "title",
      "Preview Notes.txt",
    );
  });

  it("reads the setting with get_document_opening, which takes no arguments", async () => {
    opening = "external";
    backend.invoke.mockClear();

    await loadDocumentOpening();

    expect(calls("get_document_opening")).toHaveLength(1);
    const [, args] = backend.invoke.mock.calls.find(([name]) => name === "get_document_opening")!;
    expect(args === undefined || Object.keys(args as object).length === 0).toBe(true);
  });

  it("useDocumentOpening is the loaded value, and follows a change", async () => {
    function Probe() {
      return <output aria-label="opening">{useDocumentOpening()}</output>;
    }
    opening = "external";
    await loadDocumentOpening();
    render(<Probe />);
    expect(screen.getByLabelText("opening")).toHaveTextContent("external");

    await act(async () => {
      await chooseDocumentOpening("preview");
    });
    expect(screen.getByLabelText("opening")).toHaveTextContent("preview");
  });
});

// 008 tasks.md T029 (008 US1-2, US1-5), 008 research.md §5: the
// list's batch checks `scope.ended` before each file, and a load that
// resolves after the scope ended never reaches the list. The scope is real,
// so every request has to go through it; the rest of the file is pinned at
// the IPC boundary as above.

/** Renders the list inside `scope`, and waits for its first load. */
function renderInScope(scope: SessionScope) {
  render(
    <ToastProvider>
      <SessionScopeContext.Provider value={scope}>
        <DocumentList owner={{ kind: "firearm", id: 1 }} />
      </SessionScopeContext.Provider>
    </ToastProvider>,
  );
}

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 30))));

describe("DocumentList: the scope's end (008 US1-2, US1-5)", () => {
  it("stops a batch at the scope's end: of three dropped documents, exactly one add is sent", async () => {
    const scope = createSessionScope(1);
    const base = backend.invoke.getMockImplementation()!;
    backend.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      const answer = await base(command, args);
      // The session ends as the first add's answer arrives.
      if (command === "add_document_from_path") scope.end();
      return answer;
    });
    renderInScope(scope);
    await screen.findByRole("button", { name: "Purchase receipt.pdf" });
    await waitFor(() => expect(calls("list_document_types")).toHaveLength(1));

    act(() => backend.drop(["/d/one.pdf", "/d/two.pdf", "/d/three.pdf"]));
    await waitFor(() => expect(calls("add_document_from_path")).toHaveLength(1));
    await settle();

    expect(calls("add_document_from_path")).toEqual([
      { owner: { kind: "firearm", id: 1 }, path: "/d/one.pdf" },
    ]);
  });

  it("names the scope's session on its load", async () => {
    const scope = createSessionScope(77);
    renderInScope(scope);
    await screen.findByRole("button", { name: "Purchase receipt.pdf" });

    expect(calls("list_documents")).toHaveLength(1);
    const [, , options] = backend.invoke.mock.calls.find(([name]) => name === "list_documents")!;
    expect(options).toEqual({ session: 77 });
  });

  it("drops a list that resolves after the scope ended", async () => {
    const scope = createSessionScope(1);
    const late = deferred<DocumentSummary[]>();
    const base = backend.invoke.getMockImplementation()!;
    backend.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) =>
      command === "list_documents" ? late.promise : base(command, args),
    );
    renderInScope(scope);
    await waitFor(() => expect(calls("list_documents")).toHaveLength(1));

    scope.end();
    await act(async () => late.resolve([receipt()]));
    await settle();

    expect(screen.queryByRole("button", { name: "Purchase receipt.pdf" })).not.toBeInTheDocument();
    expect(screen.queryByText("Purchase receipt.pdf")).not.toBeInTheDocument();
  });
});

describe("DocumentList: at most 50 documents (001 FR-010, amended 2026-10-11)", () => {
  const FULL_NOTE =
    "This firearm has 50 documents, the most it can have. Delete one to add another.";
  const full = () => [
    receipt(),
    ...Array.from({ length: 49 }, (_, n) =>
      doc(100 + n, `Page ${n}.pdf`, "application/pdf", "pdf"),
    ),
  ];

  it("disables Attach and shows the note in place of the drop strip once the firearm has 50", async () => {
    docs = full();
    await renderList();

    const attach = screen.getByRole("button", { name: "Attach" });
    expect(attach).toBeDisabled();
    expect(attach).toHaveAttribute("title", FULL_NOTE);
    expect(screen.getByRole("note")).toHaveTextContent(FULL_NOTE);
    expect(screen.queryByText(/Drop more files here/)).not.toBeInTheDocument();
  });

  it("keeps Attach and the drop strip below 50", async () => {
    docs = full().slice(0, 49);
    await renderList();

    expect(screen.getByRole("button", { name: "Attach" })).toBeEnabled();
    expect(screen.getByText(/Drop more files here/)).toBeInTheDocument();
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });

  it("names a document dropped on a full firearm as not attached, with the backend's message", async () => {
    docs = full();
    backend.invoke.mockImplementation(async (command: string) => {
      if (command === "list_documents") return docs.map((d) => ({ ...d }));
      if (command === "list_document_types") return types;
      if (command === "add_document_from_path") {
        throw new CommandFailure({
          code: "ATTACHMENT_LIMIT_REACHED",
          message: "This firearm has 50 documents, the most it can have.",
          details: { limit: 50 },
        });
      }
      throw new Error(`unexpected command ${command}`);
    });
    await renderListWithTypes();

    act(() => backend.drop(["/a/Late receipt.pdf"]));

    const toast = await toastWith(
      "Late receipt.pdf wasn't attached. This firearm has 50 documents, the most it can have.",
    );
    expect(toast).toHaveClass("hd-toast--error");
  });

  it("attaches up to the limit, then sends no more and counts the rest as not attached", async () => {
    docs = full().slice(0, 48);
    backend.invoke.mockImplementation(async (command: string, args = {}) => {
      if (command === "list_documents") return docs.map((d) => ({ ...d }));
      if (command === "list_document_types") return types;
      if (command === "add_document_from_path") {
        if (docs.length >= 50) {
          throw new CommandFailure({
            code: "ATTACHMENT_LIMIT_REACHED",
            message: "This firearm has 50 documents, the most it can have.",
          });
        }
        const added = doc(200 + docs.length, String(args.path), "application/pdf", "pdf");
        docs = [...docs, added];
        return added;
      }
      throw new Error(`unexpected command ${command}`);
    });
    await renderListWithTypes();

    act(() => backend.drop(["/a/1.pdf", "/a/2.pdf", "/a/3.pdf", "/a/4.pdf", "/a/5.pdf"]));

    expect(await toastWith("Attached 2 documents.")).toBeInTheDocument();
    expect(
      await toastWith(
        "3 documents weren't attached. This firearm has 50 documents, the most it can have.",
      ),
    ).toHaveClass("hd-toast--error");
    expect(calls("add_document_from_path")).toHaveLength(3);
    expect(screen.getByRole("button", { name: "Attach" })).toBeDisabled();
  });
});

describe("DocumentList: size limits (001 FR-010, amended 2026-11-04)", () => {
  const TOO_LARGE = "A document can be at most 30 MiB.";
  const PAST_TOTAL = "This firearm's photos and documents can total at most 1 GiB.";

  it("carries on past documents refused for their size and names them by reason", async () => {
    docs = [receipt()];
    backend.invoke.mockImplementation(async (command: string, args = {}) => {
      if (command === "list_documents") return docs.map((d) => ({ ...d }));
      if (command === "list_document_types") return types;
      if (command === "add_document_from_path") {
        const path = String(args.path);
        if (path.includes("big")) {
          throw new CommandFailure({ code: "ATTACHMENT_TOO_LARGE", message: TOO_LARGE });
        }
        if (path.includes("last")) {
          throw new CommandFailure({ code: "ATTACHMENT_TOO_LARGE", message: PAST_TOTAL });
        }
        const added = doc(300 + docs.length, path, "application/pdf", "pdf");
        docs = [...docs, added];
        return added;
      }
      throw new Error(`unexpected command ${command}`);
    });
    await renderListWithTypes();

    act(() =>
      backend.drop(["/a/big 1.pdf", "/a/1.pdf", "/a/big 2.pdf", "/a/last.pdf", "/a/2.pdf"]),
    );

    expect(await toastWith("Attached 2 documents.")).toBeInTheDocument();
    expect(await toastWith(`2 documents weren't attached. ${TOO_LARGE}`)).toHaveClass(
      "hd-toast--error",
    );
    expect(await toastWith(`last.pdf wasn't attached. ${PAST_TOTAL}`)).toHaveClass(
      "hd-toast--error",
    );
    expect(calls("add_document_from_path")).toHaveLength(5);
    expect(screen.getByRole("button", { name: "Attach" })).toBeEnabled();
  });

  it("refuses a chosen document over 30 MiB from its size, without sending it", async () => {
    docs = [receipt()];
    const user = await renderList();
    const big = new File(["%PDF-1.4"], "Big scan.pdf", { type: "application/pdf" });
    Object.defineProperty(big, "size", { value: 30 * 1024 * 1024 + 1 });

    await user.upload(screen.getByLabelText("Attach documents"), big);

    expect(await toastWith(`Big scan.pdf wasn't attached. ${TOO_LARGE}`)).toHaveClass(
      "hd-toast--error",
    );
    expect(calls("add_document")).toEqual([]);
  });
});

describe("019 US1 - Keep a policy's paperwork with the policy (DocumentList)", () => {
  const POLICY = { kind: "policy", id: 7 } as const;
  const PHOTO_REFUSED = (name: string) =>
    `${name} wasn't attached. A policy has no photos; documents can be PDF, TIFF, text, CSV, RTF, Word, spreadsheet or OpenDocument files.`;

  async function renderPolicyList(options?: Parameters<typeof userEvent.setup>[0]) {
    const user = userEvent.setup(options);
    render(
      <ToastProvider>
        <DocumentList owner={POLICY} />
      </ToastProvider>,
    );
    await waitFor(() => expect(calls("list_document_types").length).toBeGreaterThan(0));
    await act(async () => {});
    return user;
  }

  // 019 US1-1, 019 FR-004: the empty section suggests a policy's paperwork, and
  // the list is the policy's own.
  it("lists the policy's documents and, with none, suggests what belongs there", async () => {
    docs = [];
    await renderPolicyList();

    expect(calls("list_documents")[0]).toMatchObject({ owner: POLICY });
    expect(
      await screen.findByText(
        /Drop the policy, declarations pages, riders, schedules or letters from the insurer here/,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/receipts, bills of sale/)).not.toBeInTheDocument();
  });

  // 019 US1-4, 019 FR-007: a policy has no photos, so a dropped photo is
  // refused here, with no command, and a document beside it still attaches.
  it("refuses a dropped photo, saying a policy has no photos, and attaches the document beside it", async () => {
    await renderPolicyList();

    act(() => backend.drop(["/a/Range day.jpg", "/a/Declarations.pdf"]));

    await waitFor(() => expect(calls("add_document_from_path")).toHaveLength(1));
    expect(calls("add_document_from_path")[0]).toMatchObject({
      owner: POLICY,
      path: "/a/Declarations.pdf",
    });
    const toast = await toastWith(PHOTO_REFUSED("Range day.jpg"));
    expect(toast).toHaveClass("hd-toast--error");
  });

  // 019 FR-007, 019 contracts/ui-policy-documents.md §2: the backend's refusal of
  // a photo picked in the chooser says the same, not "Add it under Photos".
  it("says a policy has no photos when the backend refuses a chosen photo", async () => {
    backend.invoke.mockImplementation(async (command: string, args = {}) => {
      if (command === "add_document") {
        throw new CommandFailure({
          code: "DOCUMENT_TYPE_NOT_ALLOWED",
          message: "That isn't a document type HoploDex keeps.",
        });
      }
      if (command === "list_documents") return docs.map((d) => ({ ...d }));
      if (command === "list_document_types") return types;
      throw new Error(`unexpected command ${command} ${JSON.stringify(args)}`);
    });
    const user = await renderPolicyList({ applyAccept: false });

    await user.upload(
      screen.getByLabelText("Attach documents"),
      new File(["x"], "Range day.jpg", { type: "image/jpeg" }),
    );

    expect(await toastWith(PHOTO_REFUSED("Range day.jpg"))).toBeInTheDocument();
    expect(screen.queryByText(/Add it under Photos/)).not.toBeInTheDocument();
  });

  // 019 US1-7: the full note names a policy.
  it("says the policy is full once it has 50 documents", async () => {
    docs = [
      receipt(),
      ...Array.from({ length: 49 }, (_, n) =>
        doc(100 + n, `Page ${n}.pdf`, "application/pdf", "pdf"),
      ),
    ];
    await renderPolicyList();

    const note = "This policy has 50 documents, the most it can have. Delete one to add another.";
    expect(screen.getByRole("button", { name: "Attach" })).toHaveAttribute("title", note);
    expect(screen.getByRole("note")).toHaveTextContent(note);
  });

  // 019 US1-6: deleting asks first, saying it leaves the policy.
  it("asks before deleting a policy's document, naming the policy", async () => {
    const user = await renderPolicyList();

    await user.click(await screen.findByRole("button", { name: "Delete Purchase receipt.pdf" }));

    expect(
      await screen.findByText("Purchase receipt.pdf will be permanently removed from this policy."),
    ).toBeInTheDocument();
  });

  // 019 US1-9: the rows' controls are named for their documents, as on a firearm.
  it("names each row's controls after its document", async () => {
    await renderPolicyList();

    expect(
      await screen.findByRole("button", { name: "More actions for Purchase receipt.pdf" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Delete Purchase receipt.pdf" })).toBeInTheDocument();
  });
});
