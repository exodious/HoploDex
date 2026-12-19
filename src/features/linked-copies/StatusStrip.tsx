import { Button } from "../../components";
import type { LinkState } from "./types";
import "./linked-copies.css";

interface Props {
  state: LinkState;
  onSettle: () => void;
  onReview: () => void;
  onShowChanges: () => void;
  onDismissChanges: () => void;
  onChooseFolder: () => void;
  onOpenLinkedCopies: () => void;
}

/** The strip under the header: the one most urgent thing the link has to say,
 * with its action beside the words (042 FR-019). Nothing for an unlinked
 * collection or when there is nothing to say. */
export function StatusStrip({
  state,
  onSettle,
  onReview,
  onShowChanges,
  onDismissChanges,
  onChooseFolder,
  onOpenLinkedCopies,
}: Props) {
  if (!state.linked) return null;
  const linkedCopies = <Button onClick={onOpenLinkedCopies}>Linked copies…</Button>;
  let words: string;
  let actions: React.ReactNode;
  switch (state.status) {
    case "conflicts":
      words = `${state.conflictCount} ${state.conflictCount === 1 ? "change from another copy conflicts" : "changes from other copies conflict"} with yours. Nothing from other copies is applied until you settle ${state.conflictCount === 1 ? "it" : "them"}.`;
      actions = <Button onClick={onSettle}>Settle…</Button>;
      break;
    case "noticeWaiting":
      words = "A copy is waiting for your answer. Nothing is sent or applied until you answer.";
      actions = <Button onClick={onReview}>Review…</Button>;
      break;
    case "noFolder":
      words = "This computer has no exchange folder yet, so no changes are sent or read.";
      actions = <Button onClick={onChooseFolder}>Choose folder…</Button>;
      break;
    case "folderUnreachable":
      words = "The exchange folder can't be reached. Your changes are kept and sent when it can.";
      actions = linkedCopies;
      break;
    case "problem":
      words = "A copy no longer matches this one, or a problem was found with the link.";
      actions = linkedCopies;
      break;
    case "moveWaiting":
      words = "Waiting for the other copies to accept this one.";
      actions = linkedCopies;
      break;
    case "changed":
      words = "Changes from other copies were applied.";
      actions = (
        <>
          <Button onClick={onShowChanges}>What changed</Button>
          {state.hasSummary && <Button onClick={onDismissChanges}>Dismiss</Button>}
        </>
      );
      break;
    default:
      return null;
  }
  return (
    <div className="hd-link-strip">
      <p role="status" className={state.status === "changed" ? undefined : "hd-link-strip--urgent"}>
        {words}
      </p>
      {actions}
      {state.hasSummary &&
        ["noFolder", "folderUnreachable", "problem", "moveWaiting"].includes(state.status) && (
          <Button onClick={onShowChanges}>What changed</Button>
        )}
    </div>
  );
}
