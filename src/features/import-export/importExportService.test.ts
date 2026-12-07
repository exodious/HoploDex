import { beforeEach, describe, expect, it, vi } from "vitest";
import { createSessionScope } from "../session/sessionScope";
import * as importExportService from "./importExportService";

// 008 contracts/tauri-commands.md "Every request names
// its session": the import and export commands are scoped.

const backend = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: backend.invoke,
}));

describe("importExportService", () => {
  const scope = createSessionScope(17);

  beforeEach(() => {
    backend.invoke.mockReset().mockResolvedValue(undefined);
  });

  it("sends each command with the session", async () => {
    await importExportService.getExportScope(scope, { scope: "all" });
    await importExportService.chooseExportFolder(scope);
    await importExportService.exportCollection(scope, {
      format: "csv",
      folderToken: "f1",
      scope: "all",
    });
    await importExportService.chooseExportDatabaseFolder(scope);
    await importExportService.exportToNewDatabase(scope, {
      name: "Copy",
      folderToken: "d1",
      scope: "all",
    });
    await importExportService.saveImportTemplate(scope, { format: "xlsx", folderToken: "f2" });
    await importExportService.chooseImportFiles(scope);
    await importExportService.importCollection(scope, { fileTokens: ["t1"] });
    await importExportService.resolveImportConflicts(scope, {
      importSessionId: "import-1",
      resolutions: [],
    });

    expect(backend.invoke.mock.calls).toEqual([
      ["get_export_scope", { input: { scope: "all" } }, { session: 17 }],
      ["choose_export_folder", undefined, { session: 17 }],
      [
        "export_collection",
        { input: { format: "csv", folderToken: "f1", scope: "all" } },
        { session: 17 },
      ],
      ["choose_export_database_folder", undefined, { session: 17 }],
      [
        "export_to_new_database",
        { input: { name: "Copy", folderToken: "d1", scope: "all" } },
        { session: 17 },
      ],
      ["save_import_template", { input: { format: "xlsx", folderToken: "f2" } }, { session: 17 }],
      ["choose_import_files", undefined, { session: 17 }],
      ["import_collection", { input: { fileTokens: ["t1"] } }, { session: 17 }],
      [
        "resolve_import_conflicts",
        { input: { importSessionId: "import-1", resolutions: [] } },
        { session: 17 },
      ],
    ]);
  });

  it("sends cancel_import without a session: it acts on the running import", async () => {
    await importExportService.cancelImport();

    expect(backend.invoke.mock.calls).toEqual([["cancel_import"]]);
  });

  it("refuses once the scope has ended, without sending", async () => {
    const ended = createSessionScope(18);
    ended.end();
    await expect(
      importExportService.importCollection(ended, { fileTokens: [] }),
    ).rejects.toMatchObject({
      code: "DATABASE_CLOSED",
    });
    expect(backend.invoke).not.toHaveBeenCalled();
  });
});
