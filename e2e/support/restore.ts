// What the restore-from-a-backup journeys share (031).

import fs from "node:fs";
import {
  $,
  $$,
  answerPassphrase,
  browser,
  chooseMenuItem,
  clickButton,
  clickEl,
  expect,
  settle,
} from "./ui";

/** A hang limit for the events these journeys wait for. */
export const HANG = 30000;

/** The backups of a database in `folder`. */
export function backupsIn(folder: string): string[] {
  return fs
    .readdirSync(folder)
    .filter((name) => name.endsWith(".hoplodex"))
    .sort()
    .map((name) => `${folder}/${name}`);
}

/** Renames the only backup in `folder` to yesterday's date, so that the next
 * close of a changed database makes another: one backup is made a day
 * (003 FR-025). Returns its new path. */
export function backdateBackup(folder: string): string {
  const [only, ...rest] = backupsIn(folder);
  expect(rest).toEqual([]);
  const day = new Date(Date.now() - 86_400_000);
  const pad = (n: number) => String(n).padStart(2, "0");
  const yesterday = `${day.getFullYear()}-${pad(day.getMonth() + 1)}-${pad(day.getDate())}`;
  const renamed = only.replace(/ \d{4}-\d{2}-\d{2} (?=\d{6} )/, ` ${yesterday} `);
  fs.renameSync(only, renamed);
  return renamed;
}

/** Changes the open database's passphrase, the native dialog's stand-in
 * answering it. */
export async function changePassphrase(current: string, passphrase: string) {
  answerPassphrase({ current, passphrase });
  await chooseMenuItem("button.hd-db-menu", "Change passphrase…", { settles: false });
  await browser.waitUntil(
    async () => (await $('[role="dialog"]').getText()).includes("The passphrase has been changed."),
    { timeout: HANG, timeoutMsg: "the passphrase change never finished" },
  );
  await clickButton("Done");
  await $('[role="dialog"]').waitForExist({ reverse: true, timeout: HANG });
}

/** In the restore dialog's list of backups, opens the `nth` (1 is the newest):
 * with `passphrase` typed in the native dialog, or with nothing queued for it
 * (`null`), and waits for `ready`. */
export async function openListedBackup(nth: number, passphrase: string | null, ready: string) {
  const radio = `.hd-restore-backups label:nth-of-type(${nth}) input`;
  await $(radio).waitForExist({ timeout: HANG });
  await settle();
  await clickEl(radio);
  if (passphrase !== null) answerPassphrase(passphrase);
  await clickEl('[role="dialog"] button[type="submit"]', { settles: false });
  await $(ready).waitForExist({ timeout: HANG });
  await settle();
}

/** Each listed backup's line, newest first. */
export async function listedBackups(): Promise<string[]> {
  await $$(".hd-restore-backups label")[0].waitForExist({ timeout: HANG });
  return browser.execute(() =>
    [...document.querySelectorAll(".hd-restore-backups label")].map((l) => l.textContent ?? ""),
  );
}
