import { describe, expect, it, vi } from "vitest";
import type { SessionScope } from "../session/sessionScope";
import { applyBulkEdit, previewBulkEdit, restoreBulkEdit } from "./bulkEditService";

function scopeWith(result: unknown) {
  const invoke = vi.fn().mockResolvedValue(result);
  return { scope: { invoke } as unknown as SessionScope, invoke };
}

describe("bulk edit service (035 contracts/tauri-commands.md)", () => {
  const input = {
    records: [{ kind: "firearm" as const, id: 1 }],
    fields: [{ field: "finish" as const, value: "Blued" }],
  };

  it("sends the preview and the apply as `input`", async () => {
    const { scope, invoke } = scopeWith({});
    await previewBulkEdit(scope, input);
    await applyBulkEdit(scope, input);
    expect(invoke).toHaveBeenNthCalledWith(1, "preview_bulk_edit", { input });
    expect(invoke).toHaveBeenNthCalledWith(2, "apply_bulk_edit", { input });
  });

  it("sends Undo the changes the apply returned", async () => {
    const { scope, invoke } = scopeWith({ restoredCount: 1 });
    const changes = [
      { record: input.records[0], previous: [{ field: "finish" as const, value: null }] },
    ];
    await expect(restoreBulkEdit(scope, changes)).resolves.toEqual({ restoredCount: 1 });
    expect(invoke).toHaveBeenCalledWith("restore_bulk_edit", { input: { changes } });
  });
});
