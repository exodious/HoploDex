import { beforeEach, describe, expect, it, vi } from "vitest";
import { createSessionScope } from "../session/sessionScope";
import * as importDatabaseService from "./importDatabaseService";

// 032 contracts/tauri-commands.md: the five commands are scoped.

const backend = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: backend.invoke,
}));

describe("importDatabaseService (032 contracts/tauri-commands.md)", () => {
  const scope = createSessionScope(17);

  beforeEach(() => {
    backend.invoke.mockReset().mockResolvedValue(undefined);
  });

  it("sends each command with the session, and passes limit through as given", async () => {
    const choices = [{ kind: "firearm" as const, backupId: 3, how: "new" as const }];
    await importDatabaseService.chooseImportDatabaseFile(scope);
    await importDatabaseService.openImportSource(scope, "/d/Dad.hoplodex");
    await importDatabaseService.listImportRecords(scope, 4, "glock", "firearm", true, 200);
    await importDatabaseService.checkImport(scope, 4, choices);
    await importDatabaseService.applyImport(scope, {
      sourceId: 4,
      choices,
      answers: { insurance: { 9: "withoutPolicy" } },
      confirmed: true,
    });

    expect(backend.invoke.mock.calls).toEqual([
      ["choose_import_database_file", undefined, { session: 17 }],
      ["open_import_source", { databasePath: "/d/Dad.hoplodex" }, { session: 17 }],
      [
        "list_import_records",
        { sourceId: 4, query: "glock", kind: "firearm", hideHere: true, limit: 200 },
        { session: 17 },
      ],
      ["check_import", { sourceId: 4, choices }, { session: 17 }],
      [
        "apply_import",
        {
          sourceId: 4,
          choices,
          answers: { insurance: { 9: "withoutPolicy" } },
          confirmed: true,
        },
        { session: 17 },
      ],
    ]);
  });
});
