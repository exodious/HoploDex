import { createContext, useContext } from "react";

/** Where a record page was reached from (specs/006-accessory-links): a list
 * page, or for a record reached through a mount the record it was reached
 * from. "Back" returns there. */
export type RecordFrom = "accessories" | "collection" | "insurance" | "firearm" | "accessory";

export type Route =
  | { page: "collection" }
  | { page: "accessories" }
  | { page: "locations" }
  | { page: "insurance" }
  /** 030: opening it starts a new slideshow; going back to it resumes one. */
  | { page: "slideshow" }
  /** 036: the audit of a list's records, shown as each one's page under a bar; opening it
   * resumes the held run, or starts one the list page has just made. */
  | { page: "audit"; kind: "firearm" | "accessory" }
  | { page: "policy"; id: number }
  | { page: "firearm"; id: number; from: RecordFrom }
  | { page: "accessory"; id: number; from: RecordFrom };

/** Dialogs the app shell owns, so any page can open them. */
export type ShellDialog = "addFirearm" | "addAccessory" | "import" | "export" | "linkedCopies";

/** Where "back" goes from the current page, and what to call it. */
export interface BackTarget {
  label: string;
  go: () => void;
}

export interface Navigation {
  route: Route;
  /** Jumps to a top-level page (the tabs, the brand): forgets any back trail. */
  navigate: (route: Route) => void;
  /** Follows a link: the page being left stays reachable through `back`, unless
   * the link leads to a page already on the trail, which counts as going back to it. */
  open: (route: Route) => void;
  /** Null when there is nothing to go back to. */
  back: BackTarget | null;
  openDialog: (dialog: ShellDialog) => void;
}

export const NavigationContext = createContext<Navigation>({
  route: { page: "collection" },
  navigate: () => {},
  open: () => {},
  back: null,
  openDialog: () => {},
});

export function useNavigation(): Navigation {
  return useContext(NavigationContext);
}
