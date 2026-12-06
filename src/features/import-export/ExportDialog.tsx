import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import { useSessionScope } from "../session/sessionScope";
import { withIdlePaused } from "../session/useIdleActivity";
import {
  Button,
  ChoiceCards,
  Dialog,
  Icon,
  ProgressBar,
  useShownOnceLoaded,
} from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { useCollection } from "../app/collectionStore";
import { narrows } from "../browse/types";
import type { BrowseState } from "../browse/types";
import { ChosenPathField } from "./ChosenPathField";
import * as importExportService from "./importExportService";
import type { ChosenPath, ExportResult, ExportScope, SpreadsheetFormat } from "./types";
import "./importExport.css";

export interface ExportDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The collection page's current search and filters, offered as an
   * export scope (Edge Case: "export while a filter is active"). */
  browse: BrowseState;
}

function counted(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** "3 firearms, 2 accessories and 1 insurance policy" (006 FR-020,
 * 016 FR-005). */
function scopeCounts(scope: ExportScope): string {
  return `${counted(scope.firearmCount, "firearm", "firearms")}, ${counted(
    scope.accessoryCount,
    "accessory",
    "accessories",
  )} and ${counted(scope.policyCount, "insurance policy", "insurance policies")}`;
}

/** "49 firearms, 24 accessories, 5 insurance policies, 61 photos and 5
 * documents": policies only when the export wrote any (016 contracts/ui.md §1),
 * documents after the photos (025 FR-008). */
function exportedCounts(result: ExportResult): string {
  const parts = [
    counted(result.exportedFirearmCount, "firearm", "firearms"),
    counted(result.exportedAccessoryCount, "accessory", "accessories"),
    ...(result.exportedPolicyCount > 0
      ? [counted(result.exportedPolicyCount, "insurance policy", "insurance policies")]
      : []),
    ...(result.exportedStorageLocationCount > 0
      ? [counted(result.exportedStorageLocationCount, "storage location", "storage locations")]
      : []),
    counted(result.exportedPhotoCount, "photo", "photos"),
    counted(result.exportedDocumentCount, "document", "documents"),
  ];
  return `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
}

/** A scope's counts and disclosure once read, `unknown` when reading them
 * failed (the note then names everything rather than leave it out), and
 * `null` while they load. */
type ScopeState = ExportScope | "unknown" | null;

/** The page's search and filters as the export takes them, and whether they
 * narrow the collection, which is what offers "Current results". */
function exportFilter(browse: BrowseState, firearms: { status: string }[]) {
  const query = browse.query.trim();
  // 022 FR-012: "Current results" in the page's order, group by group. The
  // grouping and the sort narrow nothing, so they don't count toward
  // `filterActive`.
  const filter = {
    query: query || undefined,
    includeDisposed: browse.includeDisposed,
    photos: browse.photos,
    documents: browse.documents,
    groupBy: browse.groupBy,
    sort: browse.sort,
    valueUpdated: browse.valueUpdated,
    lastVerified: browse.lastVerified,
    storageLocation: browse.storageLocation,
  };
  const disposedCount = firearms.filter((f) => f.status === "disposed").length;
  const filterActive = narrows(query, browse) || (!browse.includeDisposed && disposedCount > 0);
  return { query, filter, filterActive };
}

/** "Current results"' description (021 contracts/ui-filters.md §6). */
function currentResults({
  query,
  includeDisposed,
  photos,
  documents,
  valueUpdated,
  lastVerified,
}: {
  query: string;
  includeDisposed: boolean;
  photos: BrowseState["photos"];
  documents?: BrowseState["documents"];
  valueUpdated?: BrowseState["valueUpdated"];
  lastVerified?: BrowseState["lastVerified"];
}): string {
  // 023 FR-015: the date filters narrow what is exported too, said as briefly
  // as the photo filter is.
  const dated = [
    valueUpdated === "over" && "whose value is out of date",
    lastVerified === "over" && "due for a check",
  ].filter(Boolean);
  const withPhotos =
    (photos === "with" ? " with photos" : photos === "without" ? " without photos" : "") +
    // 034 FR-010: said after the photos, before the dates.
    (documents === "with"
      ? " with documents"
      : documents === "without"
        ? " without documents"
        : "") +
    (dated.length > 0 ? ` ${dated.join(" and ")}` : "");
  const notDisposed = includeDisposed ? "" : ", not counting disposed ones";
  if (query) return `Firearms matching “${query}”${withPhotos}${notDisposed}.`;
  if (withPhotos) return `${includeDisposed ? "Firearms" : "Active firearms"}${withPhotos}.`;
  return "Active firearms only.";
}

/** Export to a spreadsheet plus sibling folders of original photos and
 * documents in a single action (001 US5, FR-018, SC-005; 025 FR-001). It opens once the counts and the
 * disclosure are read, so the note that names them is in its first frame and
 * the centered dialog doesn't move when they arrive (#116). */
export function ExportDialog({ open, onOpenChange, browse }: ExportDialogProps) {
  const sessionScope = useSessionScope();
  const { firearms } = useCollection();
  const [allScope, setAllScope] = useState<ScopeState>(null);
  const [filteredScope, setFilteredScope] = useState<ScopeState>(null);
  const { query, filter, filterActive } = exportFilter(browse, firearms);

  // The counts and the disclosure come from the backend (get_export_scope),
  // which also follows what is mounted on the filtered firearms. Each opening
  // reads them afresh.
  useEffect(() => {
    if (!open) {
      setAllScope(null);
      return;
    }
    let current = true;
    importExportService
      .getExportScope(sessionScope, { scope: "all" })
      .then((r) => current && setAllScope(r))
      .catch(() => current && setAllScope("unknown"));
    return () => {
      current = false;
    };
  }, [sessionScope, open]);
  useEffect(() => {
    if (!open || !filterActive) {
      setFilteredScope(null);
      return;
    }
    let current = true;
    importExportService
      .getExportScope(sessionScope, { scope: "filtered", filter })
      .then((r) => current && setFilteredScope(r))
      .catch(() => current && setFilteredScope("unknown"));
    return () => {
      current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    sessionScope,
    open,
    filterActive,
    query,
    browse.includeDisposed,
    browse.photos,
    browse.documents,
  ]);

  const shown = useShownOnceLoaded(
    open,
    allScope !== null && (!filterActive || filteredScope !== null),
  );

  return (
    <Dialog
      open={shown}
      onOpenChange={onOpenChange}
      title="Export collection"
      description={
        <>
          Exports the collection to a spreadsheet. The file is <strong>not encrypted</strong>:
          anyone who can open it can read it. For encrypted backups of the whole database, see
          Database settings.
        </>
      }
      bare
    >
      <ExportForm
        browse={browse}
        allScope={allScope}
        filteredScope={filteredScope}
        onClose={() => onOpenChange(false)}
      />
    </Dialog>
  );
}

function ExportForm({
  browse,
  allScope,
  filteredScope,
  onClose,
}: {
  browse: BrowseState;
  allScope: ScopeState;
  filteredScope: ScopeState;
  onClose: () => void;
}) {
  const sessionScope = useSessionScope();
  const { firearms } = useCollection();
  const [format, setFormat] = useState<SpreadsheetFormat>("csv");
  const [scope, setScope] = useState<"all" | "filtered">("all");
  // The folder picked in the backend's chooser, by the token the export
  // takes it by. An export that finishes uses it up; one that fails leaves it
  // chosen.
  const [folder, setFolder] = useState<ChosenPath | null>(null);
  const [exporting, setExporting] = useState(false);
  const [result, setResult] = useState<ExportResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [folderError, setFolderError] = useState<string | undefined>();
  const { query, filter, filterActive } = exportFilter(browse, firearms);

  const chosen = filterActive && scope === "filtered" ? filteredScope : allScope;
  // 005 FR-020, 006 FR-021 and 016 FR-005: registration details, accessories and
  // policies leave the database too, so the note names them whenever the chosen
  // scope holds any.
  const includesRegistration = chosen === "unknown" || (chosen?.includesRegistration ?? false);
  const includesAccessories = chosen === "unknown" || (chosen?.includesAccessories ?? false);
  const includesPolicies = chosen === "unknown" || (chosen?.policyCount ?? 0) > 0;
  const includesLocations = chosen === "unknown" || (chosen?.includesStorageLocations ?? false);
  const countsOf = (state: ScopeState) =>
    state && state !== "unknown" ? ` (${scopeCounts(state)})` : "";

  async function chooseFolder() {
    try {
      const chosen = await withIdlePaused(() =>
        importExportService.chooseExportFolder(sessionScope),
      );
      if (chosen) {
        setFolder(chosen);
        setFolderError(undefined);
      }
    } catch (e) {
      setFolderError(e instanceof CommandFailure ? e.message : "The folder couldn't be chosen.");
    }
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (!folder) {
      setFolderError("Choose the folder to save the export in.");
      return;
    }
    setError(null);
    setExporting(true);
    try {
      setResult(
        await importExportService.exportCollection(sessionScope, {
          format,
          folderToken: folder.token,
          scope,
          filter: scope === "filtered" ? filter : undefined,
        }),
      );
    } catch (e) {
      setError(e instanceof CommandFailure ? e.message : "The export didn't finish.");
    } finally {
      setExporting(false);
    }
  }

  if (result) {
    return (
      <>
        <div className="hd-dialog__body">
          <div className="hd-outcome" role="status">
            <Icon name="check" size={22} />
            <p className="hd-outcome__headline">Exported {exportedCounts(result)}.</p>
          </div>
          <dl className="hd-paths">
            <div>
              <dt>
                {result.accessorySpreadsheetPath ||
                result.policySpreadsheetPath ||
                result.storageLocationSpreadsheetPath
                  ? "Firearms"
                  : "Spreadsheet"}
              </dt>
              <dd>{result.spreadsheetPath}</dd>
            </div>
            {result.accessorySpreadsheetPath && (
              <div>
                <dt>Accessories</dt>
                <dd>{result.accessorySpreadsheetPath}</dd>
              </div>
            )}
            {result.policySpreadsheetPath && (
              <div>
                <dt>Policies</dt>
                <dd>{result.policySpreadsheetPath}</dd>
              </div>
            )}
            {result.storageLocationSpreadsheetPath && (
              <div>
                <dt>Storage locations</dt>
                <dd>{result.storageLocationSpreadsheetPath}</dd>
              </div>
            )}
            <div>
              <dt>Photos</dt>
              <dd>{result.photosFolderPath}</dd>
            </div>
            <div>
              <dt>Documents</dt>
              <dd>{result.documentsFolderPath}</dd>
            </div>
          </dl>
        </div>
        <footer className="hd-dialog__footer">
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </footer>
      </>
    );
  }

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-io-body">
        <ChoiceCards<SpreadsheetFormat>
          label="Format"
          value={format}
          onChange={setFormat}
          minCardWidth={180}
          options={[
            {
              value: "csv",
              label: "CSV (.csv)",
              description: "Plain text; opens in any spreadsheet app.",
            },
            {
              value: "xlsx",
              label: "Excel (.xlsx)",
              description: "For Excel, Numbers, or LibreOffice Calc.",
            },
          ]}
        />

        {filterActive ? (
          <>
            <ChoiceCards<"all" | "filtered">
              label="What to include"
              value={scope}
              onChange={setScope}
              minCardWidth={180}
              options={[
                {
                  value: "all",
                  label: `Entire collection${countsOf(allScope)}`,
                  description:
                    "Every firearm, accessory and insurance policy, including disposed ones.",
                },
                {
                  value: "filtered",
                  label: `Current results${countsOf(filteredScope)}`,
                  description: currentResults({ ...browse, query }),
                },
              ]}
            />
            {scope === "filtered" && (
              <p className="hd-form-note">
                Includes everything mounted on these firearms, the insurance policies they’re
                scheduled under, and every policy with unscheduled coverage.
              </p>
            )}
          </>
        ) : (
          allScope &&
          allScope !== "unknown" && <p className="hd-form-note">Exports {scopeCounts(allScope)}.</p>
        )}

        <ChosenPathField
          label="Save to folder"
          value={
            folder ? folder.path : <span className="hd-io-chosen__none">No folder chosen</span>
          }
          chooseLabel="Choose a folder…"
          onChoose={() => void chooseFolder()}
          error={folderError}
          disabled={exporting}
        />

        <p className="hd-privacy-note" role="note">
          <Icon name="alert" size={16} />
          <span>
            The spreadsheet, the photos and the documents will be written to{" "}
            {folder ? (
              <strong className="hd-privacy-note__path">{folder.path}</strong>
            ) : (
              "the folder you choose"
            )}
            , unencrypted and outside HoploDex’s encrypted database. Anyone who can open that folder
            can read these records, including{" "}
            {includesRegistration
              ? "serial numbers, values and registration details"
              : "serial numbers and values"}
            {includesAccessories &&
              ", and accessories, with their serial numbers, values, photos and documents"}
            .
            {includesPolicies &&
              " Insurance policies go too, with their policy numbers, the company’s and agent’s contacts and their documents."}
            {includesLocations &&
              " So do your storage locations, with their names and notes, and where each firearm and accessory is kept."}
          </span>
        </p>

        {exporting && (
          <ProgressBar eventName="export_collection:progress" label="Export progress" unit="rows" />
        )}
        {error && (
          <p className="hd-banner hd-banner--error" role="alert">
            {error}
          </p>
        )}
      </div>
      <footer className="hd-dialog__footer">
        <Button variant="secondary" onClick={onClose} disabled={exporting}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" icon="upload" pending={exporting}>
          {exporting ? "Exporting…" : "Export"}
        </Button>
      </footer>
    </form>
  );
}
