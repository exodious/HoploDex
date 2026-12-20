import { useEffect, useRef, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import { useSessionScope } from "../session/sessionScope";
import { withIdlePaused } from "../session/useIdleActivity";
import {
  Button,
  ConfirmDialog,
  Dialog,
  Disclosure,
  Icon,
  ProgressBar,
  SegmentedControl,
  useToast,
} from "../../components";
import { CommandFailure, listen } from "../../services/tauriClient";
import { useCollection } from "../app/collectionStore";
import { MountedChoices } from "../mounts/MountedChoices";
import { mountedStatements } from "../mounts/mountedStatements";
import { capitalized, countKinds, kindNoun, type RecordCounts } from "../mounts/recordCounts";
import { recordKey } from "../mounts/recordKey";
import { accessoryNameText } from "../mounts/recordNames";
import * as restoreService from "../restore/restoreService";
import type { RestoreSourceInfo } from "../restore/types";
import { BlankSpreadsheetDialog } from "./BlankSpreadsheetDialog";
import { ChosenPathField } from "./ChosenPathField";
import { ImportDatabaseList } from "./ImportDatabaseList";
import { ImportSelection } from "./ImportSelection";
import * as importExportService from "./importExportService";
import type {
  ChosenPath,
  ConflictAction,
  ImportConflict,
  ImportProgress,
  ImportResult,
  ImportTable,
  RowError,
  SnappedValue,
} from "./types";
import "./importExport.css";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";

/** One of the import report's lists of what the import changed (004
 * contracts/ui-entry.md §8): a folded section, shown only when it has rows, in row
 * order. */
function ReportDisclosure({
  title,
  summary,
  items,
}: {
  title: string;
  summary: string;
  items: { key: string; place: string; text: string }[];
}) {
  const [open, setOpen] = useState(false);
  if (items.length === 0) return null;
  return (
    <section className="hd-io-section">
      <Disclosure
        title={`${title} (${items.length})`}
        summary={open ? undefined : summary}
        headingLevel={3}
        open={open}
        onOpenChange={setOpen}
      >
        <p className="hd-form-note">{summary}</p>
        <ul className="hd-row-errors hd-row-errors--info">
          {items.map((item) => (
            <li key={item.key}>
              <span className="hd-row-errors__row hd-num">{item.place}</span>
              <span>{item.text}</span>
            </li>
          ))}
        </ul>
      </Disclosure>
    </section>
  );
}

export interface ImportDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

const CONFLICT_OPTIONS: { value: ConflictAction; label: string }[] = [
  { value: "skip", label: "Keep existing" },
  { value: "overwrite", label: "Replace existing" },
  { value: "duplicate", label: "Add as new" },
];

const TABLE_NAMES: Record<ImportTable, string> = {
  firearms: "Firearms",
  accessories: "Accessories",
  policies: "Policies",
  storagelocations: "Storage locations",
};

/** "Accessories, row 4": every report entry names its table (006 FR-022). */
function place(entry: { table: ImportTable; row: number }): string {
  return `${TABLE_NAMES[entry.table]}, row ${entry.row}`;
}

/** A conflict's record as the report names it: an accessory by its name
 * (006 FR-005), a policy by its name (016 FR-013), a firearm by make and
 * model. */
function conflictName(conflict: ImportConflict): string {
  if (conflict.policy) return conflict.policy.name;
  if (conflict.table === "accessories") {
    return accessoryNameText(conflict.make, conflict.model, conflict.kindName ?? "Accessory");
  }
  return `${conflict.make ?? ""} ${conflict.model ?? ""}`.trim();
}

function conflictKey(entry: { table: ImportTable; row: number }): string {
  return `${entry.table}-${entry.row}`;
}

function warningKey(warning: RowError): string {
  return `${conflictKey(warning)}-${warning.message}`;
}

/** What a conflict row shows under its name: a firearm's or accessory's
 * serial number, or a policy's insurer and number (016 contracts/ui.md §3). */
function conflictDetail(conflict: ImportConflict): string | null {
  if (conflict.policy) {
    return `${conflict.policy.insuranceCompany} · ${conflict.policy.policyNumber}`;
  }
  return conflict.serialNumber;
}

/** "a, b and c" (or "a, b or c"). */
function listed(parts: string[], conjunction = "and"): string {
  return parts.length <= 1
    ? parts.join("")
    : `${parts.slice(0, -1).join(", ")} ${conjunction} ${parts[parts.length - 1]}`;
}

/** Each table's nouns, in the order the report counts them. A policy is
 * counted as an insurance policy, as the Export dialog counts it. */
const TABLE_NOUNS: {
  table: ImportTable;
  one: string;
  many: string;
  counted: [string, string];
}[] = [
  { table: "firearms", one: "firearm", many: "firearms", counted: ["firearm", "firearms"] },
  {
    table: "accessories",
    one: "accessory",
    many: "accessories",
    counted: ["accessory", "accessories"],
  },
  {
    table: "policies",
    one: "policy",
    many: "policies",
    counted: ["insurance policy", "insurance policies"],
  },
];

/** The tables among `rows`, in report order. */
function tablesOf(rows: { table: ImportTable }[]) {
  return TABLE_NOUNS.filter(({ table }) => rows.some((row) => row.table === table));
}

function withArticle(noun: string): string {
  return /^[aeiou]/.test(noun) ? `an ${noun}` : `a ${noun}`;
}

/** The conflicts heading's nouns: "row matches a firearm", "rows match
 * firearms and policies", and so on. */
function conflictNouns(conflicts: ImportConflict[]): [string, string] {
  const tables = tablesOf(conflicts);
  if (tables.length === 0) return ["row matches a firearm", "rows match firearms"];
  return [
    `row matches ${tables.map(({ one }) => withArticle(one)).join(" or ")}`,
    `rows match ${listed(tables.map(({ many }) => many))}`,
  ];
}

/** The conflicts table's column heading over the names (016 contracts/ui.md
 * §3). */
function conflictHeading(conflicts: ImportConflict[]): string {
  const tables = tablesOf(conflicts);
  if (tables.length === 0) return "Firearm or accessory";
  return capitalized(
    listed(
      tables.map(({ one }) => one),
      "or",
    ),
  );
}

function tableCounts(rows: { table: ImportTable }[]): Record<ImportTable, number> {
  const of = (table: ImportTable) => rows.filter((row) => row.table === table).length;
  return {
    firearms: of("firearms"),
    accessories: of("accessories"),
    policies: of("policies"),
    storagelocations: of("storagelocations"),
  };
}

/** "2 firearms and 1 insurance policy": rows counted by table, in report
 * order (as `describeCounts`, with policies). With none, "no" and the
 * tables `reported` names once it holds a policy row ("no firearms or
 * policies"), else "no firearms or accessories". */
function describeRows(
  counts: Record<ImportTable, number>,
  reported: { table: ImportTable }[] = [],
): string {
  const parts = TABLE_NOUNS.filter(({ table }) => counts[table] > 0).map(({ table, counted }) =>
    count(counts[table], ...counted),
  );
  if (parts.length > 0) return listed(parts);
  const tables = tablesOf(reported);
  if (!tables.some(({ table }) => table === "policies")) return "no firearms or accessories";
  return `no ${listed(
    tables.map(({ many }) => many),
    "or",
  )}`;
}

/** The noun for a set of rows without their count: "policy" for one,
 * "firearms and policies" for several (as `kindNoun`, with policies). */
function rowsNoun(rows: { table: ImportTable }[]): string {
  const tables = tablesOf(rows);
  return rows.length === 1 ? tables[0].one : listed(tables.map(({ many }) => many));
}

/** The firearms and accessories the rows are about, by their tables. */
function rowCounts(rows: { table: ImportTable }[]): RecordCounts {
  const counts = tableCounts(rows);
  return { firearms: counts.firearms, accessories: counts.accessories };
}

/** The last part of a path, whichever separator it uses. */
function baseName(filePath: string): string {
  return filePath.split(/[\\/]/).pop() || filePath;
}

/** What the reading bar says (008 contracts/ui.md §2): the file being read, with
 * the share of the files' bytes read so far. The backend names the file in
 * each event; until the first one, it is the first file chosen (they are
 * read in order). */
function readingCaption(files: string[], progress: ImportProgress | null): string {
  const name = progress?.file || (files[0] ? baseName(files[0]) : "");
  const percent =
    progress && progress.total > 0
      ? ` ${Math.min(100, Math.floor((progress.processed / progress.total) * 100))}%`
      : "";
  return `Reading ${name}…${percent}`;
}

/** The message of the banner after "Stop reading" (008 contracts/ui.md §2). */
const IMPORT_CANCELED = "The import was canceled. Nothing was imported.";

function count(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** How many records an import or a resolution that failed or was stopped had
 * saved (`details.importedCount`, 008 contracts/tauri-commands.md). */
function savedBefore(e: unknown): number {
  const saved = e instanceof CommandFailure ? e.details?.importedCount : undefined;
  return typeof saved === "number" ? saved : 0;
}

/** The banner after an import that failed or was stopped once it had saved
 * `saved` records: they stay, so it never says nothing was imported. */
function importEndedMessage(e: CommandFailure, saved: number) {
  const imported = `${count(saved, "record was", "records were")} imported before it stopped.`;
  return e.code === "OPERATION_STOPPED"
    ? `The import was stopped. ${imported}`
    : `${e.message} ${imported}`;
}

/** Fields the report names by label rather than by column (005 contracts/ui-registration.md §9). */
const SNAPPED_FIELD_LABELS: Partial<Record<SnappedValue["field"], string>> = {
  registrationForm: "Form",
  registeredTo: "Registered to",
  acquisitionSource: "Acquired from",
};

type ImportSource = "spreadsheet" | "database";

const CLOSED_NOTE = "The database was closed. Open it again to continue.";
const CHECK_STOPPED_NOTE = `The check was stopped, so nothing was imported. ${CLOSED_NOTE}`;

/** "Import from": a spreadsheet's files, or another HoploDex database (032
 * FR-001, contracts/ui.md "Import dialog"). */
function SourceChoice({
  value,
  onChange,
  busy,
}: {
  value: ImportSource;
  onChange: (source: ImportSource) => void;
  busy: boolean;
}) {
  return (
    <SegmentedControl<ImportSource>
      label="Import from"
      value={value}
      onChange={onChange}
      busy={busy}
      options={[
        { value: "spreadsheet", label: "Spreadsheet files" },
        { value: "database", label: "Another HoploDex database" },
      ]}
    />
  );
}

/** Import firearm records, without photos or documents, from a spreadsheet (001 US5,
 * FR-019). Failed rows are reported individually without discarding the
 * rest (001 FR-020); rows matching an existing record are resolved one by one
 * or all at once (001 FR-026). Or import records, with their photos and
 * documents, from another HoploDex database (032). */
export function ImportDialog({ open, onOpenChange }: ImportDialogProps) {
  const scope = useSessionScope();
  useRecordFormOpen(scope, open);
  const [source, setSource] = useState<ImportSource>("spreadsheet");
  const [opened, setOpened] = useState<RestoreSourceInfo | null>(null);
  const [note, setNote] = useState<string | null>(null);

  // Closing the window starts the next one over (the spreadsheet's flow is
  // unmounted with it).
  if (!open && (source !== "spreadsheet" || opened !== null || note !== null)) {
    setSource("spreadsheet");
    setOpened(null);
    setNote(null);
  }

  const checking = useRef(false);

  // Every source is closed with this window or when the user goes back to
  // spreadsheets (032 FR-005), and by a lock or sleep, which the backend
  // announces.
  useEffect(() => {
    if (!open || source !== "database") return;
    const stop = restoreService.onRestoreSourcesClosed(() => {
      setOpened(null);
      setNote(checking.current ? CHECK_STOPPED_NOTE : CLOSED_NOTE);
      checking.current = false;
    });
    return () => {
      stop();
      void restoreService.closeRestoreSources(scope).catch(() => undefined);
    };
  }, [open, source, scope]);

  function choose(next: ImportSource) {
    setSource(next);
    setOpened(null);
    setNote(null);
  }

  const choice = (busy: boolean) => <SourceChoice value={source} onChange={choose} busy={busy} />;
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title={
        source === "spreadsheet"
          ? "Import from a spreadsheet"
          : opened
            ? `Import from ${opened.name}`
            : "Import from another database"
      }
      description={
        source === "spreadsheet"
          ? "Adds firearms, accessories and insurance policies from CSV or Excel files with the same columns as an export. Photos and documents aren't imported; add them to each record afterwards."
          : opened
            ? "Choose what to copy here. Anything mounted on a firearm you choose can come with it. Nothing in the other database is changed."
            : "Copies firearms, accessories and insurance policies, with their photos and documents, from another HoploDex database. Nothing in that database is changed."
      }
      size="lg"
      tall={source === "database" ? "window" : false}
      bare
    >
      {source === "spreadsheet" ? (
        <ImportFlow onClose={() => onOpenChange(false)} sourceChoice={choice} />
      ) : opened ? (
        <ImportSelection source={opened} onClose={() => onOpenChange(false)} checking={checking} />
      ) : (
        <ImportDatabaseList sourceChoice={choice} note={note} onOpened={setOpened} />
      )}
    </Dialog>
  );
}

/** One firearm table, one accessory table, one policy table and one storage
 * locations table (006 FR-022, 016 FR-007, 029 FR-012): the backend stops on a
 * fifth file, so the picker never offers one. */
const MAX_IMPORT_FILES = 4;
const TOO_MANY_FILES =
  "An import takes at most four files: one of firearms, one of accessories, one of insurance policies and one of storage locations. Nothing was added.";

function ImportFlow({
  onClose,
  sourceChoice,
}: {
  onClose: () => void;
  sourceChoice: (busy: boolean) => ReactNode;
}) {
  const sessionScope = useSessionScope();
  const { refresh } = useCollection();
  const notify = useToast();
  // The files picked in the backend's chooser (one, or the firearm, accessory
  // and policy files together), by the tokens the import takes them by. An
  // import that finishes uses them up, as does one that fails or is stopped
  // after saving rows; one that fails before then leaves them chosen.
  const [files, setFiles] = useState<ChosenPath[]>([]);
  const [fileError, setFileError] = useState<string | undefined>();
  const [importing, setImporting] = useState(false);
  // While importing: the files are being read (the user may stop that), then
  // the rows are saved (they may not). `progress` is the last event heard.
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [result, setResult] = useState<ImportResult | null>(null);
  // The rows the import first reported: applying decisions shrinks
  // `result.conflicts`, but the headline still names the tables they held.
  const [reported, setReported] = useState<{ table: ImportTable }[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [choices, setChoices] = useState<Record<string, ConflictAction>>({});
  const [resolving, setResolving] = useState(false);
  const [confirmingReplace, setConfirmingReplace] = useState(false);
  // Issue #56: for each conflict whose row disposes of a record with records
  // mounted on it, the ones to dispose of with it, by `recordKey`. The rest
  // are kept (006 FR-014).
  const [disposeWith, setDisposeWith] = useState<Record<string, Record<string, string>>>({});
  const [resolvedCount, setResolvedCount] = useState<number | null>(null);
  const [unresolved, setUnresolved] = useState<RowError[]>([]);
  // 015 FR-001: the blank spreadsheet's dialog, above this one.
  const [templateOpen, setTemplateOpen] = useState(false);

  useEffect(() => {
    if (!importing) return;
    return listen<ImportProgress>("import_collection:progress", setProgress);
  }, [importing]);

  const full = files.length >= MAX_IMPORT_FILES;

  async function chooseFile() {
    let picked: ChosenPath[];
    try {
      picked = await withIdlePaused(() => importExportService.chooseImportFiles(sessionScope));
    } catch (e) {
      setFileError(e instanceof CommandFailure ? e.message : "The file couldn't be chosen.");
      return;
    }
    if (picked.length === 0) return;
    // A second pick adds to the first. A pick that would take the import
    // past its three files adds nothing and says so (006 contracts/ui-accessories.md
    // §11, issue #56).
    const added = picked.filter((chosen) => !files.some((file) => file.path === chosen.path));
    if (files.length + added.length > MAX_IMPORT_FILES) {
      setFileError(TOO_MANY_FILES);
      return;
    }
    setFiles([...files, ...added]);
    setFileError(undefined);
  }

  async function handleImport(event: FormEvent) {
    event.preventDefault();
    if (files.length === 0) {
      setFileError("Choose the spreadsheet to import.");
      return;
    }
    setError(null);
    setProgress(null);
    setImporting(true);
    try {
      const imported = await importExportService.importCollection(sessionScope, {
        fileTokens: files.map((file) => file.token),
      });
      setResult(imported);
      setReported([...imported.conflicts, ...imported.rowErrors, ...imported.warnings]);
      await refresh();
    } catch (e) {
      const saved = savedBefore(e);
      setError(
        e instanceof CommandFailure
          ? saved > 0
            ? importEndedMessage(e, saved)
            : e.code === "OPERATION_STOPPED"
              ? IMPORT_CANCELED
              : e.message
          : "The import didn't finish.",
      );
      if (saved > 0) {
        // Importing the same files again would add these rows twice.
        setFiles([]);
        await refresh();
      }
    } finally {
      setImporting(false);
    }
  }

  async function stopReading() {
    try {
      await importExportService.cancelImport();
    } catch {
      // The import ends, or fails, on its own; there is nothing to add.
    }
  }

  const reading = importing && progress?.phase !== "importing";

  async function applyChoices(conflicts: ImportConflict[]) {
    if (!result) return;
    setResolving(true);
    try {
      const resolved = await importExportService.resolveImportConflicts(sessionScope, {
        importSessionId: result.sessionId,
        resolutions: conflicts.map((c) => ({
          conflictId: c.conflictId,
          action: choices[c.conflictId],
          ...(choices[c.conflictId] === "overwrite" &&
            c.mounted.length > 0 && {
              withMounted: c.mounted
                .map((entry) => entry.label.record)
                .filter((record) => recordKey(record) in (disposeWith[c.conflictId] ?? {})),
            }),
        })),
      });
      setResolvedCount((so_far) => (so_far ?? 0) + resolved.resolvedCount);
      // A decision the backend couldn't apply leaves its row open to be
      // decided again; everything else is done.
      const stillOpen = new Set(resolved.unresolved.map(conflictKey));
      const replaced = new Set(resolved.replacedWarnings.map(warningKey));
      setResult({
        ...result,
        conflicts: result.conflicts.filter((c) => stillOpen.has(conflictKey(c))),
        // 002 FR-009: a resolved overwrite or duplicate can add its own
        // original-marks warning, and 006 FR-023 a mount it couldn't make.
        // 038 FR-010: a mount made again replaces what it said before.
        warnings: [
          ...result.warnings.filter((warning) => !replaced.has(warningKey(warning))),
          ...resolved.warnings,
        ],
      });
      setUnresolved(resolved.unresolved);
      setChoices({});
      setDisposeWith({});
      await refresh();
      notify(`Resolved ${count(resolved.resolvedCount, "matching row", "matching rows")}.`);
    } catch (e) {
      const saved = savedBefore(e);
      const message =
        e instanceof CommandFailure ? e.message : "The matching rows couldn't be resolved.";
      const left = e instanceof CommandFailure ? e.details?.undecidedCount : undefined;
      const unmounted = e instanceof CommandFailure ? e.details?.unmountedCount : undefined;
      // Issue #249: the import is closed, so its files are imported again for the rest.
      const undecided =
        typeof left === "number" && left > 0
          ? ` ${count(left, "matching row wasn't", "matching rows weren't")} decided: import the file again to decide ${left === 1 ? "it" : "them"}.`
          : "";
      const mounts =
        typeof unmounted === "number" && unmounted > 0
          ? ` ${count(unmounted, "mounted-on cell couldn't be applied, so that row was", "mounted-on cells couldn't be applied, so those rows were")} imported unmounted; import the file again to see why.`
          : "";
      notify(
        saved > 0
          ? `${message} ${count(saved, "matching row was", "matching rows were")} saved before it stopped.${undecided}${mounts}`
          : `${message}${undecided}${mounts}`,
        "error",
      );
      if (saved > 0) await refresh();
    } finally {
      setResolving(false);
    }
  }

  // ── Step 1: choose a file ──────────────────────────────────────────────
  if (!result) {
    return (
      <>
        <form className="hd-dialog__form" onSubmit={handleImport} noValidate>
          <div className="hd-dialog__body hd-io-body">
            {sourceChoice(importing)}
            <ChosenPathField
              label="Spreadsheet file"
              value={
                files.length === 0 ? (
                  <span className="hd-io-chosen__none">No file chosen</span>
                ) : (
                  <span className="hd-io-chosen__none">
                    {count(files.length, "file chosen", "files chosen")}
                  </span>
                )
              }
              chooseLabel="Choose a file…"
              onChoose={() => void chooseFile()}
              error={fileError}
              disabled={full || importing}
              hint={
                full
                  ? "Four files chosen, the most one import takes. Remove one to choose another."
                  : "Choose one file, or the firearm, accessory, policy and storage location files together. Rows that match a firearm, accessory or policy you already have are held for you to decide on."
              }
            />
            {files.length > 0 && (
              <ul className="hd-io-files" aria-label="Files to import">
                {files.map(({ path }) => (
                  <li key={path}>
                    <span className="hd-io-files__path">{path}</span>
                    <button
                      type="button"
                      className="hd-input__text-action"
                      aria-label={`Remove ${path}`}
                      disabled={importing}
                      onClick={() => setFiles((current) => current.filter((f) => f.path !== path))}
                    >
                      Remove
                    </button>
                  </li>
                ))}
              </ul>
            )}
            <div className="hd-form-note hd-io-template">
              <span>No spreadsheet yet?</span>
              <Button size="sm" disabled={importing} onClick={() => setTemplateOpen(true)}>
                Get a blank spreadsheet…
              </Button>
            </div>
            {importing &&
              (reading ? (
                <ProgressBar
                  label="Reading progress"
                  value={progress}
                  caption={readingCaption(
                    files.map((file) => file.path),
                    progress,
                  )}
                />
              ) : (
                <ProgressBar label="Import progress" value={progress} unit="rows" />
              ))}
            {error && (
              <p className="hd-banner hd-banner--error" role="alert">
                {error}
              </p>
            )}
          </div>
          <footer className="hd-dialog__footer">
            {reading ? (
              <Button variant="secondary" onClick={stopReading}>
                Stop reading
              </Button>
            ) : (
              <Button variant="secondary" onClick={onClose} disabled={importing}>
                Cancel
              </Button>
            )}
            <Button type="submit" variant="primary" icon="download" pending={importing}>
              {importing ? "Importing…" : "Import"}
            </Button>
          </footer>
        </form>
        <BlankSpreadsheetDialog open={templateOpen} onOpenChange={setTemplateOpen} />
      </>
    );
  }

  // ── Step 2: results, and any rows needing a decision ───────────────────
  const conflicts = result.conflicts;
  const undecided = conflicts.filter((c) => !choices[c.conflictId]);
  const replacingRows = conflicts.filter((c) => choices[c.conflictId] === "overwrite");
  const replacing = replacingRows.length;
  // Rows that dispose of a record with records mounted on it ask, on
  // replacing, which go with it (issue #56).
  const disposing = conflicts.filter(
    (c) => choices[c.conflictId] === "overwrite" && c.mounted.length > 0,
  );
  const disposedWith = capitalized(
    kindNoun(
      countKinds(disposing.flatMap((c) => c.mounted.map((entry) => entry.label.record))),
      true,
    ),
  );

  return (
    <>
      <div className="hd-dialog__body hd-io-body">
        <div className="hd-tally" role="status" tabIndex={-1} ref={focusOnMount}>
          <Tally value={result.importedCount} label="added" />
          <Tally value={result.updatedCount} label="updated" />
          <Tally value={result.skippedCount} label="skipped" />
          <Tally
            value={result.rowErrors.length}
            label="failed"
            warn={result.rowErrors.length > 0}
          />
          {conflicts.length > 0 && <Tally value={conflicts.length} label="need a decision" warn />}
          {result.warnings.length > 0 && <Tally value={result.warnings.length} label="warnings" />}
          {result.importedStorageLocationCount > 0 && (
            <Tally value={result.importedStorageLocationCount} label="locations added" />
          )}
          {resolvedCount != null && <Tally value={resolvedCount} label="resolved" />}
        </div>
        <p className="hd-sr-only">
          Imported{" "}
          {describeRows(
            {
              firearms:
                result.importedCount - result.importedAccessoryCount - result.importedPolicyCount,
              accessories: result.importedAccessoryCount,
              policies: result.importedPolicyCount,
              storagelocations: 0,
            },
            reported,
          )}
          . {count(result.rowErrors.length, "row", "rows")} failed.
          {result.skippedSheets.length > 0 &&
            ` ${count(result.skippedSheets.length, "sheet wasn’t", "sheets weren’t")} imported.`}
        </p>

        <ReportDisclosure
          title="Calibers filled in from the cartridge"
          summary="The cartridge named a caliber, so the blank one was filled in. “Guessed” is a best reading; check it."
          items={result.derivedCalibers.map((derived) => ({
            key: place(derived),
            place: place(derived),
            text: `${derived.cartridge} → ${derived.caliber} (${
              derived.source === "catalog" ? "built-in" : "guessed"
            })`,
          }))}
        />
        <ReportDisclosure
          title="Spellings matched to existing values"
          summary="These differed only in letter case, spacing or separators, so they now match a spelling already in use."
          items={result.snappedValues.map((snapped) => ({
            key: `${place(snapped)}-${snapped.field}`,
            place: place(snapped),
            text: `${SNAPPED_FIELD_LABELS[snapped.field] ?? snapped.field}: “${snapped.sheetValue}” → “${snapped.recordedValue}”`,
          }))}
        />

        {result.skippedSheets.length > 0 && (
          <section className="hd-io-section" aria-labelledby="skipped-sheets-title">
            <h3 className="hd-io-section__title" id="skipped-sheets-title">
              Sheets that weren’t imported
            </h3>
            <p className="hd-form-note">
              These sheets aren’t firearm, accessory or policy tables, so nothing on them was read.
              The other sheets were imported.
            </p>
            <ul className="hd-row-errors hd-row-errors--info">
              {/* Two picked files can share a name, and their sheets too. */}
              {result.skippedSheets.map((skipped, index) => (
                <li key={index}>
                  <span className="hd-row-errors__row hd-num">
                    {skipped.file}, sheet “{skipped.sheet}”
                  </span>
                  <span>{skipped.message}</span>
                </li>
              ))}
            </ul>
          </section>
        )}

        {result.rowErrors.length > 0 && (
          <section className="hd-io-section" aria-labelledby="row-errors-title">
            <h3 className="hd-io-section__title" id="row-errors-title">
              Rows that couldn’t be imported
            </h3>
            <p className="hd-form-note">
              Everything else was imported. Fix these rows in the spreadsheet and import it again.
            </p>
            <ul className="hd-row-errors">
              {result.rowErrors.map((rowError) => (
                <li key={`${place(rowError)}-${rowError.message}`}>
                  <span className="hd-row-errors__row hd-num">{place(rowError)}</span>
                  <span>{rowError.message}</span>
                </li>
              ))}
            </ul>
          </section>
        )}

        {result.warnings.length > 0 && (
          <section className="hd-io-section" aria-labelledby="warnings-title">
            <h3 className="hd-io-section__title" id="warnings-title">
              Warnings
            </h3>
            <p className="hd-form-note">
              These rows imported, with a note: a firearm shares original maker's marks with one in
              your collection, or a mount couldn’t be made and the firearm or accessory was left
              unmounted.
            </p>
            <ul className="hd-row-errors hd-row-errors--info">
              {result.warnings.map((warning) => (
                <li key={`${place(warning)}-${warning.message}`}>
                  <span className="hd-row-errors__row hd-num">{place(warning)}</span>
                  <span>{warning.message}</span>
                </li>
              ))}
            </ul>
          </section>
        )}

        {unresolved.length > 0 && (
          <section className="hd-io-section" aria-labelledby="unresolved-title">
            <h3 className="hd-io-section__title" id="unresolved-title">
              Decisions that couldn’t be applied
            </h3>
            <p className="hd-form-note">These rows are still waiting. Choose again below.</p>
            <ul className="hd-row-errors">
              {unresolved.map((item) => (
                <li key={`${place(item)}-${item.message}`}>
                  <span className="hd-row-errors__row hd-num">{place(item)}</span>
                  <span>{item.message}</span>
                </li>
              ))}
            </ul>
          </section>
        )}

        {conflicts.length > 0 && (
          <section className="hd-io-section" aria-labelledby="conflicts-title">
            <h3 className="hd-io-section__title" id="conflicts-title">
              {count(conflicts.length, ...conflictNouns(conflicts))} already in your collection
            </h3>
            <p className="hd-form-note">
              {conflicts.some((c) => c.table === "policies")
                ? "Same record ID, a firearm with the same make, model, and serial number, or a policy with the same name. Choose what to do with each one. A firearm can’t be added as new while an active one has the same make, model, and serial number. A policy is kept or replaced, never added as new."
                : "Same record ID, or for a firearm the same make, model, and serial number. Choose what to do with each one. A firearm can’t be added as new while an active one has the same make, model, and serial number."}
            </p>
            <div className="hd-bulk">
              <span className="hd-bulk__label">
                {undecided.length === conflicts.length
                  ? "Apply to every row:"
                  : `Apply to the ${count(undecided.length, "remaining row", "remaining rows")}:`}
              </span>
              {CONFLICT_OPTIONS.map((option) => (
                <Button
                  key={option.value}
                  size="sm"
                  disabled={
                    undecided.length === 0 ||
                    // Nothing for "Add as new" to set: every remaining row is a
                    // policy (016 FR-010) or a firearm 001 FR-032 blocks.
                    (option.value === "duplicate" && !undecided.some((c) => c.duplicateAllowed))
                  }
                  onClick={() =>
                    setChoices((prev) => ({
                      ...prev,
                      // "Add as new" skips rows where 001 FR-032 forbids it; those
                      // stay undecided for the user to choose keep or replace.
                      ...Object.fromEntries(
                        undecided
                          .filter((c) => option.value !== "duplicate" || c.duplicateAllowed)
                          .map((c) => [c.conflictId, option.value]),
                      ),
                    }))
                  }
                >
                  {option.label}
                </Button>
              ))}
            </div>
            <table className="hd-conflicts">
              <thead>
                <tr>
                  <th scope="col">Row</th>
                  <th scope="col">{conflictHeading(conflicts)}</th>
                  <th scope="col">Decision</th>
                </tr>
              </thead>
              <tbody>
                {conflicts.map((conflict) => (
                  <tr key={conflict.conflictId}>
                    <td className="hd-num">{place(conflict)}</td>
                    <td>
                      <span className="hd-conflicts__name">{conflictName(conflict)}</span>
                      {conflictDetail(conflict) && (
                        <span className="hd-serial hd-conflicts__serial">
                          {conflictDetail(conflict)}
                        </span>
                      )}
                    </td>
                    <td>
                      <SegmentedControl<ConflictAction>
                        label={`${place(conflict)}: ${conflictName(conflict)}`}
                        hideLabel
                        size="sm"
                        value={choices[conflict.conflictId] ?? ""}
                        onChange={(value) =>
                          setChoices((prev) => ({ ...prev, [conflict.conflictId]: value }))
                        }
                        options={
                          conflict.duplicateAllowed
                            ? CONFLICT_OPTIONS
                            : CONFLICT_OPTIONS.filter((option) => option.value !== "duplicate")
                        }
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        )}

        {resolvedCount != null && conflicts.length === 0 && (
          <div className="hd-outcome" role="status">
            <Icon name="check" size={22} />
            <p className="hd-outcome__headline">
              Resolved {count(resolvedCount, "matching row", "matching rows")}.
            </p>
          </div>
        )}
      </div>

      <footer className="hd-dialog__footer">
        {conflicts.length > 0 ? (
          <>
            <p className="hd-dialog__footer-note">
              {undecided.length > 0
                ? `${count(undecided.length, "row", "rows")} still ${undecided.length === 1 ? "needs" : "need"} a decision.`
                : "Every row has a decision."}
            </p>
            <Button
              variant="primary"
              disabled={undecided.length > 0}
              pending={resolving}
              onClick={() =>
                replacing > 0 ? setConfirmingReplace(true) : void applyChoices(conflicts)
              }
            >
              Apply decisions
            </Button>
          </>
        ) : (
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        )}
      </footer>

      <ConfirmDialog
        open={confirmingReplace}
        onOpenChange={setConfirmingReplace}
        title={`Replace ${describeRows(tableCounts(replacingRows))}?`}
        // 025 FR-012: only a firearm or an accessory has photos.
        description={`Their details will be overwritten with the spreadsheet's values. Their ${
          replacingRows.some((c) => c.table !== "policies") ? "photos and documents" : "documents"
        } are kept.`}
        confirmLabel={`Replace ${rowsNoun(replacingRows)}`}
        onConfirm={() => applyChoices(conflicts)}
      >
        {disposing.length > 0 && (
          <div className="hd-io-disposing">
            <p className="hd-form-note">
              {disposing.length === 1
                ? `This row marks ${conflictName(disposing[0])} disposed. ${disposedWith} disposed with it take the row's type, recipient and date, with no price.`
                : `These rows mark their ${kindNoun(rowCounts(disposing))} disposed. ${disposedWith} disposed with one take its row's type, recipient and date, with no price.`}
            </p>
            {disposing.map((conflict) => {
              const name = conflictName(conflict);
              const chosen = disposeWith[conflict.conflictId] ?? {};
              return (
                <MountedChoices
                  key={conflict.conflictId}
                  title={`Mounted on ${name} (${place(conflict)})`}
                  mounted={conflict.mounted}
                  disposeWith={chosen}
                  onChange={(next) =>
                    setDisposeWith((current) => ({ ...current, [conflict.conflictId]: next }))
                  }
                  statements={mountedStatements(name, conflict.mounted, chosen)}
                />
              );
            })}
          </div>
        )}
      </ConfirmDialog>
    </>
  );
}

/** Moves focus (and the dialog's scroll position) to the results once the
 * form they replace is gone, so keyboard and screen-reader users land on
 * them. */
function focusOnMount(element: HTMLElement | null) {
  element?.focus({ preventScroll: false });
}

function Tally({ value, label, warn }: { value: number; label: string; warn?: boolean }) {
  return (
    <div className={warn ? "hd-tally__item hd-tally__item--warn" : "hd-tally__item"}>
      <span className="hd-tally__value hd-num">{value}</span>
      <span className="hd-tally__label">{label}</span>
    </div>
  );
}
