import { describe, expect, it, vi } from "vitest";
import { fireEvent, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MAX_LONG_TEXT_CHARS } from "../../lib/textLimits";
import { render } from "../../test/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { LocationFormDialog } from "./LocationFormDialog";

// A refused save moves focus to Name only when the name is what is refused.
describe("LocationFormDialog with only its notes too long", () => {
  it("leaves focus where it is", async () => {
    const user = userEvent.setup();
    render(
      <CollectionContext.Provider value={{ refresh: vi.fn() } as unknown as CollectionState}>
        <LocationFormDialog open onOpenChange={vi.fn()} />
      </CollectionContext.Provider>,
    );
    await user.type(screen.getByLabelText(/Name/), "Cabin");
    fireEvent.change(screen.getByLabelText("Notes"), {
      target: { value: "x".repeat(MAX_LONG_TEXT_CHARS + 1) },
    });
    const submit = screen.getByRole("button", { name: "Add storage location" });
    await user.click(submit);
    expect(submit).toHaveFocus();
  });
});
