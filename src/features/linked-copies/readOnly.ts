import type { LinkNotice } from "./types";

/** The kinds listed for reading once they need no answer. */
export const readOnly = (notice: LinkNotice) =>
  !notice.needsAnswer && (notice.kind === "opened" || notice.kind === "left");
