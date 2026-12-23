import { beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "../../test/sessionScope";
import { LinkedCopies } from "./LinkedCopies";
import * as service from "./linkedCopiesService";
import { says, doesNotSay } from "./says";
import { linkState, notice } from "./testData";
import type { LinkNotice } from "./types";

vi.mock("./linkedCopiesService");

// 042 FR-012: Notices, reached from Linked copies, lists what waits and then
// the openings and departures that are only read (issue #450).

const WAIT = "Nothing is sent or applied until you answer.";
const READ_ONLY = [
  notice({ id: "o", kind: "opened", about: "Garage laptop", needsAnswer: false }),
  notice({ id: "l", kind: "left", about: "Old netbook", needsAnswer: false }),
  // Answered: not listed again.
  notice({ id: "a", kind: "made", about: "Spare desktop", needsAnswer: false }),
];

function FromTheMenu() {
  const [open, setOpen] = useState(true);
  return <LinkedCopies open={open} onOpenChange={setOpen} />;
}

async function openNotices(notices: LinkNotice[]) {
  vi.mocked(service.getLinkState).mockResolvedValue(linkState({ notices }));
  render(<FromTheMenu />);
  await userEvent.click(await screen.findByRole("button", { name: "Notices…" }));
  return await screen.findByRole("dialog", { name: "Notices" });
}

beforeEach(() => {
  vi.mocked(service.onLinkStatus).mockReturnValue(() => {});
  vi.mocked(service.onCollectionChanged).mockReturnValue(() => {});
  vi.mocked(service.onCompareEnded).mockReturnValue(() => {});
});

describe("042 US4 - Notices", () => {
  it("lists openings and departures with no buttons, and no answered notice", async () => {
    const dialog = await openNotices(READ_ONLY);
    says(dialog, "Garage laptop was opened for the first time");
    says(dialog, "Old netbook left the link");
    doesNotSay(dialog, "Spare desktop");
    doesNotSay(dialog, WAIT);
    expect(within(dialog).queryByRole("button", { name: /Accept|Remove/ })).toBeNull();
  });

  it("puts what needs an answer first, and says so while it waits", async () => {
    const dialog = await openNotices([
      ...READ_ONLY,
      notice({ id: "w", kind: "moved", about: "Study laptop" }),
    ]);
    says(dialog, WAIT);
    expect(within(dialog).getAllByRole("listitem")[0]).toHaveTextContent("Study laptop");
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(3);
    expect(within(dialog).getAllByRole("button", { name: "Accept" })).toHaveLength(1);
  });
});
