import { useEffect, useState } from "react";
import { onePhotoAtATime } from "../media/onePhotoAtATime";
import type { ReactNode } from "react";
import { Badge, Button, ConfirmDialog, Dialog, Icon, useToast } from "../../components";
import { formatDate } from "../../lib/dates";
import { formatInches, formatWeight } from "../../lib/measure";
import { formatDollars } from "../../lib/money";
import { CommandFailure } from "../../services/tauriClient";
import { BackLink } from "../app/BackLink";
import { useAuditStep } from "../audit/AuditStepContext";
import { firearmName, useCollection, useStorageLocations } from "../app/collectionStore";
import { useLocationName } from "../locations/useHostLocation";
import { FirearmName } from "../app/FirearmName";
import { useNavigation } from "../app/navigation";
import { RunningHead } from "../app/RunningHead";
import { FirearmThumbnail } from "../browse/FirearmThumbnail";
import { verifiedValue } from "../browse/reviewWords";
import { CoverageDialog } from "../insurance/CoverageDialog";
import { blanketAt, coverageStatus, expiryLabel } from "../insurance/coverage";
import * as insuranceService from "../insurance/insuranceService";
import type { AssignCoverageInput } from "../insurance/types";
import { DocumentList } from "../media/DocumentList";
import * as mediaService from "../media/mediaService";
import { PhotoGallery } from "../media/PhotoGallery";
import { DeleteMountedNote } from "../mounts/DeleteMountedNote";
import { directlyMounted } from "../mounts/directlyMounted";
import { MountedOnChain } from "../mounts/MountedOnChain";
import { MountedSection } from "../mounts/MountedSection";
import type { MountChange } from "../mounts/mountsService";
import { NewAccessoryDialog } from "../mounts/NewAccessoryDialog";
import type { RecordLabel } from "../mounts/types";
import { ValueDateNote } from "../review/ReviewActions";
import { useReviewActions } from "../review/useReviewActions";
import { useSessionScope } from "../session/sessionScope";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { DispositionHistoryList } from "./DispositionHistoryList";
import { DisposeDialog } from "./DisposeDialog";
import { FirearmForm } from "./FirearmForm";
import type { FocusField } from "./FirearmForm";
import { RestoreFromBackupDialog } from "../restore/RestoreFromBackupDialog";
import { RestoreDialog } from "./RestoreDialog";
import * as firearmsService from "./firearmsService";
import {
  acquisitionTypeLabel,
  cartridgeLabel,
  conditionLabel,
  dispositionLabel,
  firearmTypeOption,
  originLabel,
} from "./types";
import type {
  DisposeInput,
  Firearm,
  FirearmDetail,
  FirearmInput,
  ReverseDispositionInput,
} from "./types";
import "./record.css";

type RecordDialog =
  "edit" | "dispose" | "restore" | "restoreBackup" | "delete" | "coverage" | "mountNew";

export interface FirearmRecordPageProps {
  id: number;
}

function failureMessage(e: unknown, fallback: string): string {
  return e instanceof CommandFailure ? e.message : fallback;
}

/** One firearm's full record (001 US1, US3, US4): identity plate, coverage,
 * photos, documents, acquisition and disposition history. */
export function FirearmRecordPage({ id }: FirearmRecordPageProps) {
  const scope = useSessionScope();
  const locationName = useLocationName();
  const { locations } = useStorageLocations();
  const {
    firearmsById,
    policiesById,
    actionTypes,
    firearmTypes,
    registrationClasses,
    summary: valueSummary,
    revision,
    refresh,
  } = useCollection();
  const { open, back } = useNavigation();
  const notify = useToast();
  const auditStep = useAuditStep();
  const [firearm, setFirearm] = useState<FirearmDetail | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<RecordDialog | null>(null);
  useRecordFormOpen(scope, dialog === "delete");
  // The field the edit form opens on, when reached from an "Add" link.
  const [editFocus, setEditFocus] = useState<FocusField>();
  // The action bar, which the pinned strip waits to scroll away (#47): the
  // strip takes over the actions the moment they leave the screen.
  const [bar, setBar] = useState<HTMLElement | null>(null);

  useEffect(() => {
    let canceled = false;
    firearmsService
      .getFirearm(scope, id)
      .then((loaded) => !canceled && setFirearm(loaded))
      .catch(
        (e) => !canceled && setLoadError(failureMessage(e, "This firearm couldn't be loaded.")),
      );
    return () => {
      canceled = true;
    };
  }, [scope, id, revision]);

  // Pending changes the user resumed for this firearm reopen their form
  // (003 FR-039), which takes them as its unsaved input.
  const loadedId = firearm?.id;
  useEffect(() => {
    const resumed = scope.resumed?.draft;
    if (loadedId === undefined || resumed?.kind !== "firearm" || resumed.targetId !== loadedId)
      return;
    if (resumed.mode !== "add") setDialog(resumed.mode);
  }, [scope, loadedId]);

  // A record that can't be loaded can't open the form those changes belong
  // to: tell the scope, so the pending changes dialog comes back
  // (specs/008 research.md §6). A draft for another record isn't this page's.
  useEffect(() => {
    const resumed = scope.resumed?.draft;
    if (!loadError || resumed?.kind !== "firearm" || resumed.targetId !== id) return;
    void scope.resumeFailed(loadError);
  }, [scope, id, loadError]);

  // 023 FR-003, FR-006 and their reverts (036 FR-013, FR-014); the markers go
  // when Edit opens, the new dates standing.
  const review = useReviewActions({
    record: { kind: "firearm", id },
    name: firearm ? firearmName(firearm) : "",
    onChanged: handleMediaChanged,
    valueUpdatedOn: firearm?.valueUpdatedOn ?? null,
    estimatedValue: firearm?.estimatedValue ?? null,
    active: firearm?.status === "active",
  });
  const clearReview = review.clear;
  useEffect(() => {
    if (dialog === "edit") clearReview();
  }, [dialog, clearReview]);

  if (loadError) {
    return (
      <div className="hd-record">
        {back && <BackLink target={back} />}
        <p className="hd-banner hd-banner--error" role="alert">
          <Icon name="alert" />
          <span className="hd-banner__text">{loadError}</span>
        </p>
      </div>
    );
  }
  if (!firearm) {
    return <div className="hd-record">{back && <BackLink target={back} />}</div>;
  }

  const name = firearmName(firearm);
  const summary = firearmsById.get(firearm.id);
  const policy =
    firearm.insurancePolicyId != null ? policiesById.get(firearm.insurancePolicyId) : undefined;
  // 029 FR-009: the unscheduled coverage in force where it is kept.
  const blanket = blanketAt(valueSummary, firearm.storageLocationId);
  const coverage = coverageStatus(
    firearm,
    summary?.insuranceWarning ?? "none",
    policy,
    blanket,
    { record: { kind: "firearm", id: firearm.id } },
    {
      name: locations.find((l) => l.id === firearm.storageLocationId)?.name ?? null,
      anyUnscheduled: (valueSummary?.unscheduled.length ?? 0) > 0,
    },
  );
  // An unscheduled firearm falls under the unscheduled coverage in force.
  const blanketPolicy =
    !policy && blanket && firearm.status === "active"
      ? policiesById.get(blanket.policyId)
      : undefined;
  const coveringPolicy = policy ?? blanketPolicy;
  const type = firearmTypeOption(firearmTypes.types, firearm.firearmTypeId);
  // 004 FR-027: the action's name comes from the list the collection loaded.
  const actionName = actionTypes.actions.find((a) => a.id === firearm.actionTypeId)?.name;
  const disposed = firearm.status === "disposed";
  // How mounts name this firearm.
  const label: RecordLabel = {
    record: { kind: "firearm", id: firearm.id },
    make: firearm.make,
    model: firearm.model,
    nickname: firearm.nickname,
    typeName: type.label,
    serialNumber: firearm.serialNumber,
    status: firearm.status,
  };

  async function afterChange(updated: Firearm, message: string) {
    // The refresh below reloads the retained history; keep what's shown
    // until it arrives.
    setFirearm((current) => ({
      ...updated,
      dispositionHistory: current?.dispositionHistory ?? [],
      mount: current?.mount ?? { chain: [], mounted: [] },
    }));
    setDialog(null);
    await refresh();
    notify(message);
  }

  function editField(field: FocusField) {
    setEditFocus(field);
    setDialog("edit");
  }

  async function handleUpdate(
    input: FirearmInput,
    confirmedWarnings?: boolean,
    mountChanges?: MountChange[],
  ) {
    const updated = await firearmsService.updateFirearm(
      scope,
      id,
      input,
      confirmedWarnings,
      mountChanges,
    );
    await afterChange(updated, `Saved changes to ${firearmName(updated)}.`);
  }

  async function handleDispose(input: DisposeInput) {
    const updated = await firearmsService.disposeFirearm(scope, id, input);
    review.clear();
    await afterChange(
      updated,
      `Marked ${firearmName(updated)} as ${dispositionLabel(updated.dispositionType).toLowerCase()}.`,
    );
  }

  async function handleRestore(input: ReverseDispositionInput) {
    const restored = await firearmsService.reverseDisposition(scope, id, input);
    await afterChange(restored, `Restored ${firearmName(restored)} to the collection.`);
  }

  async function handleCoverage(input: AssignCoverageInput) {
    const updated = await insuranceService.assignFirearmCoverage(scope, id, input);
    await afterChange(updated, `Updated coverage for ${firearmName(updated)}.`);
  }

  async function handleDelete() {
    try {
      await firearmsService.deleteFirearm(scope, id, true);
      await refresh();
      notify(`Deleted ${name}.`);
      // Under the audit bar the run moves on to its next step instead.
      if (!auditStep) back?.go();
    } catch (e) {
      notify(failureMessage(e, `${name} couldn't be deleted.`), "error");
    }
  }

  async function handleMediaChanged() {
    const updated = await firearmsService.getFirearm(scope, id);
    setFirearm(updated);
    await refresh();
  }

  function actions(size: "md" | "sm") {
    return (
      <>
        <Button
          size={size}
          icon="pencil"
          onClick={() => {
            setEditFocus(undefined);
            setDialog("edit");
          }}
        >
          Edit
        </Button>
        {disposed ? (
          <Button size={size} icon="archive" onClick={() => setDialog("restore")}>
            Restore to collection
          </Button>
        ) : (
          <Button size={size} icon="archive" onClick={() => setDialog("dispose")}>
            Mark disposed
          </Button>
        )}
        <Button size={size} icon="archive" onClick={() => setDialog("restoreBackup")}>
          Restore from backup…
        </Button>
        <Button size={size} variant="ghost" icon="trash" onClick={() => setDialog("delete")}>
          Delete
        </Button>
      </>
    );
  }

  return (
    <div className="hd-record">
      <div className="hd-record__bar" ref={setBar}>
        {back && <BackLink target={back} />}
        <div className="hd-record__actions">{actions("md")}</div>
      </div>

      <article className="hd-plate" aria-labelledby="record-name">
        <div className="hd-plate__top">
          <PlateFigure thumbnailPhotoId={firearm.thumbnailPhotoId} typeKey={type.key} />
          <header className="hd-plate__heading">
            <p className="hd-eyebrow hd-plate__type">
              {type.label}
              {disposed && (
                <Badge tone="neutral" icon="archive">
                  {dispositionLabel(firearm.dispositionType)}
                </Badge>
              )}
            </p>
            <h1 className="hd-plate__name" id="record-name" tabIndex={-1}>
              <FirearmName firearm={firearm} />
            </h1>
            <p className="hd-plate__stamp">
              <span className="hd-plate__stamp-label">Serial no.</span>
              {firearm.serialNumber ? (
                <span className="hd-serial hd-plate__serial">{firearm.serialNumber}</span>
              ) : (
                <span className="hd-plate__no-serial">None — attested as not required</span>
              )}
            </p>
            {/* 006 FR-013: what it is mounted on, and what
                that is mounted on, each a link. */}
            {firearm.mount.chain.length > 0 && (
              <p className="hd-plate__mounted">
                <span className="hd-plate__stamp-label">Mounted on</span>
                <MountedOnChain chain={firearm.mount.chain} />
              </p>
            )}
          </header>
        </div>

        <dl className="hd-titleblock">
          {/* 004 FR-027: none recorded reads
              as an unrecorded date does. */}
          {/* 005 FR-002: a Suppressor's cartridge
              is its rating; its caliber is its bore. */}
          <TitleCell label={cartridgeLabel(type.label)}>{firearm.cartridge ?? "—"}</TitleCell>
          <TitleCell label="Caliber">{firearm.caliber}</TitleCell>
          {/* 005 FR-003: a type with no action
              shows no Action cell. */}
          {type.actionTypeApplies && <TitleCell label="Action">{actionName ?? "—"}</TitleCell>}
          {/* 029 FR-004, FR-006: where it is kept. */}
          <TitleCell label="Storage location">{locationName(firearm.storageLocationId)}</TitleCell>
          <TitleCell label="Status">
            {disposed
              ? `${dispositionLabel(firearm.dispositionType)} ${formatDate(firearm.dispositionDate)}`
              : "Active"}
          </TitleCell>
          <TitleCell
            label="Replacement value"
            mark={review.valueMark}
            note={
              firearm.estimatedValue != null && (
                <ValueDateNote
                  valueUpdatedOn={firearm.valueUpdatedOn}
                  stillCurrent={review.stillCurrent}
                />
              )
            }
          >
            <span className="hd-num">{formatDollars(firearm.estimatedValue)}</span>
          </TitleCell>
          <TitleCell label="Acquired">{formatDate(firearm.acquisitionDate)}</TitleCell>
          <TitleCell label="Coverage">
            <Badge tone={coverage.tone}>{coverage.label}</Badge>
          </TitleCell>
          {/* 023 FR-011: when it was last seen in person. */}
          <TitleCell label="Last verified" mark={review.verifiedMark} note={review.markVerified}>
            {verifiedValue(firearm.verifiedOn)}
          </TitleCell>
        </dl>
      </article>

      <div className="hd-record__grid">
        <div className="hd-record__main">
          <PhotoGallery
            owner={{ kind: "firearm", id: firearm.id }}
            thumbnailPhotoId={firearm.thumbnailPhotoId}
            onChanged={handleMediaChanged}
          />

          <section className="hd-panel" aria-labelledby="identification-title">
            <header className="hd-panel__head">
              <h2 className="hd-panel__title" id="identification-title">
                Identification
              </h2>
            </header>
            <dl className="hd-facts">
              <Fact label="Origin">{originLabel(firearm.origin)}</Fact>
              {firearm.yearOfManufacture != null && (
                <Fact label="Year of manufacture">{firearm.yearOfManufacture}</Fact>
              )}
              {countryOfManufactureDisplay(firearm) && (
                <Fact label="Country of manufacture">{countryOfManufactureDisplay(firearm)}</Fact>
              )}
              {firearm.importerName && <Fact label="Importer">{firearm.importerName}</Fact>}
            </dl>
          </section>

          {hasOriginalMarks(firearm) && (
            <section className="hd-panel" aria-labelledby="original-marks-title">
              <header className="hd-panel__head">
                <h2 className="hd-panel__title" id="original-marks-title">
                  Original maker's marks
                </h2>
              </header>
              <dl className="hd-facts">
                <Fact label="Maker">{firearm.originalMake}</Fact>
                <Fact label="Model">{firearm.originalModel}</Fact>
                <Fact label="Serial number">{firearm.originalSerialNumber}</Fact>
              </dl>
            </section>
          )}

          {firearm.registrationClassId != null && (
            <section className="hd-panel" aria-labelledby="registration-title">
              <header className="hd-panel__head">
                <h2 className="hd-panel__title" id="registration-title">
                  Registration
                </h2>
                <button type="button" className="hd-link" onClick={() => editField("registration")}>
                  Edit
                </button>
              </header>
              <dl className="hd-facts">
                <Fact label="Registered as">
                  {registrationClasses.classes.find(
                    (item) => item.id === firearm.registrationClassId,
                  )?.name ?? "—"}
                </Fact>
                {firearm.registrationForm && <Fact label="Form">{firearm.registrationForm}</Fact>}
                {firearm.registrationApproved && (
                  <Fact label="Approved">{formatDate(firearm.registrationApproved)}</Fact>
                )}
                {firearm.registeredTo && <Fact label="Registered to">{firearm.registeredTo}</Fact>}
              </dl>
            </section>
          )}

          {hasPhysicalDetails(firearm) && (
            <section className="hd-panel" aria-labelledby="physical-title">
              <header className="hd-panel__head">
                <h2 className="hd-panel__title" id="physical-title">
                  Physical details
                </h2>
              </header>
              <dl className="hd-facts">
                {firearm.barrelLengthHundredths != null && (
                  <Fact label="Barrel length">{`${formatInches(firearm.barrelLengthHundredths)} in`}</Fact>
                )}
                {firearm.overallLengthHundredths != null && (
                  <Fact label="Overall length">
                    {`${formatInches(firearm.overallLengthHundredths)} in`}
                  </Fact>
                )}
                {firearm.weightTenthsOz != null && (
                  <Fact label="Weight">{formatWeight(firearm.weightTenthsOz)}</Fact>
                )}
                {firearm.capacity != null && (
                  <Fact label="Capacity">
                    {`${firearm.capacity} ${firearm.capacity === 1 ? "round" : "rounds"}`}
                  </Fact>
                )}
                {firearm.finish && <Fact label="Finish">{firearm.finish}</Fact>}
                {firearm.condition && (
                  <Fact label="Condition">{conditionLabel(firearm.condition)}</Fact>
                )}
              </dl>
            </section>
          )}

          <section className="hd-panel" aria-labelledby="notes-title">
            <header className="hd-panel__head">
              <h2 className="hd-panel__title" id="notes-title">
                Condition and notes
              </h2>
            </header>
            <TextBlock
              text={firearm.notes}
              empty="No notes recorded."
              onAdd={() => editField("notes")}
            />
          </section>

          {/* 006 FR-012: records mounted on this one, between
              the notes and the free-text accessories note, which is unchanged. */}
          {!disposed && (
            <MountedSection
              record={label}
              mounted={firearm.mount.mounted}
              onNewAccessory={() => setDialog("mountNew")}
              onChangeMounted={() => editField("mounted")}
            />
          )}

          {/* Not a labeled region: the edit form's field is labeled "Accessories". */}
          <div className="hd-panel">
            <header className="hd-panel__head">
              <h2 className="hd-panel__title">Accessories</h2>
            </header>
            <TextBlock
              text={firearm.accessories}
              empty="No accessories recorded."
              onAdd={() => editField("accessories")}
            />
          </div>

          <section className="hd-panel" aria-labelledby="history-title">
            <header className="hd-panel__head">
              <h2 className="hd-panel__title" id="history-title">
                History
              </h2>
            </header>
            <dl className="hd-facts">
              <Fact label="How acquired">{acquisitionTypeLabel(firearm.acquisitionType)}</Fact>
              <Fact label="Acquired from">{firearm.acquisitionSource}</Fact>
              <Fact label="Date acquired">
                {firearm.acquisitionDate && formatDate(firearm.acquisitionDate)}
              </Fact>
              <Fact label="Price paid">
                {firearm.acquisitionPrice != null && formatDollars(firearm.acquisitionPrice)}
              </Fact>
              {disposed && (
                <>
                  <Fact label="Disposition">{dispositionLabel(firearm.dispositionType)}</Fact>
                  <Fact label="Transferred to">{firearm.dispositionRecipient}</Fact>
                  <Fact label="Date">{formatDate(firearm.dispositionDate)}</Fact>
                  <Fact label="Price received">{formatDollars(firearm.dispositionPrice)}</Fact>
                </>
              )}
            </dl>
            <DispositionHistoryList entries={firearm.dispositionHistory} />
            <p className="hd-record__stamp">
              Record added {formatDate(firearm.createdAt.slice(0, 10))}
              {firearm.updatedAt !== firearm.createdAt &&
                ` · last changed ${formatDate(firearm.updatedAt.slice(0, 10))}`}
            </p>
          </section>
        </div>

        <aside className="hd-record__side">
          <section className="hd-panel" aria-labelledby="coverage-title">
            <header className="hd-panel__head">
              <h2 className="hd-panel__title" id="coverage-title">
                Insurance
              </h2>
              {!disposed && (
                <Button size="sm" icon="shield" onClick={() => setDialog("coverage")}>
                  {policy ? "Edit coverage" : "Assign"}
                </Button>
              )}
            </header>
            <div className={`hd-coverage hd-coverage--${coverage.tone}`}>
              <p className="hd-coverage__label">
                <Icon
                  name={
                    coverage.tone === "warn" ? "alert" : coverage.tone === "ok" ? "check" : "shield"
                  }
                  size={18}
                />
                {coverage.label}
              </p>
              <p className="hd-coverage__detail">{coverage.detail}</p>
            </div>
            {coveringPolicy && (
              <dl className="hd-facts hd-facts--compact">
                <Fact label="Policy">
                  <button
                    type="button"
                    className="hd-link"
                    onClick={() => open({ page: "policy", id: coveringPolicy.id })}
                  >
                    {coveringPolicy.name}
                  </button>
                </Fact>
                <Fact label="Coverage">
                  {policy
                    ? `Scheduled, ${formatDollars(firearm.scheduledCoverageAmount)}`
                    : "Unscheduled coverage"}
                </Fact>
                <Fact label="Term">{expiryLabel(coveringPolicy)}</Fact>
              </dl>
            )}
          </section>

          <DocumentList owner={{ kind: "firearm", id: firearm.id }} />
        </aside>
      </div>

      <RunningHead
        anchor={bar}
        headingId="record-name"
        title={name}
        stamp={firearm.serialNumber}
        actions={actions("sm")}
      />

      <Dialog
        open={dialog === "edit"}
        onOpenChange={(open) => !open && setDialog(null)}
        title={`Edit ${name}`}
        size="lg"
        bare
      >
        <FirearmForm
          initialValues={firearm}
          focusField={editFocus}
          onSubmit={handleUpdate}
          onCancel={() => setDialog(null)}
        />
      </Dialog>

      <DisposeDialog
        open={dialog === "dispose"}
        onOpenChange={(open) => !open && setDialog(null)}
        firearm={firearm}
        onDispose={handleDispose}
        mount={firearm.mount}
        onMountChanged={refresh}
      />

      {dialog === "restoreBackup" && (
        <RestoreFromBackupDialog
          open
          onOpenChange={(open) => !open && setDialog(null)}
          subject={{ kind: "firearm", id, name }}
          onRestored={() => {
            review.clear();
            void handleMediaChanged();
          }}
        />
      )}

      <RestoreDialog
        open={dialog === "restore"}
        onOpenChange={(open) => !open && setDialog(null)}
        firearm={firearm}
        onRestore={handleRestore}
      />

      <CoverageDialog
        open={dialog === "coverage"}
        onOpenChange={(open) => !open && setDialog(null)}
        firearm={firearm}
        onSave={handleCoverage}
      />

      <NewAccessoryDialog
        open={dialog === "mountNew"}
        onOpenChange={(open) => !open && setDialog(null)}
        record={label}
      />

      <ConfirmDialog
        open={dialog === "delete"}
        onOpenChange={(open) => !open && setDialog(null)}
        title={`Delete ${name}?`}
        description={
          disposed
            ? "This erases the record entirely, including its photos, documents, and disposition history. It can't be undone."
            : "This erases the record entirely, including its photos and documents. It can't be undone. If you sold or transferred it, mark it disposed instead to keep its history."
        }
        confirmLabel="Delete firearm"
        onConfirm={handleDelete}
      >
        {directlyMounted(firearm.mount.mounted).length > 0 && (
          <DeleteMountedNote mounted={firearm.mount.mounted} />
        )}
      </ConfirmDialog>
    </div>
  );
}

/** The plate's picture: the designated photo at full resolution (the
 * small thumbnail shows until the original has faded in), or the type drawing.
 * Shared with the accessory record page (006 contracts/ui-accessories.md §12). */
export function PlateFigure({
  thumbnailPhotoId,
  typeKey,
}: {
  thumbnailPhotoId: number | null;
  typeKey: string;
}) {
  const scope = useSessionScope();
  const [original, setOriginal] = useState<string | null>(null);
  // How far the original with this URL has come up: loaded, then faded in.
  const [loaded, setLoaded] = useState<string | null>(null);
  const [covering, setCovering] = useState<string | null>(null);

  useEffect(() => {
    setOriginal(null);
    if (thumbnailPhotoId == null) return;
    let url: string | null = null;
    let canceled = false;
    onePhotoAtATime(
      scope,
      "header",
      () => !canceled,
      () => mediaService.getPhotoOriginal(scope, thumbnailPhotoId),
    )
      .then((buffer) => {
        if (canceled || !buffer) return;
        url = URL.createObjectURL(new Blob([buffer]));
        setOriginal(url);
      })
      .catch(() => {
        // Keep showing the thumbnail.
      });
    return () => {
      canceled = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [scope, thumbnailPhotoId]);

  return (
    <div className="hd-plate__figure">
      {/* Hidden once the original has covered it: an older thumbnail may be
          turned differently and show around it (#449). */}
      <FirearmThumbnail
        className={`hd-plate__thumb${original && covering === original ? " hd-plate__thumb--covered" : ""}`}
        thumbnailPhotoId={thumbnailPhotoId}
        genericThumbnailKey={typeKey}
      />
      {original && (
        <img
          className={`hd-plate__photo${loaded === original ? " hd-plate__photo--loaded" : ""}`}
          src={original}
          alt=""
          onLoad={() => setLoaded(original)}
          onAnimationEnd={() => setCovering(original)}
        />
      )}
    </div>
  );
}

/** specs/002-firearm-identification: the country a re-imported firearm
 * displays (and searches) is always "United States", never stored
 * (002 data-model.md's "Derived display values"). */
function countryOfManufactureDisplay(firearm: Firearm): string | null {
  return firearm.origin === "reimported" ? "United States" : firearm.countryOfManufacture;
}

/** 002 US2-2: the "Original maker's marks"
 * block renders only when at least one of the three values is recorded. */
function hasOriginalMarks(firearm: Firearm): boolean {
  return Boolean(firearm.originalMake || firearm.originalModel || firearm.originalSerialNumber);
}

/** Whether any of 001 FR-039's six optional details is recorded, so a record
 * with none shows no empty panel. */
function hasPhysicalDetails(firearm: Firearm): boolean {
  return (
    firearm.barrelLengthHundredths != null ||
    firearm.overallLengthHundredths != null ||
    firearm.weightTenthsOz != null ||
    firearm.capacity != null ||
    Boolean(firearm.finish) ||
    firearm.condition != null
  );
}

/** One title block cell. `note` is a quiet line under the value, in its own
 * `dd` so the label and the value keep their places in the row (023 FR-011,
 * contracts/ui-review-dates.md §2). */
export function TitleCell({
  label,
  note,
  mark,
  children,
}: {
  label: string;
  note?: ReactNode;
  /** The Changed tag and revert of a one-click action (036 FR-013), after the label. */
  mark?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="hd-titleblock__cell">
      <dt>
        {label}
        {mark ? <> {mark}</> : null}
      </dt>
      <dd>{children}</dd>
      {note ? <dd className="hd-titleblock__note">{note}</dd> : null}
    </div>
  );
}

export function Fact({ label, children }: { label: string; children: ReactNode }) {
  const empty = children == null || children === false || children === "" || children === "—";
  return (
    <div className="hd-facts__row">
      <dt>{label}</dt>
      <dd className={empty ? "hd-muted" : undefined}>{empty ? "Not recorded" : children}</dd>
    </div>
  );
}

export function TextBlock({
  text,
  empty,
  onAdd,
}: {
  text: string | null;
  empty: string;
  onAdd: () => void;
}) {
  if (!text) {
    return (
      <p className="hd-panel__empty">
        {empty}{" "}
        <button type="button" className="hd-link" onClick={onAdd}>
          Add
        </button>
      </p>
    );
  }
  return <p className="hd-textblock">{text}</p>;
}
