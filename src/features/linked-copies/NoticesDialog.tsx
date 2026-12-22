import { useState } from "react";
import { Button, ConfirmDialog, Dialog } from "../../components";
import { CancelFirst } from "./CancelFirst";
import { CANNOT_TAKE_BACK } from "./cannotTakeBack";
import { readOnly } from "./readOnly";
import type { LinkNotice, NoticeAnswer } from "./types";
import "./linked-copies.css";

interface Props {
  open: boolean;
  notices: LinkNotice[];
  onAnswer: (id: string, answer: NoticeAnswer) => void | Promise<unknown>;
  onOpenChange: (open: boolean) => void;
}

const WHAT: Record<LinkNotice["kind"], string> = {
  made: "is a new copy",
  opened: "was opened for the first time",
  moved: "moved to another computer",
  removed: "was removed by the copy that sent this",
  left: "left the link",
  tampering: "sent changes that don't add up",
};

const when = (iso: string) => {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : date.toLocaleString();
};

/** Which answers the core allows for a kind (041 FR-036); a kind that needs
 * none is only shown. */
function answersFor(notice: LinkNotice): NoticeAnswer[] {
  if (!notice.needsAnswer) return [];
  switch (notice.kind) {
    case "tampering":
      return ["remove", "removeWithMaker"];
    case "moved":
    case "removed":
      return ["accept", "remove"];
    default:
      return ["accept", "remove", "removeWithMaker"];
  }
}

/** Every notice is answered by the person; nothing is answered for them (042
 * FR-012). Names and dates are the sending copy's text, shown as text. */
export function NoticesDialog({ open, notices, onAnswer, onOpenChange }: Props) {
  const [removing, setRemoving] = useState<{
    notice: LinkNotice;
    answer: "remove" | "removeWithMaker";
  } | null>(null);
  // What waits first, then the openings and departures that are only read; an
  // answered notice of another kind isn't listed again (042 FR-012).
  const waiting = notices.filter((notice) => notice.needsAnswer);
  const listed = [...waiting, ...notices.filter((notice) => readOnly(notice))];
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Notices"
      description={waiting.length > 0 ? "Nothing is sent or applied until you answer." : undefined}
      size="md"
    >
      <ul className="hd-link-list">
        {listed.map((notice) => (
          <li key={notice.id}>
            <p>
              <strong>{notice.about}</strong> {WHAT[notice.kind]}
            </p>
            <p>
              {`${notice.by} says this was ${when(notice.at)}. First heard of here ${when(notice.receivedAt)}.`}
            </p>
            <div className="hd-link-actions">
              {answersFor(notice).map((answer) =>
                answer === "accept" ? (
                  <Button key={answer} onClick={() => void onAnswer(notice.id, "accept")}>
                    Accept
                  </Button>
                ) : (
                  <Button key={answer} onClick={() => setRemoving({ notice, answer })}>
                    {answer === "remove" ? "Remove…" : "Remove it and the copy that made it…"}
                  </Button>
                ),
              )}
            </div>
          </li>
        ))}
      </ul>
      <p className="hd-field__hint">
        Names and dates here are only what that copy claims. HoploDex can't check them.
      </p>
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(next) => !next && setRemoving(null)}
        title={removing?.answer === "removeWithMaker" ? "Remove both copies?" : "Remove?"}
        description={`Nothing more from it is applied. ${CANNOT_TAKE_BACK}`}
        confirmLabel="Remove"
        onConfirm={() => (removing ? onAnswer(removing.notice.id, removing.answer) : undefined)}
      >
        <CancelFirst />
      </ConfirmDialog>
    </Dialog>
  );
}
