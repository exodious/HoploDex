import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";
import { describe, expect, it } from "vitest";
import { createSessionScope } from "../session/sessionScope";
import { onePhotoAtATime } from "./onePhotoAtATime";

// 003 FR-036: the queue must not keep a photo in memory once its screen has
// let go of it.

setFlagsFromString("--expose-gc");
const collectGarbage = runInNewContext("gc") as () => void;

const nextTurn = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

describe("onePhotoAtATime (003 FR-036)", () => {
  it("keeps only that a request has settled, not its result", async () => {
    // Still referenced, as the app keeps a closed database's scope.
    const scope = createSessionScope(1);
    const photo = await (async () => {
      const result = await onePhotoAtATime(
        scope,
        "header",
        () => true,
        async () => ({ bytes: new ArrayBuffer(1024) }),
      );
      return new WeakRef(result!);
    })();
    await nextTurn();
    collectGarbage();

    expect(photo.deref()).toBeUndefined();
    scope.end();
  });
});
