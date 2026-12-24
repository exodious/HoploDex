import { useEffect, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import { Button, ProgressBar } from "../../components";
import { keepEnterOut } from "../../components/radioKeys";
import { formatRecentMoment } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import * as databasesService from "../databases/databasesService";
import { hasRunOut } from "../databases/types";
import type { RecentDatabase } from "../databases/types";
import { folderOf } from "../databases/paths";
import { outOfReachText } from "../databases/outOfReach";
import * as restoreService from "../restore/restoreService";
import type { RestoreSourceInfo, RestoreSourceProgress } from "../restore/types";
import { useSessionScope } from "../session/sessionScope";
import { withIdlePaused } from "../session/useIdleActivity";
import { useSession } from "../session/sessionStore";
import * as importDatabaseService from "./importDatabaseService";
import "../firearms/forms.css";
import "../restore/restore.css";
import "./importExport.css";

const PHASES: Record<RestoreSourceProgress["phase"], string> = {
  copying: "Copying the database to read it…",
  checking: "Checking the database…",
  upgrading: "Bringing the copy up to date…",
};

export interface ImportDatabaseListProps {
  /** The dialog's "Import from" choice; `busy` while a database is opening. */
  sourceChoice: (busy: boolean) => ReactNode;
  /** Something the page should say first (the sources were closed behind it). */
  note: string | null;
  onOpened: (source: RestoreSourceInfo) => void;
}

/** The databases this computer lists, last opened first, except the open one,
 * to import from (032 FR-001, contracts/ui.md "Import dialog"); or one chosen
 * in the OS's file chooser. */
export function ImportDatabaseList({ sourceChoice, note, onOpened }: ImportDatabaseListProps) {
  const scope = useSessionScope();
  const openPath = useSession().status?.path;
  const [recent, setRecent] = useState<RecentDatabase[] | null>(null);
  const [selected, setSelected] = useState("");
  const [opening, setOpening] = useState<RestoreSourceProgress | "asking" | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    databasesService.getChooserState().then(
      (state) => {
        if (!current) return;
        const rows = state.recent
          .filter((entry) => entry.path !== openPath)
          .sort((a, b) => (b.lastOpenedAt ?? "").localeCompare(a.lastOpenedAt ?? ""));
        setRecent(rows);
        setSelected((now) => now || (rows.find((entry) => entry.available)?.path ?? ""));
      },
      () => current && setRecent([]),
    );
    return () => {
      current = false;
    };
  }, [openPath]);

  async function open(path: string) {
    setRefusal(null);
    setOpening("asking");
    const stop = restoreService.onRestoreSourceProgress((progress) => setOpening(progress));
    try {
      onOpened(await importDatabaseService.openImportSource(scope, path));
    } catch (error) {
      // Canceling the passphrase dialog is not a failure to report.
      if (!(error instanceof CommandFailure && error.code === "PASSPHRASE_CANCELED")) {
        setRefusal(failureText(error));
      }
    } finally {
      stop();
      setOpening(null);
    }
  }

  async function chooseOther() {
    setRefusal(null);
    try {
      const picked = await withIdlePaused(() =>
        importDatabaseService.chooseImportDatabaseFile(scope),
      );
      if (picked) await open(picked.path);
    } catch (error) {
      setRefusal(failureText(error));
    }
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (selected && opening === null) void open(selected);
  }

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-io-body">
        {sourceChoice(opening !== null)}
        {note && <p className="hd-banner">{note}</p>}
        {refusal && (
          <p className="hd-banner hd-banner--error" role="alert">
            {refusal}
          </p>
        )}
        {recent === null && <p>Looking for databases…</p>}
        {recent?.length === 0 && (
          <p className="hd-banner">
            No other database has been opened on this computer. Choose a database file instead.
          </p>
        )}
        {recent !== null && recent.length > 0 && (
          <fieldset className="hd-restore-backups">
            <legend>Databases on this computer, newest first</legend>
            {recent.map((entry) => (
              <div key={entry.path}>
                <label>
                  <input
                    type="radio"
                    name="import-database"
                    checked={selected === entry.path}
                    disabled={!entry.available || opening !== null}
                    onChange={() => setSelected(entry.path)}
                    onKeyDown={keepEnterOut}
                  />
                  <span>
                    {entry.name}{" "}
                    <span className="hd-hint">
                      {entry.lastOpenedAt
                        ? `last opened ${formatRecentMoment(entry.lastOpenedAt).toLowerCase()}`
                        : "never opened here"}
                      {entry.passphraseSaved &&
                        !hasRunOut(entry.passphraseTerm) &&
                        " (passphrase saved)"}
                    </span>
                  </span>
                </label>
                {!entry.available && (
                  <p className="hd-hint">
                    {entry.unavailableReason === "outOfReach"
                      ? outOfReachText("database", folderOf(entry.path))
                      : "Not found at this location"}
                  </p>
                )}
              </div>
            ))}
          </fieldset>
        )}
        {opening !== null && (
          <div role="status">
            <p>{opening === "asking" ? "Opening the database…" : PHASES[opening.phase]}</p>
            {opening !== "asking" && opening.total > 0 && (
              <ProgressBar
                value={{ processed: opening.processed, total: opening.total }}
                label="Progress"
              />
            )}
          </div>
        )}
      </div>
      <footer className="hd-dialog__footer">
        <Button onClick={() => void chooseOther()} disabled={opening !== null}>
          Choose another database file…
        </Button>
        <Button type="submit" variant="primary" disabled={!selected} pending={opening !== null}>
          Open
        </Button>
      </footer>
    </form>
  );
}

function failureText(error: unknown): string {
  if (error instanceof CommandFailure) return error.message;
  return "That couldn’t be done. Nothing has been changed.";
}
