import { useEffect, useState } from "react";
import { Badge, Button, Icon, InsuranceWarningBadge } from "../../components";
import { formatDollars } from "../../lib/money";
import { useCollection, useStorageLocations } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { useSessionScope } from "../session/sessionScope";
import { blanketAt } from "../insurance/coverage";
import { describeCounts } from "../mounts/recordCounts";
import { AddToLocationDialog } from "./AddToLocationDialog";
import { DeleteLocationDialog } from "./DeleteLocationDialog";
import { LocationFormDialog } from "./LocationFormDialog";
import { keptText } from "./words";
import { NO_STORAGE_LOCATION } from "./types";
import type { LocationSummary } from "./types";
import "../browse/collection.css";
import "./locations.css";

/** The unscheduled policy covering a place: its name, linking to its page, and
 * a badge when it doesn't say where it applies; or that none does (029 FR-002). */
function CoveringPolicy({ location }: { location: number | null }) {
  const { summary } = useCollection();
  const { open } = useNavigation();
  const covering = blanketAt(summary, location);
  if (!covering) {
    return (
      <Badge tone="warn" icon="alert">
        No unscheduled coverage
      </Badge>
    );
  }
  return (
    <>
      <button
        type="button"
        className="hd-link"
        onClick={() => open({ page: "policy", id: covering.policyId })}
      >
        {covering.policyName}
      </button>
      {covering.coversEveryStorageLocation == null && (
        <InsuranceWarningBadge kind="locations_not_recorded" />
      )}
    </>
  );
}

/** Where the collection is kept (029 FR-002): every storage location with what
 * is kept there and its value, and the actions on each. Records with no location
 * have a row of their own. */
export function StorageLocationsPage() {
  const { loaded, refresh, firearms, accessories } = useCollection();
  const { locations, unassigned } = useStorageLocations();
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<LocationSummary | null>(null);
  const [deleting, setDeleting] = useState<LocationSummary | null>(null);
  const [filling, setFilling] = useState<LocationSummary | null>(null);
  // Pending changes the user resumed for a location reopen its dialog (003
  // FR-039), which takes them as its unsaved input.
  const scope = useSessionScope();
  useEffect(() => {
    const resumed = scope.resumed?.draft;
    if (resumed?.kind !== "location") return;
    if (resumed.mode === "add") setAdding(true);
    else {
      const location = locations.find((l) => l.id === resumed.targetId);
      if (location) setEditing(location);
      else if (loaded) void scope.resumeFailed("The storage location wasn't found.");
    }
  }, [scope, locations, loaded]);

  const total = locations.reduce((n, l) => n + l.value, 0) + unassigned.value;
  const hasUnassigned = unassigned.firearmCount + unassigned.accessoryCount > 0;
  const activeCount =
    firearms.filter((f) => f.status === "active").length +
    accessories.filter((a) => a.status === "active").length;

  if (loaded && locations.length === 0) {
    return (
      <>
        <header className="hd-page-head">
          <div>
            <h1 className="hd-page-title">Storage locations</h1>
          </div>
        </header>
        <div className="hd-empty">
          <Icon name="folder" size={28} />
          <h2 className="hd-empty__title">Say where everything is kept</h2>
          <p className="hd-empty__text">
            Add a storage location for each place you keep firearms and accessories, such as home or
            a cabin. Each record can then say where it is, and each policy's unscheduled insurance
            coverage can apply to the places you choose.
          </p>
          <div className="hd-empty__actions">
            <Button variant="primary" icon="plus" onClick={() => setAdding(true)}>
              Add storage location
            </Button>
          </div>
        </div>
        <LocationFormDialog open={adding} onOpenChange={setAdding} />
      </>
    );
  }

  return (
    <>
      <header className="hd-page-head">
        <div>
          <h1 className="hd-page-title">Storage locations</h1>
          <p className="hd-page-sub">
            <span className="hd-num">{locations.length}</span>{" "}
            {locations.length === 1 ? "location" : "locations"} holding{" "}
            <strong className="hd-num">{formatDollars(total)}</strong> across{" "}
            <span className="hd-num">{activeCount}</span> active{" "}
            {activeCount === 1 ? "record" : "records"}
          </p>
        </div>
        <Button variant="primary" icon="plus" onClick={() => setAdding(true)}>
          Add storage location
        </Button>
      </header>

      {/* The roles are spelled out: below 50em the rows stack as cards
          (033 FR-008), and a table laid out otherwise can lose them. */}
      <table className="hd-table hd-locations" role="table">
        <caption className="hd-sr-only">Storage locations</caption>
        <thead role="rowgroup">
          <tr role="row">
            <th scope="col" role="columnheader" className="hd-col--name">
              Location
            </th>
            <th scope="col" role="columnheader" className="hd-col--kept">
              Kept here
            </th>
            <th scope="col" role="columnheader" className="hd-table__num hd-col--value">
              Value
            </th>
            <th scope="col" role="columnheader" className="hd-col--coverage">
              Unscheduled coverage
            </th>
            <th scope="col" role="columnheader" className="hd-col--actions">
              <span className="hd-sr-only">Actions</span>
            </th>
          </tr>
        </thead>
        <tbody role="rowgroup">
          {locations.map((location) => (
            <tr key={location.id} className="hd-row" role="row">
              <th scope="row" role="rowheader" className="hd-locations__cell-name">
                <span className="hd-locations__name">{location.name}</span>
                {location.notes && <span className="hd-locations__notes">{location.notes}</span>}
              </th>
              <td role="cell" className="hd-col--kept">
                {keptText({
                  firearms: location.firearmCount,
                  accessories: location.accessoryCount,
                })}
                {location.disposedCount > 0 && (
                  <span className="hd-locations__notes">
                    and {location.disposedCount} disposed of
                  </span>
                )}
              </td>
              <td role="cell" className="hd-table__num hd-num hd-col--value" data-label="Value">
                {formatDollars(location.value)}
              </td>
              <td role="cell" className="hd-col--coverage" data-label="Unscheduled coverage">
                <div className="hd-locations__coverage">
                  <CoveringPolicy location={location.id} />
                </div>
              </td>
              <td role="cell" className="hd-col--actions">
                <div className="hd-locations__actions">
                  <Button size="sm" variant="secondary" onClick={() => setFilling(location)}>
                    Add firearms and accessories…
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={`Edit ${location.name}`}
                    onClick={() => setEditing(location)}
                  >
                    Edit
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={`Delete ${location.name}`}
                    onClick={() => setDeleting(location)}
                  >
                    Delete
                  </Button>
                </div>
              </td>
            </tr>
          ))}
          {hasUnassigned && (
            <tr className="hd-row hd-row--disposed" role="row">
              <th scope="row" role="rowheader" className="hd-locations__cell-name">
                <span className="hd-locations__name">{NO_STORAGE_LOCATION}</span>
              </th>
              <td role="cell" className="hd-col--kept">
                {describeCounts({
                  firearms: unassigned.firearmCount,
                  accessories: unassigned.accessoryCount,
                })}
              </td>
              <td role="cell" className="hd-table__num hd-num hd-col--value" data-label="Value">
                {formatDollars(unassigned.value)}
              </td>
              <td role="cell" className="hd-col--coverage" data-label="Unscheduled coverage">
                <div className="hd-locations__coverage">
                  <CoveringPolicy location={null} />
                </div>
              </td>
              <td role="cell" className="hd-col--actions" />
            </tr>
          )}
        </tbody>
      </table>

      <LocationFormDialog open={adding} onOpenChange={setAdding} />
      {editing && (
        <LocationFormDialog
          open
          onOpenChange={(open) => !open && setEditing(null)}
          location={editing}
        />
      )}
      {deleting && (
        <DeleteLocationDialog
          open
          onOpenChange={(open) => !open && setDeleting(null)}
          location={deleting}
          onDeleted={async () => {
            setDeleting(null);
            await refresh();
          }}
        />
      )}
      {filling && (
        <AddToLocationDialog
          open
          onOpenChange={(open) => !open && setFilling(null)}
          location={filling}
        />
      )}
    </>
  );
}
