import { useEffect, useRef, useState } from "react";
import { Button, placeFocus, ProgressBar } from "../../components";
import { formatBytes } from "../../lib/bytes";
import { BrandMark } from "../app/BrandMark";
import type { BackupProgress, RebuildProgress } from "../databases/types";
import * as sessionService from "./sessionService";
import "../app/AppShell.css";
import "../databases/databases.css";

/** How long a close runs before a short backup's progress is shown anyway
 * (003 SC-005). */
const SHOW_AFTER_MS = 1000;

/** What the rewrite after a delete is doing (#417). */
const REBUILD_PHASES: Record<RebuildProgress["phase"], string> = {
  copying: "Rewriting the file without deleted items…",
  checking: "Checking the new copy…",
  replacing: "Replacing the database…",
};

export interface ClosingScreenProps {
  /** The database being closed. */
  name: string;
}

/** Shown in place of the app shell while a normal close runs
 * (003 contracts/ui-databases.md §5, FR-027). A backup the close makes shows its
 * progress at once when it is expected to take over a second, and otherwise
 * only if the close is still running a second after it began. The backup
 * can be skipped; its changes then wait for the next close.
 *
 * After a delete the file is first rewritten (#417): the screen says what
 * that is doing, with nothing to press, since it can't be skipped. The backup,
 * made from the new copy, comes between checking it and replacing the file. */
export function ClosingScreen({ name }: ClosingScreenProps) {
  const [progress, setProgress] = useState<BackupProgress | null>(null);
  const [rebuild, setRebuild] = useState<RebuildProgress | null>(null);
  const [late, setLate] = useState(false);
  const [skipping, setSkipping] = useState(false);
  const skip = useRef<HTMLButtonElement>(null);

  useEffect(() => sessionService.onBackupProgress(setProgress), []);
  useEffect(() => sessionService.onRebuildProgress(setRebuild), []);
  useEffect(() => {
    const timer = setTimeout(() => setLate(true), SHOW_AFTER_MS);
    return () => clearTimeout(timer);
  }, []);

  const replacing = rebuild?.phase === "replacing";
  const backingUp = !replacing && progress !== null && (progress.showNow || late);
  const rebuilding = !backingUp && rebuild !== null && late;
  useEffect(() => {
    if (backingUp) placeFocus(skip.current);
  }, [backingUp]);

  async function skipBackup() {
    setSkipping(true);
    // The close carries on either way; a skip that arrives too late just
    // finds the backup already made.
    await sessionService.skipBackup().catch(() => {});
  }

  return (
    <div className="hd-chooser hd-closing">
      <header className="hd-topbar">
        <div className="hd-topbar__inner">
          <div className="hd-brand hd-brand--static">
            <BrandMark />
            <span className="hd-brand__name">HoploDex</span>
          </div>
        </div>
      </header>
      <main className="hd-closing__main">
        <section className="hd-closing__panel" aria-live="polite">
          <h1 className="hd-closing__title">Closing “{name}”…</h1>
          {backingUp && (
            <div className="hd-closing__backup">
              <p>Backing up “{name}”…</p>
              <ProgressBar value={progress} label="Backup progress" formatAmount={formatBytes} />
              <div className="hd-closing__skip">
                <Button
                  ref={skip}
                  variant="secondary"
                  disabled={skipping}
                  onClick={() => void skipBackup()}
                >
                  {skipping ? "Skipping…" : "Skip this backup"}
                </Button>
                <p className="hd-closing__note">Its changes will be backed up next time.</p>
              </div>
            </div>
          )}
          {rebuilding && (
            <div className="hd-closing__backup">
              <p>{REBUILD_PHASES[rebuild.phase]}</p>
              <ProgressBar
                value={rebuild}
                label="Rebuild progress"
                formatAmount={formatBytes}
                caption={rebuild.total === 0 ? "" : undefined}
              />
              <p className="hd-closing__note">
                So deleted details can't be recovered. HoploDex finishes closing when this is done.
              </p>
            </div>
          )}
        </section>
      </main>
    </div>
  );
}
