import { useState } from "react";
import { Button, Checkbox, ConfirmDialog, Dialog } from "../../components";
import { CancelFirst } from "./CancelFirst";
import { CANNOT_TAKE_BACK } from "./cannotTakeBack";
import { readOnly } from "./readOnly";
import type { HeldFile, LinkState } from "./types";
import "./linked-copies.css";

interface Props {
  open: boolean;
  state: LinkState;
  onOpenChange: (open: boolean) => void;
  onExchangeNow: () => void;
  onChangeFolder: () => void;
  onMakeCopy: () => void;
  onRemove: (copyId: string) => void | Promise<unknown>;
  onGiveUp: (copyId: string, number: number) => void | Promise<unknown>;
  onUnlink: (input: { sendFirst: boolean }) => void | Promise<unknown>;
  onCompare: (copyId: string) => void;
  onNotices?: () => void;
}

/** A date, with its time for what happens often. */
const when = (iso?: string, time = false) => {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString(undefined, {
    dateStyle: "medium",
    ...(time && { timeStyle: "short" }),
  });
};

const BADGES = { left: "Left", removed: "Removed" } as const;

/** A value in the list of copies, with its label for when the columns stack. */
function Cell({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <td>
      <span className="hd-link-cell-label">{label} </span>
      {children}
    </td>
  );
}

const PROBLEMS = {
  mismatch: "doesn't match this collection",
  numbering: "has files out of order",
  tampering: "sent changes that don't add up",
} as const;

/** Everything about the link in one place (042 FR-001): this copy, its
 * exchange folder, the other copies, what never arrived, and what is wrong.
 * An unlinked collection shows only an explanation and how to start. */
export function LinkedCopiesDialog({
  open,
  state,
  onOpenChange,
  onExchangeNow,
  onChangeFolder,
  onMakeCopy,
  onRemove,
  onGiveUp,
  onUnlink,
  onCompare,
  onNotices,
}: Props) {
  const [removing, setRemoving] = useState<string | null>(null);
  const [givingUp, setGivingUp] = useState<HeldFile | null>(null);
  const [unlinking, setUnlinking] = useState(false);
  const [sendFirst, setSendFirst] = useState(true);
  const others = state.copies.filter((copy) => !copy.isThisCopy && copy.state === "linked");
  const removed = state.copies.find((copy) => copy.id === removing);
  const comparable = (problem: LinkState["problems"][number]) =>
    (problem.kind === "mismatch" || problem.kind === "numbering" || problem.kind === "tampering") &&
    !!problem.copyId;
  const missing = state.held.filter((file) => file.reason === "predecessor");
  const unread = state.held.filter((file) => file.reason !== "predecessor");

  if (!state.linked) {
    return (
      <Dialog
        open={open}
        onOpenChange={onOpenChange}
        title="Linked copies"
        size="md"
        footer={
          <>
            <Button onClick={() => onOpenChange(false)}>Close</Button>
            <Button variant="primary" icon="plus" onClick={onMakeCopy}>
              Make a linked copy…
            </Button>
          </>
        }
      >
        <div className="hd-link-section">
          <p>
            This collection is not linked. Link it to work on a copy on another computer: each
            computer keeps its own copy, and they pass their changes to each other through a folder
            both can reach. Nobody opens the database over a network or a slow connection.
          </p>
          <p>
            If you only share one file between computers, nothing here changes: it still opens on
            one computer at a time.
          </p>
        </div>
      </Dialog>
    );
  }

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Linked copies"
      size="lg"
      footer={
        <>
          <Button
            variant="danger"
            className="hd-link-footer__start"
            onClick={() => {
              setSendFirst(true);
              setUnlinking(true);
            }}
          >
            Unlink this copy…
          </Button>
          {/* The footer's way in, when no problem row above offers it. */}
          {state.problems.some((p) => p.kind !== "tooMany") && !state.problems.some(comparable) && (
            <Button onClick={() => onCompare("")}>Compare with another copy…</Button>
          )}
          <Button variant="primary" onClick={() => onOpenChange(false)}>
            Close
          </Button>
        </>
      }
    >
      <div className="hd-link-rows">
        <div className="hd-link-section">
          <h3>This copy</h3>
          <dl className="hd-link-facts">
            <dt>Name</dt>
            <dd>{state.name}</dd>
            <dt>Exchange folder</dt>
            <dd>
              <span>{state.exchangeFolder ?? "None chosen on this computer"}</span>
              <Button size="sm" onClick={onChangeFolder}>
                Change…
              </Button>
            </dd>
            <dt>Last exchange</dt>
            <dd>
              <span>{when(state.lastExchangeAt, true)}</span>
              <Button size="sm" icon="revert" onClick={onExchangeNow}>
                Exchange now
              </Button>
            </dd>
          </dl>
        </div>

        <div className="hd-link-section">
          <div className="hd-link-record__head">
            <h3>Copies</h3>
            <Button size="sm" icon="plus" onClick={onMakeCopy}>
              Make a linked copy…
            </Button>
          </div>
          <table className="hd-table hd-link-table hd-link-copies">
            <thead>
              <tr>
                <th scope="col">Name</th>
                <th scope="col">Made</th>
                <th scope="col">First opened</th>
                <th scope="col">Last moved</th>
                <th scope="col">Last heard from</th>
                <th scope="col">
                  <span className="hd-sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {state.copies.map((copy) => (
                <tr key={copy.id}>
                  <th scope="row">
                    <span>{copy.name}</span>
                    {copy.isThisCopy && <span className="hd-badge hd-badge--info">This copy</span>}
                    {copy.state !== "linked" && (
                      <span className="hd-badge hd-badge--neutral">{BADGES[copy.state]}</span>
                    )}
                  </th>
                  <Cell label="Made">
                    {copy.madeBy ? `by ${copy.madeBy}, ${when(copy.madeAt)}` : "—"}
                  </Cell>
                  {/* The copy linking started on was opened when it was made. */}
                  <Cell label="First opened">
                    {when(copy.firstOpenedAt ?? (copy.madeBy ? undefined : copy.madeAt))}
                  </Cell>
                  <Cell label="Last moved">{when(copy.movedAt)}</Cell>
                  <Cell label="Last heard from">
                    {copy.isThisCopy ? "—" : when(copy.heardAt, true)}
                  </Cell>
                  <td>
                    {!copy.isThisCopy && copy.state === "linked" && (
                      <Button size="sm" onClick={() => setRemoving(copy.id)}>
                        Remove…
                      </Button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <p>
            A copy that stays away keeps its waiting files in the folder until it returns or you
            remove it.
          </p>
          {onNotices && state.notices.some((n) => n.needsAnswer || readOnly(n)) && (
            <div className="hd-link-actions">
              <Button onClick={onNotices}>Notices…</Button>
            </div>
          )}
        </div>

        <div className="hd-link-section">
          <h3>
            Files that haven't arrived<span className="hd-sr-only"> — </span>
          </h3>
          {missing.length === 0 ? (
            <p>None.</p>
          ) : (
            <ul className="hd-link-list">
              {missing.map((file) => (
                <li key={`${file.copyId}-${file.number}`}>
                  <p>{`A file from ${file.copyName} hasn't arrived (number ${file.number}).`}</p>
                  <div className="hd-link-actions">
                    <Button size="sm" onClick={() => setGivingUp(file)}>
                      Give up on it…
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>

        {unread.length > 0 && (
          <div className="hd-link-section">
            <h3>Files not read yet</h3>
            <ul className="hd-link-list">
              {unread.map((file) => (
                <li key={`${file.copyId}-${file.number}`}>
                  <p>{`Changes from ${file.copyName} can’t be read here yet. Waiting for that copy.`}</p>
                </li>
              ))}
            </ul>
          </div>
        )}

        {state.refused.length > 0 && (
          <div className="hd-link-section">
            <h3>Files that couldn't be read</h3>
            <ul className="hd-link-list">
              {state.refused.map((file, index) => (
                <li key={index}>
                  <p>{`${file.file}: ${REFUSED[file.reason]}`}</p>
                </li>
              ))}
              {(state.refusedMore ?? 0) > 0 && (
                <li>
                  <p>{`And ${state.refusedMore} more.`}</p>
                </li>
              )}
            </ul>
          </div>
        )}

        {state.problems.length > 0 && (
          <div className="hd-link-section">
            <h3>Problems</h3>
            <ul className="hd-link-list">
              {state.problems.map((problem, index) => (
                <li key={index}>
                  {problem.kind === "leftOut" ? (
                    <p>Some changes were left out of what other copies read.</p>
                  ) : problem.kind === "tooMany" ? (
                    <p>
                      There are too many files in the exchange folder to read them all. Remove the
                      ones that don't belong there, or remove a copy that is no longer used.
                    </p>
                  ) : (
                    <p>{`${problem.copy ?? "A copy"} ${PROBLEMS[problem.kind]}.`}</p>
                  )}
                  {comparable(problem) && (
                    <div className="hd-link-actions">
                      <Button size="sm" onClick={() => onCompare(problem.copyId!)}>
                        Compare with another copy…
                      </Button>
                    </div>
                  )}
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>

      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(next) => !next && setRemoving(null)}
        title="Remove this copy?"
        description={`${removed?.name ?? "This copy"} stops taking part. Use this for a copy that is lost or no longer used. ${CANNOT_TAKE_BACK}`}
        confirmLabel="Remove"
        onConfirm={() => (removing ? onRemove(removing) : undefined)}
      />
      <ConfirmDialog
        open={givingUp !== null}
        onOpenChange={(next) => !next && setGivingUp(null)}
        title="Give up on this file?"
        description="Only do this if the file is gone for good. What it held is not applied here."
        confirmLabel="Give up"
        onConfirm={() => (givingUp ? onGiveUp(givingUp.copyId, givingUp.number) : undefined)}
      />
      <ConfirmDialog
        open={unlinking}
        onOpenChange={setUnlinking}
        title="Unlink this copy?"
        description={
          others.length === 0
            ? "This is the last copy, so every file of the link in the folder is securely deleted. The collection itself stays as it is."
            : "This computer stops exchanging changes. Other copies keep working, and the collection stays as it is."
        }
        confirmLabel="Unlink"
        onConfirm={() => onUnlink({ sendFirst })}
      >
        <CancelFirst />
        <Checkbox
          label="Send my unsent changes first"
          checked={sendFirst}
          onCheckedChange={setSendFirst}
        />
      </ConfirmDialog>
    </Dialog>
  );
}

const REFUSED = {
  damaged: "damaged",
  signature: "not signed by a known copy",
  otherLink: "belongs to another link",
  newer: "written by a newer version of HoploDex",
} as const;
