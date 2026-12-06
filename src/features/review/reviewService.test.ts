import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "../../services/tauriClient";
import { createSessionScope } from "../session/sessionScope";
import { confirmValue, markVerified, restoreValueDate, restoreVerified } from "./reviewService";

// As accessoriesService.test.ts: `invoke` is mocked below the scope, so these
// pin what the backend receives. Each command takes one `input` struct
// (023 contracts/tauri-commands.md).
vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: vi.fn(),
}));

const scope = createSessionScope(4);
const SESSION = { session: 4 };

beforeEach(() => {
  vi.mocked(invoke).mockReset().mockResolvedValue({});
});

describe("reviewService IPC arguments (023 contracts/tauri-commands.md)", () => {
  it("confirm_value takes the record in an input object", async () => {
    await confirmValue(scope, { kind: "firearm", id: 3 });
    expect(invoke).toHaveBeenCalledWith(
      "confirm_value",
      { input: { record: { kind: "firearm", id: 3 } } },
      SESSION,
    );
  });

  it("mark_verified takes the records in an input object", async () => {
    await markVerified(scope, [
      { kind: "firearm", id: 3 },
      { kind: "accessory", id: 9 },
    ]);
    expect(invoke).toHaveBeenCalledWith(
      "mark_verified",
      {
        input: {
          records: [
            { kind: "firearm", id: 3 },
            { kind: "accessory", id: 9 },
          ],
        },
      },
      SESSION,
    );
  });

  it("restore_verified takes the changes back as mark_verified returned them", async () => {
    const changes = [{ record: { kind: "accessory" as const, id: 9 }, previous: null }];
    await restoreVerified(scope, changes);
    expect(invoke).toHaveBeenCalledWith("restore_verified", { input: { changes } }, SESSION);
  });

  it("restore_value_date takes the record and the day to put back in an input object (036 contracts/tauri-commands.md)", async () => {
    await restoreValueDate(scope, { kind: "accessory", id: 9 }, "2026-08-31");
    await restoreValueDate(scope, { kind: "firearm", id: 3 }, null);
    expect(invoke).toHaveBeenNthCalledWith(
      1,
      "restore_value_date",
      { input: { record: { kind: "accessory", id: 9 }, previous: "2026-08-31" } },
      SESSION,
    );
    expect(invoke).toHaveBeenNthCalledWith(
      2,
      "restore_value_date",
      { input: { record: { kind: "firearm", id: 3 }, previous: null } },
      SESSION,
    );
  });
});
