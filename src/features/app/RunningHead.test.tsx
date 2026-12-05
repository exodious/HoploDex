import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import {
  observedMargins,
  observedTargets,
  scrollAnchorTo,
  stubIntersectionObserver,
} from "../../test/intersectionObserver";
import { NavigationContext } from "./navigation";
import type { Navigation } from "./navigation";
import { RunningHead } from "./RunningHead";
import { render } from "../../test/sessionScope";

const goBack = vi.fn();
const navigation: Navigation = {
  route: { page: "firearm", id: 1, from: "collection" },
  navigate: () => {},
  open: () => {},
  back: { label: "Collection", go: goBack },
  openDialog: () => {},
};

function Page() {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <>
      <header ref={setAnchor}>
        <h1 id="page-heading" tabIndex={-1}>
          Colt Python
        </h1>
      </header>
      <RunningHead
        anchor={anchor}
        headingId="page-heading"
        title="Colt Python"
        stamp="V1"
        actions={<button type="button">Edit</button>}
      />
    </>
  );
}

function renderPage() {
  render(
    <NavigationContext.Provider value={navigation}>
      <Page />
    </NavigationContext.Provider>,
  );
}

describe("RunningHead", () => {
  beforeEach(() => {
    goBack.mockReset();
    stubIntersectionObserver();
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    document.documentElement.style.removeProperty("--topbar-height");
  });

  it("stays out of the way while the page's heading is in view", () => {
    renderPage();
    expect(observedTargets()[0]?.tagName).toBe("HEADER");
    scrollAnchorTo(400);
    expect(screen.queryByRole("button", { name: /back to top/ })).not.toBeInTheDocument();
  });

  it("pins the way back, the name and the actions once the heading scrolls away", async () => {
    const user = userEvent.setup();
    renderPage();
    scrollAnchorTo(-200);

    expect(screen.getByRole("button", { name: /Colt Python.*V1.*back to top/ })).toBeVisible();
    expect(screen.getByRole("button", { name: "Edit" })).toBeVisible();
    const back = screen.getByRole("button", { name: /Collection/ });
    expect(back).toHaveAttribute("aria-keyshortcuts", "Escape");
    await user.click(back);
    expect(goBack).toHaveBeenCalled();

    scrollAnchorTo(300);
    expect(screen.queryByRole("button", { name: /back to top/ })).not.toBeInTheDocument();
  });

  it("returns to the top and puts focus on the page's heading", async () => {
    const user = userEvent.setup();
    renderPage();
    scrollAnchorTo(-200);

    await user.click(screen.getByRole("button", { name: /back to top/ }));
    expect(window.scrollTo).toHaveBeenCalledWith(expect.objectContaining({ top: 0 }));
    expect(screen.getByRole("heading", { name: "Colt Python" })).toHaveFocus();
  });

  // 033 FR-008: a zoom step that takes the window below 50em gives the top bar
  // its second row, so the edge the heading passes under moves down.
  it("measures from the top bar's new edge after a zoom step changes its height", () => {
    renderPage();
    expect(observedMargins()).toEqual(["-56px 0px 0px 0px"]);

    document.documentElement.style.setProperty("--topbar-height", "96px");
    act(() => {
      window.dispatchEvent(new Event("resize"));
    });

    expect(observedMargins()).toEqual(["-96px 0px 0px 0px"]);
    expect(observedTargets()[0]?.tagName).toBe("HEADER");
  });
});
