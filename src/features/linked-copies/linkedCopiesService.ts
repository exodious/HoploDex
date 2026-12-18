import { invoke, listen } from "../../services/tauriClient";
import type { ChosenPath } from "../import-export/types";
import type { SessionScope } from "../session/sessionScope";
import type {
  ChangesSummary,
  Choice,
  Conflict,
  CycleOutcome,
  LinkState,
  NoticeAnswer,
  Picked,
} from "./types";

// Typed wrappers for linked copies on the desktop (042
// contracts/tauri-commands.md). No passphrase and no typed path passes
// through here: the app's own window asks for passphrases, and a folder or
// file is only ever one the person picked, held by the backend under a token.

const picked = (chosen: ChosenPath | null): Picked | null =>
  chosen && { token: chosen.token, label: chosen.path };

export function getLinkState(scope: SessionScope): Promise<LinkState> {
  return scope.invoke<LinkState>("get_link_state");
}

export async function chooseExchangeFolder(scope: SessionScope): Promise<Picked | null> {
  return picked(await scope.invoke<ChosenPath | null>("choose_exchange_folder"));
}

export function setExchangeFolder(scope: SessionScope, token: string): Promise<CycleOutcome> {
  return scope.invoke<CycleOutcome>("set_exchange_folder", { token });
}

export async function chooseLinkDestination(scope: SessionScope): Promise<Picked | null> {
  return picked(await scope.invoke<ChosenPath | null>("choose_link_destination_folder"));
}

export function makeLinkedCopy(
  scope: SessionScope,
  input: { thisName?: string; name: string; destinationToken: string },
): Promise<{ copyId: string }> {
  return scope.invoke("make_linked_copy", {
    thisName: input.thisName,
    newName: input.name,
    destinationToken: input.destinationToken,
  });
}

export function exchangeNow(scope: SessionScope): Promise<CycleOutcome> {
  return scope.invoke<CycleOutcome>("exchange_now");
}

export function listConflicts(scope: SessionScope): Promise<Conflict[]> {
  return scope.invoke<Conflict[]>("list_conflicts");
}

export function settleConflicts(
  scope: SessionScope,
  choices: Record<string, Choice>,
): Promise<CycleOutcome> {
  return scope.invoke<CycleOutcome>("settle_conflicts", { choices });
}

export function answerLinkNotice(
  scope: SessionScope,
  id: string,
  answer: NoticeAnswer,
): Promise<{ offerPassphraseChange: boolean }> {
  return scope.invoke("answer_link_notice", { id, answer });
}

export function removeLinkedCopy(scope: SessionScope, copyId: string): Promise<void> {
  return scope.invoke<void>("remove_linked_copy", { copyId });
}

export function giveUpFile(scope: SessionScope, copyId: string, number: number): Promise<void> {
  return scope.invoke<void>("give_up_file", { copyId, number });
}

export function unlinkCollection(scope: SessionScope, sendFirst: boolean): Promise<void> {
  return scope.invoke<void>("unlink_collection", { sendFirst });
}

/** What the last apply changed, or null once taken or dismissed. */
export function takeChangesSummary(scope: SessionScope): Promise<ChangesSummary | null> {
  return scope.invoke<ChangesSummary | null>("take_changes_summary");
}

export function dismissChangesSummary(scope: SessionScope): Promise<void> {
  return scope.invoke<void>("dismiss_changes_summary");
}

/** Tells the backend a record form is open, so incoming changes wait (042 FR-007). */
export function setRecordFormOpen(scope: SessionScope, open: boolean): Promise<void> {
  return scope.invoke<void>("set_record_form_open", { open });
}

/** No session: the copy to move isn't open. The passphrase is asked in the native window. */
export function moveLinkedCopyHere(path: string): Promise<{ moved: true }> {
  return invoke<{ moved: true }>("move_linked_copy_here", { path });
}

export async function chooseOtherCopyFile(scope: SessionScope): Promise<Picked | null> {
  return picked(await scope.invoke<ChosenPath | null>("choose_other_copy_file"));
}

export function compareOtherCopy(scope: SessionScope, token: string): Promise<Conflict[]> {
  return scope.invoke<Conflict[]>("compare_other_copy", { token });
}

export async function applyOtherCopy(
  scope: SessionScope,
  choices: Record<string, Choice>,
): Promise<number> {
  return (await scope.invoke<{ applied: number }>("apply_other_copy", { choices })).applied;
}

export function discardOtherCopy(scope: SessionScope): Promise<void> {
  return scope.invoke<void>("discard_other_copy");
}

/** The status the strip shows may have changed. */
export function onLinkStatus(handler: () => void): () => void {
  return listen("link:status", handler);
}

/** Changes from another copy were applied: lists and open records are stale. */
export function onCollectionChanged(handler: () => void): () => void {
  return listen("collection:changed", handler);
}

/** A screen lock or a sleep dropped the held comparison with another copy. */
export function onCompareEnded(handler: () => void): () => void {
  return listen("compare:ended", handler);
}
