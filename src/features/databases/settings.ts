import { outOfReachText } from "./outOfReach";
import type { BackupLocation, CollectionSettings } from "./types";

/** A new database's backup settings, as the `collection_settings` defaults in
 * src-tauri/core/src/db/migrations/0001_initial.sql give them (003 FR-024, FR-026), and a
 * computer's lock settings before it chooses, as `LockSettings::default` in
 * src-tauri/core/src/models/database.rs gives them (043 FR-002). */
export const DEFAULT_SETTINGS = {
  backupsEnabled: true,
  keepCount: 5,
  idleMinutes: 10,
  onScreenLock: true,
} as const;

/** The periods a saved passphrase may be limited to (044 FR-001), in days, as
 * `PASSPHRASE_PERIOD_DAYS` in src-tauri/core/src/models/database.rs, which
 * stays the authority. */
export const PASSPHRASE_PERIODS = [
  { days: 1, label: "1 day" },
  { days: 3, label: "3 days" },
  { days: 7, label: "1 week" },
  { days: 14, label: "2 weeks" },
  { days: 30, label: "1 month" },
] as const;

export function passphrasePeriodLabel(days: number): string {
  return PASSPHRASE_PERIODS.find((period) => period.days === days)?.label ?? `${days} days`;
}

/** "1 minute", "15 minutes", "2 hours". */
export function minutesLabel(minutes: number): string {
  if (minutes % 60 === 0 && minutes >= 60) {
    const hours = minutes / 60;
    return `${hours} ${hours === 1 ? "hour" : "hours"}`;
  }
  return `${minutes} ${minutes === 1 ? "minute" : "minutes"}`;
}

/** One setting, as the guide shows it: what it is here,
 * and what it would be had nobody changed it. */
export interface SettingRow {
  label: string;
  value: string;
  /** The default, said the same way as `value`. */
  defaultValue: string;
  /** Something about this computer, such as a folder that isn't there. */
  note?: string;
}

const onOff = (on: boolean) => (on ? "On" : "Off");

/** What to say about a backup location that isn't there on this computer, or
 * `undefined` when it is: out of this copy's reach (a Flatpak) is said with
 * the fix (011 FR-004). */
export function unavailableNote(
  location: Pick<BackupLocation, "path" | "available" | "unavailableReason">,
): string | undefined {
  if (location.available) return undefined;
  return location.unavailableReason === "outOfReach"
    ? outOfReachText("folder", location.path)
    : "Not available on this computer";
}

/** The backup settings of an open database, beside their defaults. */
export function backupRows(backups: CollectionSettings["backups"]): SettingRow[] {
  const nextToDatabase = "Next to the database";
  return [
    {
      label: "Automatic backups",
      value: onOff(backups.enabled),
      defaultValue: onOff(DEFAULT_SETTINGS.backupsEnabled),
    },
    {
      label: "Backups kept",
      value: String(backups.keepCount),
      defaultValue: String(DEFAULT_SETTINGS.keepCount),
    },
    {
      label: "Folder",
      value: backups.location.kind === "default" ? nextToDatabase : backups.location.path,
      defaultValue: nextToDatabase,
      note: unavailableNote(backups.location),
    },
  ];
}

/** This computer's lock settings, beside their defaults. */
export function lockRows(
  lock: CollectionSettings["lock"],
  screenLockSupported: boolean,
): SettingRow[] {
  const idle = (minutes: number) => `After ${minutesLabel(minutes)}`;
  return [
    {
      label: "Lock when not in use",
      value: idle(lock.idleMinutes),
      defaultValue: idle(DEFAULT_SETTINGS.idleMinutes),
    },
    // Always on (043 FR-005), so it is never different from its default.
    { label: "Lock at sleep", value: onOff(true), defaultValue: onOff(true) },
    {
      label: "Lock when the screen locks",
      value: onOff(screenLockSupported && lock.onScreenLock),
      // Off by default too where it can't be reported: nobody changed it (043 FR-012).
      defaultValue: onOff(screenLockSupported && DEFAULT_SETTINGS.onScreenLock),
      note: screenLockSupported ? undefined : "Not available on this computer",
    },
  ];
}
