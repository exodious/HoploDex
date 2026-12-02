import type { ReviewPeriods } from "../review/types";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { CommandFailure } from "../../services/tauriClient";
import { listAccessories, listAccessoryKinds } from "../accessories/accessoriesService";
import type { AccessoryKindsOutput, AccessorySummary } from "../accessories/types";
import * as browseService from "../browse/browseService";
import type { FirearmSummary } from "../browse/types";
import {
  listActionTypes,
  listFirearmTypes,
  listRegistrationClasses,
} from "../firearms/firearmsService";
import type {
  ActionTypesOutput,
  FirearmTypesOutput,
  RegistrationClassesOutput,
} from "../firearms/types";
import * as insuranceService from "../insurance/insuranceService";
import type { InsurancePolicy, ValueSummary } from "../insurance/types";
import * as locationService from "../locations/storageLocationService";
import type { ListStorageLocationsOutput } from "../locations/types";
import { loadDocumentOpening } from "../media/documentOpening";
import { useSessionScope } from "../session/sessionScope";
import {
  CollectionContext,
  NO_ACCESSORY_KINDS,
  NO_ACTION_TYPES,
  NO_FIREARM_TYPES,
  NO_REGISTRATION_CLASSES,
  NO_STORAGE_LOCATIONS,
} from "./collectionStore";
import type { CollectionState } from "./collectionStore";

export function CollectionProvider({ children }: { children: ReactNode }) {
  const scope = useSessionScope();
  const [firearms, setFirearms] = useState<FirearmSummary[]>([]);
  const [accessories, setAccessories] = useState<AccessorySummary[]>([]);
  // The list is fixed at run time (004 FR-017), so it is fetched once, beside the
  // policies but not with every refresh.
  const [actionTypes, setActionTypes] = useState<ActionTypesOutput>(NO_ACTION_TYPES);
  const [actionTypesFailed, setActionTypesFailed] = useState(false);
  const [firearmTypes, setFirearmTypes] = useState<FirearmTypesOutput>(NO_FIREARM_TYPES);
  const [firearmTypesFailed, setFirearmTypesFailed] = useState(false);
  const [accessoryKinds, setAccessoryKinds] = useState<AccessoryKindsOutput>(NO_ACCESSORY_KINDS);
  const [accessoryKindsFailed, setAccessoryKindsFailed] = useState(false);
  const [registrationClasses, setRegistrationClasses] =
    useState<RegistrationClassesOutput>(NO_REGISTRATION_CLASSES);
  const [registrationClassesFailed, setRegistrationClassesFailed] = useState(false);
  const [summary, setSummary] = useState<ValueSummary | null>(null);
  const [reviewPeriods, setReviewPeriods] = useState<ReviewPeriods | undefined>(undefined);
  const [policies, setPolicies] = useState<InsurancePolicy[]>([]);
  const [storageLocations, setStorageLocations] =
    useState<ListStorageLocationsOutput>(NO_STORAGE_LOCATIONS);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);

  const refresh = useCallback(async () => {
    try {
      const [listing, accessoryListing, valueSummary, policyList, locationList] = await Promise.all(
        [
          browseService.listFirearms(scope, { includeDisposed: true }),
          listAccessories(scope, { includeDisposed: true }),
          insuranceService.getValueSummary(scope),
          insuranceService.listInsurancePolicies(scope),
          locationService.listStorageLocations(scope),
        ],
      );
      setFirearms(listing.groups.flatMap((group) => group.firearms));
      setReviewPeriods(listing.reviewPeriods);
      setAccessories(accessoryListing.groups.flatMap((group) => group.accessories));
      setSummary(valueSummary);
      setPolicies(policyList);
      setStorageLocations(locationList);
      setError(null);
    } catch (e) {
      setError(
        e instanceof CommandFailure
          ? e.message
          : "The collection couldn't be loaded. Restart HoploDex to try again.",
      );
    } finally {
      setLoaded(true);
      setRevision((r) => r + 1);
    }
  }, [scope]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    let current = true;
    listActionTypes(scope).then(
      (list) => current && setActionTypes(list),
      // Without it Action offers just "Unspecified" and the form says so;
      // the backend still checks every save.
      () => current && setActionTypesFailed(true),
    );
    return () => {
      current = false;
    };
  }, [scope]);

  useEffect(() => {
    let current = true;
    listFirearmTypes(scope).then(
      (list) => current && setFirearmTypes(list),
      // Without it Type offers nothing and the form says so; the backend
      // still checks every save.
      () => current && setFirearmTypesFailed(true),
    );
    return () => {
      current = false;
    };
  }, [scope]);

  useEffect(() => {
    let current = true;
    listAccessoryKinds(scope).then(
      (list) => current && setAccessoryKinds(list),
      // Without it Kind offers nothing and the form says so; the backend
      // still checks every save.
      () => current && setAccessoryKindsFailed(true),
    );
    return () => {
      current = false;
    };
  }, [scope]);

  useEffect(() => {
    let current = true;
    listRegistrationClasses(scope).then(
      (list) => current && setRegistrationClasses(list),
      // Without it Registered as offers only Unspecified and the form says
      // so; the backend still checks every save.
      () => current && setRegistrationClassesFailed(true),
    );
    return () => {
      current = false;
    };
  }, [scope]);

  // This computer's "Open documents" setting is read once the collection is open, for the
  // document lists to follow. Until it is read, or if it can't be, the default "preview" holds.
  useEffect(() => {
    loadDocumentOpening().catch(() => {});
  }, []);

  const value = useMemo<CollectionState>(
    () => ({
      firearms,
      firearmsById: new Map(firearms.map((f) => [f.id, f])),
      accessories,
      accessoriesById: new Map(accessories.map((a) => [a.id, a])),
      summary,
      storageLocations,
      policies,
      policiesById: new Map(policies.map((p) => [p.id, p])),
      actionTypes,
      actionTypesFailed,
      firearmTypes,
      firearmTypesFailed,
      accessoryKinds,
      accessoryKindsFailed,
      registrationClasses,
      registrationClassesFailed,
      loaded,
      error,
      revision,
      refresh,
      reviewPeriods,
    }),
    [
      firearms,
      accessories,
      summary,
      storageLocations,
      policies,
      actionTypes,
      actionTypesFailed,
      firearmTypes,
      firearmTypesFailed,
      accessoryKinds,
      accessoryKindsFailed,
      registrationClasses,
      registrationClassesFailed,
      loaded,
      error,
      revision,
      refresh,
      reviewPeriods,
    ],
  );

  return <CollectionContext.Provider value={value}>{children}</CollectionContext.Provider>;
}
