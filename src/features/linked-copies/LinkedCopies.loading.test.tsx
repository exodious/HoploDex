import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { render } from "../../test/sessionScope";
import { LinkedCopies } from "./LinkedCopies";
import * as service from "./linkedCopiesService";
import { linkState } from "./testData";
import type { LinkState } from "./types";

vi.mock("./linkedCopiesService");

// 042 FR-019: the strip's live region is there before the first state is read,
// so that a message in that state is announced.

describe("LinkedCopies before the link state is read (042 FR-019)", () => {
  it("has the empty live region, and fills that same one", async () => {
    let read: (state: LinkState) => void = () => {};
    vi.mocked(service.getLinkState).mockReturnValue(new Promise((resolve) => (read = resolve)));
    vi.mocked(service.onLinkStatus).mockReturnValue(() => {});
    vi.mocked(service.onCollectionChanged).mockReturnValue(() => {});
    vi.mocked(service.onCompareEnded).mockReturnValue(() => {});
    render(<LinkedCopies open={false} onOpenChange={vi.fn()} />);

    const region = screen.getByRole("status");
    expect(region).toBeEmptyDOMElement();
    read(linkState({ status: "noFolder" }));
    await vi.waitFor(() => expect(region).toHaveTextContent("Choose the folder"));
  });
});
