// Mirrors specs/042-linked-copies-desktop/contracts/tauri-commands.md. Every
// name here (copies, records, messages) was written by a copy of the
// collection, so it is shown as text only (042 FR-016).

/** What the strip under the header says, most urgent first (042 FR-019). */
export type LinkStatus =
  | "none"
  | "noticeWaiting"
  | "conflicts"
  | "noFolder"
  | "folderUnreachable"
  | "problem"
  | "moveWaiting"
  | "changed";

export interface LinkCopy {
  id: string;
  name: string;
  madeBy?: string;
  madeAt: string;
  firstOpenedAt?: string;
  movedAt?: string;
  heardAt?: string;
  state: "linked" | "left" | "removed";
  isThisCopy: boolean;
}

export type LinkNoticeKind = "made" | "opened" | "moved" | "removed" | "left" | "tampering";

export interface LinkNotice {
  id: string;
  kind: LinkNoticeKind;
  about: string;
  aboutId?: string;
  by: string;
  name?: string;
  at: string;
  receivedAt: string;
  needsAnswer: boolean;
}

export interface LinkProblem {
  kind: "mismatch" | "numbering" | "tampering" | "leftOut" | "tooMany";
  copy?: string;
  copyId?: string;
}

export interface HeldFile {
  copyId: string;
  copyName: string;
  number: number;
  reason: "predecessor" | "key";
}

export interface RefusedFile {
  file: string;
  reason: "damaged" | "signature" | "otherLink" | "newer";
}

export interface LinkState {
  linked: boolean;
  name?: string;
  exchangeFolder?: string;
  status: LinkStatus;
  conflictCount: number;
  copies: LinkCopy[];
  notices: LinkNotice[];
  problems: LinkProblem[];
  held: HeldFile[];
  refused: RefusedFile[];
  /** Refused files beyond the ones listed. */
  refusedMore?: number;
  lastExchangeAt?: string;
  hasSummary: boolean;
  /** The applied records counted, and their sender when there is only one. */
  applied?: { from?: string; new: number; changed: number; deleted: number };
  /** What applies along with a settle, needing no choice. */
  otherChanges?: ChangesSummary;
}

export type Choice = "mine" | "theirs";

/** One row of Settle conflicts, or of a comparison with another copy. */
export interface Conflict {
  key: string;
  kind: string;
  uid: string;
  fieldGroup: string;
  /** The words for `fieldGroup`, always sent by the backend. */
  groupLabel?: string;
  from: string;
  label?: string;
  mine?: string;
  theirs?: string;
  /** The save rule's message, when the other copy's change was refused. */
  refusal?: string;
  choices: { value: Choice; label: string }[];
}

export interface SummaryLine {
  label: string;
  groups: string[];
  from: string;
  /** The other copies that changed the same record. */
  alsoFrom?: string[];
}

export interface ChangesSummary {
  /** Empty for changes not yet applied. */
  at?: string;
  new: SummaryLine[];
  changed: SummaryLine[];
  deleted: SummaryLine[];
}

export type NoticeAnswer = "accept" | "remove" | "removeWithMaker";

export interface CycleOutcome {
  result:
    | "nothing"
    | "applied"
    | "conflicts"
    | "noticeWaiting"
    | "noFolder"
    | "folderUnreachable"
    | "deferred"
    | "busy";
  written: number;
  /** A settle applied nothing because something arrived. */
  arrived?: boolean;
}

/** A file or folder the person picked, with the words to show for it. */
export interface Picked {
  token: string;
  label: string;
}
