import { fireEvent, render, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import * as tauriClient from "../../services/tauriClient";
import { SessionScopeContext, createSessionScope } from "../session/sessionScope";
import { PlateFigure } from "./FirearmRecordPage";

// 040 FR-021 (#449): a thumbnail made before spec 040 is not turned, so it
// must not stay around the upright full picture.

vi.mock("../../services/tauriClient", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../services/tauriClient")>()),
  invoke: vi.fn(),
}));

describe("PlateFigure: the thumbnail under the full picture (040 FR-021)", () => {
  it("shows until the picture has faded in, then is hidden", async () => {
    vi.mocked(tauriClient.invoke).mockImplementation(async () => new ArrayBuffer(4));
    URL.createObjectURL = vi.fn(() => "blob:original");
    URL.revokeObjectURL = vi.fn();
    const { container } = render(
      <SessionScopeContext.Provider value={createSessionScope(1)}>
        <PlateFigure thumbnailPhotoId={7} typeKey="pistol" />
      </SessionScopeContext.Provider>,
    );
    const thumbnail = () => container.querySelector(".hd-plate__thumb");
    const photo = await waitFor(() => {
      const found = container.querySelector("img.hd-plate__photo");
      expect(found).not.toBeNull();
      return found!;
    });
    const covered = "hd-plate__thumb--covered";
    expect(thumbnail()).not.toHaveClass(covered);

    fireEvent.load(photo);
    expect(thumbnail()).not.toHaveClass(covered);

    // jsdom has no AnimationEvent, so React listens for the prefixed name.
    fireEvent(photo, new Event("webkitAnimationEnd", { bubbles: true }));
    expect(thumbnail()).toHaveClass(covered);
    expect(container.querySelector("img.hd-plate__photo")).not.toBeNull();
  });
});
