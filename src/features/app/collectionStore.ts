import type { ReviewPeriods } from "../review/types";
import { createContext, useContext } from "react";
import type { AccessoryKindsOutput, AccessorySummary } from "../accessories/types";
import type { FirearmSummary } from "../browse/types";
import type {
  ActionTypesOutput,
  FirearmTypesOutput,
  RegistrationClassesOutput,
} from "../firearms/types";
import type { InsurancePolicy, ValueSummary } from "../insurance/types";
import type { ListStorageLocationsOutput } from "../locations/types";

/**
 * Everything the app shows about the collection as a whole: every firearm's
 * browse summary (active and disposed), the value summary, and the policy
 * list. Re-fetched in full after every mutating command, so no view can
 * show a stale total or warning (001 FR-015, SC-003) — there is no separate
 * "refresh" action.
 */
export interface CollectionState {
  firearms: FirearmSummary[];
  firearmsById: Map<number, FirearmSummary>;
  /** Every accessory's browse summary (active and disposed), beside
   * `firearms` and refreshed with them, so a name resolves without another
   * call (006 research.md §20). */
  accessories: AccessorySummary[];
  accessoriesById: Map<number, AccessorySummary>;
  summary: ValueSummary | null;
  /** 023 FR-013: the periods `valueOverdue` and the date filters use; unknown
   * until the lists first load. */
  reviewPeriods?: ReviewPeriods;
  /** 029 FR-002: the storage locations by name, with what is kept at each; unknown
   * until the collection first loads. */
  storageLocations?: ListStorageLocationsOutput;
  policies: InsurancePolicy[];
  policiesById: Map<number, InsurancePolicy>;
  /** 004 FR-017: the fixed action list and
   * its mapping to firearm types, loaded once per open database. */
  actionTypes: ActionTypesOutput;
  /** The action list couldn't be loaded, so Action offers nothing to
   * choose; the form says so. The backend still checks every save. */
  actionTypesFailed: boolean;
  /** 005 FR-001/FR-003: the fixed firearm types
   * and the fields each omits, loaded once per open database. */
  firearmTypes: FirearmTypesOutput;
  /** The type list couldn't be loaded, so Type offers nothing to choose;
   * the form says so. The backend still checks every save. */
  firearmTypesFailed: boolean;
  /** 006 FR-001: the accessory kinds (offered or not,
   * in sort order), loaded once per open database. */
  accessoryKinds: AccessoryKindsOutput;
  /** The kind list couldn't be loaded, so Kind offers nothing to choose;
   * the form says so. The backend still checks every save. */
  accessoryKindsFailed: boolean;
  /** 005 FR-007: the fixed registration
   * classifications, loaded once per open database. */
  registrationClasses: RegistrationClassesOutput;
  /** The list couldn't be loaded, so Registered as offers only Unspecified;
   * the form says so. The backend still checks every save. */
  registrationClassesFailed: boolean;
  loaded: boolean;
  error: string | null;
  /** Increments after every refresh; views keyed on it refetch their own
   * detail data (a record, a filtered browse list). */
  revision: number;
  refresh: () => Promise<void>;
}

export const CollectionContext = createContext<CollectionState | null>(null);

export function useCollection(): CollectionState {
  const state = useContext(CollectionContext);
  if (!state) throw new Error("useCollection must be used inside CollectionProvider");
  return state;
}

/** Before the list has loaded, or outside a provider: no locations. */
export const NO_STORAGE_LOCATIONS: ListStorageLocationsOutput = {
  locations: [],
  unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
};

/** The storage locations, for a view that may render on its own (as the
 * tests do): none without a provider, rather than an error. */
export function useStorageLocations(): ListStorageLocationsOutput {
  return useContext(CollectionContext)?.storageLocations ?? NO_STORAGE_LOCATIONS;
}

/** Before the list has loaded, or outside a provider: no actions to offer. */
export const NO_ACTION_TYPES: ActionTypesOutput = { actions: [], allowedByFirearmType: {} };

/** The action list and mapping, for a form that may render on its own (as
 * the form's tests do): empty without a provider, rather than an error.
 * `failed` says the provider tried and couldn't load them. */
export function useActionTypes(): ActionTypesOutput & { failed: boolean } {
  const collection = useContext(CollectionContext);
  return {
    ...(collection?.actionTypes ?? NO_ACTION_TYPES),
    failed: collection?.actionTypesFailed ?? false,
  };
}

/** Before the list has loaded, or outside a provider: no types to offer. */
export const NO_FIREARM_TYPES: FirearmTypesOutput = { types: [] };

/** The firearm types, for a view that may render on its own (as the tests
 * do): empty without a provider, rather than an error. `failed` says the
 * provider tried and couldn't load them. */
export function useFirearmTypes(): FirearmTypesOutput & { failed: boolean } {
  const collection = useContext(CollectionContext);
  return {
    ...(collection?.firearmTypes ?? NO_FIREARM_TYPES),
    failed: collection?.firearmTypesFailed ?? false,
  };
}

/** Before the list has loaded, or outside a provider: no kinds to offer. */
export const NO_ACCESSORY_KINDS: AccessoryKindsOutput = { kinds: [] };

/** The accessory kinds, for a view that may render on its own (as the tests
 * do): empty without a provider, rather than an error. `failed` says the
 * provider tried and couldn't load them. */
export function useAccessoryKinds(): AccessoryKindsOutput & { failed: boolean } {
  const collection = useContext(CollectionContext);
  return {
    ...(collection?.accessoryKinds ?? NO_ACCESSORY_KINDS),
    failed: collection?.accessoryKindsFailed ?? false,
  };
}

/** Before the list has loaded, or outside a provider: none to offer. */
export const NO_REGISTRATION_CLASSES: RegistrationClassesOutput = { classes: [] };

/** The registration classifications, for a view that may render on its own:
 * empty without a provider, rather than an error. */
export function useRegistrationClasses(): RegistrationClassesOutput & { failed: boolean } {
  const collection = useContext(CollectionContext);
  return {
    ...(collection?.registrationClasses ?? NO_REGISTRATION_CLASSES),
    failed: collection?.registrationClassesFailed ?? false,
  };
}

/** "Glock 19", or `Glock 19 “Old Faithful”` when it has a nickname (001 FR-031)
 * — the display name for a firearm wherever it is named in plain text. */
export function firearmName(firearm: {
  make: string;
  model: string;
  nickname?: string | null;
}): string {
  const name = `${firearm.make} ${firearm.model}`;
  return firearm.nickname ? `${name} “${firearm.nickname}”` : name;
}
