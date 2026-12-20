import type { Conflict, LinkNotice, LinkState } from "./types";

// 042: made-up data shared by the linked-copies component tests.

export function linkState(over: Partial<LinkState> = {}): LinkState {
  return {
    linked: true,
    name: "Home desktop",
    exchangeFolder: "D:\\HoploDex exchange",
    status: "none",
    conflictCount: 0,
    copies: [
      {
        id: "c1",
        name: "Home desktop",
        madeBy: undefined,
        madeAt: "2026-12-12T09:00:00Z",
        firstOpenedAt: "2026-12-12T09:00:00Z",
        heardAt: undefined,
        state: "linked",
        isThisCopy: true,
      },
      {
        id: "c2",
        name: "Study laptop",
        madeBy: "Home desktop",
        madeAt: "2026-12-12T09:00:00Z",
        firstOpenedAt: "2026-12-13T09:00:00Z",
        heardAt: "2026-12-17T08:58:00Z",
        state: "linked",
        isThisCopy: false,
      },
    ],
    notices: [],
    problems: [],
    held: [],
    refused: [],
    lastExchangeAt: "2026-12-17T08:58:00Z",
    hasSummary: false,
    ...over,
  };
}

export function notice(over: Partial<LinkNotice> = {}): LinkNotice {
  return {
    id: "n1",
    kind: "made",
    about: "Garage laptop",
    by: "Study laptop",
    at: "2026-12-16T10:00:00Z",
    receivedAt: "2026-12-17T08:00:00Z",
    needsAnswer: true,
    ...over,
  };
}

export function conflict(over: Partial<Conflict> = {}): Conflict {
  return {
    key: "k1",
    kind: "firearm",
    uid: "u1",
    fieldGroup: "notes",
    from: "Study laptop",
    label: "Glock 19",
    mine: "Range gun",
    theirs: "Carry gun",
    choices: [
      { value: "mine", label: "Keep mine" },
      { value: "theirs", label: "Take theirs" },
    ],
    ...over,
  };
}
