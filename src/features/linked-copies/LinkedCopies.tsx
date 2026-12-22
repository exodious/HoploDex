import { useCallback, useContext, useEffect, useState } from "react";
import { useToast } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { CollectionContext } from "../app/collectionStore";
import { useSessionScope } from "../session/sessionScope";
import { ChangesSummaryDialog } from "./ChangesSummaryDialog";
import { CompareOtherCopyDialog } from "./CompareOtherCopyDialog";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { MakeLinkedCopyForm } from "./MakeLinkedCopyForm";
import { NoticesDialog } from "./NoticesDialog";
import { SettleConflictsDialog } from "./SettleConflictsDialog";
import { StatusStrip } from "./StatusStrip";
import * as service from "./linkedCopiesService";
import type { ChangesSummary, Conflict, LinkState } from "./types";

type Shown = "settle" | "notices" | "changes" | "make" | "compare" | null;

interface Props {
  /** The Linked copies dialog (the Database menu opens it). */
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

const said = (e: unknown, fallback: string) =>
  e instanceof CommandFailure || e instanceof Error ? e.message : fallback;

/** The strip under the header and every dialog of linked copies (042). It reads
 * the state the backend derived, and again whenever `link:status` says it may
 * have changed; a collection the backend says is unlinked shows nothing. */
export function LinkedCopies({ open, onOpenChange }: Props) {
  const scope = useSessionScope();
  const collection = useContext(CollectionContext);
  const notify = useToast();
  const [state, setState] = useState<LinkState | null>(null);
  const [shown, setShown] = useState<Shown>(null);
  const [conflicts, setConflicts] = useState<Conflict[]>([]);
  const [refusedAgain, setRefusedAgain] = useState(false);
  const [arrived, setArrived] = useState(false);
  const [summary, setSummary] = useState<ChangesSummary | null>(null);
  const [compareWith, setCompareWith] = useState<string | null>(null);
  const [others, setOthers] = useState<ChangesSummary>();

  const reload = useCallback(async () => {
    try {
      setState(await service.getLinkState(scope));
    } catch {
      // A scope that ended, or a collection with nothing to show.
    }
  }, [scope]);

  useEffect(() => {
    void reload();
    const stopStatus = service.onLinkStatus(() => void reload());
    const stopChanged = service.onCollectionChanged(() => {
      void collection?.refresh();
      void reload();
    });
    // The backend dropped the comparison (a screen lock or a sleep): the dialog
    // would only hold rows that can no longer be applied.
    const stopCompare = service.onCompareEnded(() =>
      setShown((now) => (now === "compare" ? null : now)),
    );
    return () => {
      stopStatus();
      stopChanged();
      stopCompare();
    };
  }, [reload, collection]);

  useEffect(() => {
    if (open) void reload();
  }, [open, reload]);

  // While the list is on the screen, what a later apply adds joins it, so
  // Dismiss clears nothing unseen (042 FR-010).
  useEffect(() => {
    if (shown !== "changes") return;
    const again = () =>
      void service.takeChangesSummary(scope).then(
        (found) => found && setSummary(found),
        () => {},
      );
    again();
    const stops = [service.onLinkStatus(again), service.onCollectionChanged(again)];
    return () => stops.forEach((stop) => stop());
  }, [shown, scope]);

  async function attempt(action: () => Promise<unknown>, failure: string) {
    try {
      await action();
    } catch (e) {
      notify(said(e, failure));
    }
    await reload();
  }

  async function chooseFolder() {
    await attempt(async () => {
      const picked = await service.chooseExchangeFolder(scope);
      if (picked) await service.setExchangeFolder(scope, picked.token);
    }, "The folder couldn't be used.");
  }

  async function showSettle() {
    try {
      setConflicts(await service.listConflicts(scope));
      // Read after the rows, so what is shown is never older than what a
      // settle is checked against (042 FR-009).
      setOthers((await service.getLinkState(scope)).otherChanges);
      setRefusedAgain(false);
      setShown("settle");
    } catch (e) {
      notify(said(e, "The conflicts couldn't be listed."));
    }
  }

  async function showChanges() {
    try {
      const found = await service.takeChangesSummary(scope);
      if (found) {
        setSummary(found);
        setShown("changes");
      }
    } catch (e) {
      notify(said(e, "The changes couldn't be listed."));
    }
  }

  async function dismissChanges() {
    setShown(null);
    await attempt(() => service.dismissChangesSummary(scope), "The list couldn't be dismissed.");
    // The strip and its buttons have gone: focus goes to the page (042 FR-019).
    document.querySelector("main")?.focus();
  }

  if (state && !state.linked && !open && shown === null) return null;
  const linkState: LinkState = state ?? {
    linked: false,
    status: "none",
    conflictCount: 0,
    copies: [],
    notices: [],
    problems: [],
    held: [],
    refused: [],
    hasSummary: false,
  };
  return (
    <>
      <StatusStrip
        state={linkState}
        loading={!state}
        onSettle={() => void showSettle()}
        onReview={() => setShown("notices")}
        onShowChanges={() => void showChanges()}
        onDismissChanges={() => void dismissChanges()}
        onChooseFolder={() => void chooseFolder()}
        onTryAgain={() => void attempt(() => service.exchangeNow(scope), "Couldn't exchange.")}
        onOpenLinkedCopies={() => onOpenChange(true)}
      />
      <LinkedCopiesDialog
        open={open}
        state={linkState}
        onOpenChange={onOpenChange}
        onExchangeNow={() => void attempt(() => service.exchangeNow(scope), "Couldn't exchange.")}
        onChangeFolder={() => void chooseFolder()}
        onMakeCopy={() => {
          onOpenChange(false);
          setShown("make");
        }}
        onRemove={(id) =>
          attempt(() => service.removeLinkedCopy(scope, id), "The copy couldn't be removed.")
        }
        onGiveUp={(id, number) =>
          attempt(() => service.giveUpFile(scope, id, number), "That couldn't be given up on.")
        }
        onUnlink={({ sendFirst }) =>
          attempt(() => service.unlinkCollection(scope, sendFirst), "It couldn't be unlinked.")
        }
        onNotices={() => {
          onOpenChange(false);
          setShown("notices");
        }}
        onCompare={(id) => {
          onOpenChange(false);
          setCompareWith(id);
          setShown("compare");
        }}
      />
      <SettleConflictsDialog
        open={shown === "settle"}
        conflicts={conflicts}
        others={others}
        refusedAgain={refusedAgain}
        arrived={arrived}
        onOpenChange={(next) => !next && setShown(null)}
        onApply={async (choices) => {
          const outcome = await service.settleConflicts(scope, choices);
          const rows = outcome.result === "conflicts" ? await service.listConflicts(scope) : null;
          if (rows?.length) {
            setConflicts(rows);
            setOthers((await service.getLinkState(scope)).otherChanges);
            setArrived(outcome.arrived !== false);
            setRefusedAgain(true);
            await reload();
            return;
          }
          setShown(null);
          // Nothing left to choose: what arrived applies as it always does.
          if (rows) await attempt(() => service.exchangeNow(scope), "Couldn't exchange.");
          else await reload();
        }}
      />
      <NoticesDialog
        open={shown === "notices"}
        notices={linkState.notices}
        onOpenChange={(next) => !next && setShown(null)}
        onAnswer={(id, answer) =>
          attempt(async () => {
            const done = await service.answerLinkNotice(scope, id, answer);
            if (done.offerPassphraseChange)
              notify("You accepted a removal. Consider changing the passphrase (Database menu).");
          }, "That couldn't be answered.")
        }
      />
      {summary && (
        <ChangesSummaryDialog
          open={shown === "changes"}
          summary={summary}
          onDismiss={() => void dismissChanges()}
          onOpenChange={(next) => !next && setShown(null)}
        />
      )}
      <MakeLinkedCopyForm
        open={shown === "make"}
        needsOwnName={!linkState.linked}
        exchangeFolder={linkState.exchangeFolder}
        onChooseFolder={chooseFolder}
        onChooseDestination={() => service.chooseLinkDestination(scope)}
        onSubmit={async (input) => {
          await service.makeLinkedCopy(scope, input);
          await reload();
        }}
        onExchangeNow={() => void attempt(() => service.exchangeNow(scope), "Couldn't exchange.")}
        onOpenChange={(next) => !next && setShown(null)}
      />
      <CompareOtherCopyDialog
        open={shown === "compare"}
        otherName={linkState.copies.find((copy) => copy.id === compareWith)?.name}
        problem={linkState.problems.find((p) => p.copyId === compareWith)?.kind}
        onChooseFile={() => service.chooseOtherCopyFile(scope)}
        onCompare={(token) => service.compareOtherCopy(scope, token)}
        onApply={async (choices) => {
          const applied = await service.applyOtherCopy(scope, choices);
          void collection?.refresh();
          return applied;
        }}
        onMakeLinkedCopy={() => {
          void service.discardOtherCopy(scope).catch(() => {});
          setShown("make");
        }}
        onDiscard={() => service.discardOtherCopy(scope).catch(() => {})}
        onOpenChange={(next) => !next && setShown(null)}
      />
    </>
  );
}
