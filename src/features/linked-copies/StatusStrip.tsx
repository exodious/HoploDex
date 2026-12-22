import { Button, Icon } from "../../components";
import type { IconName } from "../../components";
import type { LinkState } from "./types";
import "./linked-copies.css";

interface Props {
  state: LinkState;
  onSettle: () => void;
  onReview: () => void;
  onShowChanges: () => void;
  onDismissChanges: () => void;
  onChooseFolder: () => void;
  onTryAgain?: () => void;
  onOpenLinkedCopies: () => void;
  /** Not read yet: the empty live region only. */
  loading?: boolean;
}

const WAIT = "Nothing is sent or applied until you answer.";

/** What waits for an answer, counted per copy: the two notices that contradict
 * each other are one question (042 FR-019). */
function question(state: LinkState): [string, string?] {
  const waiting = state.notices.filter((notice) => notice.needsAnswer);
  const copies = new Set(waiting.map((notice) => notice.aboutId ?? notice.about));
  if (copies.size > 1) return [`${copies.size} notices are waiting for your answer.`, WAIT];
  const notice = waiting.find((n) => n.kind === "tampering") ?? waiting[0];
  switch (notice?.kind) {
    case "tampering":
      return [`“${notice.about}” sent changes that don't add up.`, WAIT];
    case "made":
      return [`A new copy, “${notice.about}”, wants to join this collection.`, WAIT];
    case "moved":
      return [`“${notice.about}” moved to another computer.`, WAIT];
    case "removed":
      return [`“${notice.by}” wants to remove “${notice.about}” from this collection.`, WAIT];
    default:
      return ["A copy is waiting for your answer.", WAIT];
  }
}

function applied(state: LinkState) {
  const counts = state.applied;
  const from = counts?.from ? `“${counts.from}”` : "other copies";
  const said = counts
    ? (
        [
          [counts.new, "new"],
          [counts.changed, "changed"],
          [counts.deleted, "deleted"],
        ] as const
      )
        .filter(([n]) => n > 0)
        .map(([n, what]) => `${n} ${what}`)
        .join(", ")
    : "";
  return `Changes from ${from} were applied${said ? `: ${said}` : ""}.`;
}

/** The strip under the header: the one most urgent thing the link has to say,
 * with its action beside the words (042 FR-019). Its live region is there
 * before there is anything to say, so that the first message is announced.
 * Nothing for an unlinked collection. */
export function StatusStrip({
  state,
  onSettle,
  onReview,
  onShowChanges,
  onDismissChanges,
  onChooseFolder,
  onTryAgain,
  onOpenLinkedCopies,
  loading,
}: Props) {
  if (!state.linked && !loading) return null;
  const linkedCopies = <Button onClick={onOpenLinkedCopies}>Linked copies…</Button>;
  let words: [string, string?] | null = null;
  let tone: "warn" | "alert" | "ok" | "info" = "warn";
  let actions: React.ReactNode = null;
  const n = state.conflictCount;
  switch (state.status) {
    case "conflicts":
      words = [
        `${n} ${n === 1 ? "change from another copy conflicts" : "changes from other copies conflict"} with yours.`,
        `Nothing from other copies is applied until you settle ${n === 1 ? "it" : "them"}. You can keep working.`,
      ];
      actions = (
        <Button variant="primary" onClick={onSettle}>
          Settle…
        </Button>
      );
      break;
    case "noticeWaiting":
      words = question(state);
      tone = "alert";
      actions = (
        <Button variant="primary" onClick={onReview}>
          Review…
        </Button>
      );
      break;
    case "noFolder":
      words = ["Choose the folder this copy exchanges changes through."];
      actions = <Button onClick={onChooseFolder}>Choose folder…</Button>;
      break;
    case "folderUnreachable":
      words = ["Can't reach the exchange folder; your changes wait."];
      actions = (
        <>
          <Button onClick={onTryAgain}>Try again</Button>
          {linkedCopies}
        </>
      );
      break;
    case "problem":
      words = ["A copy no longer matches this one, or a problem was found with the link."];
      actions = linkedCopies;
      break;
    case "moveWaiting":
      words = ["Waiting for the other copies to accept this one."];
      tone = "info";
      actions = linkedCopies;
      break;
    case "changed":
      words = [applied(state)];
      tone = "ok";
      actions = (
        <>
          <Button onClick={onShowChanges}>What changed</Button>
          {state.hasSummary && (
            <Button
              variant="ghost"
              icon="close"
              aria-label="Dismiss"
              title="Dismiss"
              onClick={onDismissChanges}
            />
          )}
        </>
      );
      break;
  }
  const icons = { warn: "alert", alert: "shield", ok: "check", info: "clock" } as const;
  const icon: IconName = icons[tone];
  return (
    <div className={words ? `hd-link-strip hd-link-strip--${tone}` : undefined}>
      {words && <Icon name={icon} />}
      <p role="status">
        {words && <strong>{words[0]}</strong>}
        {words?.[1] ? ` ${words[1]}` : null}
      </p>
      {actions}
      {state.hasSummary &&
        ["noFolder", "folderUnreachable", "problem", "moveWaiting"].includes(state.status) && (
          <Button onClick={onShowChanges}>What changed</Button>
        )}
    </div>
  );
}
