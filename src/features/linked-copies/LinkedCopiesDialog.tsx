import { useState } from "react";
import { Button, Checkbox, ConfirmDialog, Dialog } from "../../components";
import { CancelFirst } from "./CancelFirst";
import { CANNOT_TAKE_BACK } from "./cannotTakeBack";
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
}

const when = (iso?: string) => {
  if (!iso) return "—";
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : date.toLocaleString();
};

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

  if (!state.linked) {
    return (
      <Dialog open={open} onOpenChange={onOpenChange} title="Linked copies" size="md">
        <div className="hd-link-section">
          <p>
            A linked copy lets you work on this collection on a second computer. Each computer keeps
            its own copy, and they pass changes to each other through a folder you choose.
          </p>
          <p>Each copy still opens on one computer at a time.</p>
          <div className="hd-link-actions">
            <Button variant="primary" onClick={onMakeCopy}>
              Make a linked copy…
            </Button>
          </div>
        </div>
      </Dialog>
    );
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange} title="Linked copies" size="lg">
      <div className="hd-link-rows">
        <div className="hd-link-section">
          <h3>This copy</h3>
          <p>{state.name}</p>
          <div className="hd-link-inline">
            <span>Exchange folder:</span>
            {state.exchangeFolder ? (
              <span>{state.exchangeFolder}</span>
            ) : (
              <span>None chosen on this computer</span>
            )}
            <Button size="sm" onClick={onChangeFolder}>
              Change…
            </Button>
          </div>
          <div className="hd-link-inline">
            <span>{`Last exchange: ${when(state.lastExchangeAt)}`}</span>
            <Button size="sm" onClick={onExchangeNow}>
              Exchange now
            </Button>
          </div>
        </div>

        <div className="hd-link-section">
          <h3>Copies</h3>
          <table className="hd-table hd-link-table">
            <thead>
              <tr>
                <th scope="col">Name</th>
                <th scope="col">Made by</th>
                <th scope="col">Last heard from</th>
                <th scope="col">
                  <span className="hd-sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {state.copies.map((copy) => (
                <tr key={copy.id}>
                  <th scope="row">{copy.name}</th>
                  <td>{copy.madeBy ?? "—"}</td>
                  <td>{copy.isThisCopy ? "This copy" : when(copy.heardAt)}</td>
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
          <div className="hd-link-actions">
            <Button onClick={onMakeCopy}>Make a linked copy…</Button>
          </div>
        </div>

        {state.held.length > 0 && (
          <div className="hd-link-section">
            <h3>Files not read yet</h3>
            <ul className="hd-link-list">
              {state.held.map((file) => (
                <li key={`${file.copyId}-${file.number}`}>
                  {file.reason === "predecessor" ? (
                    <>
                      <p>{`A file from ${file.copyName} hasn't arrived (number ${file.number}).`}</p>
                      <div className="hd-link-actions">
                        <Button size="sm" onClick={() => setGivingUp(file)}>
                          Give up on it…
                        </Button>
                      </div>
                    </>
                  ) : (
                    <p>{`Changes from ${file.copyName} can’t be read here yet. Waiting for that copy.`}</p>
                  )}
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

        <div className="hd-link-actions">
          {/* The footer's way in, when no problem row above offers it. */}
          {state.problems.some((p) => p.kind !== "tooMany") && !state.problems.some(comparable) && (
            <Button onClick={() => onCompare("")}>Compare with another copy…</Button>
          )}
          <Button
            variant="danger"
            onClick={() => {
              setSendFirst(true);
              setUnlinking(true);
            }}
          >
            Unlink this copy…
          </Button>
        </div>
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
