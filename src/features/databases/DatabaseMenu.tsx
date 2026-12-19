import { useContext, useEffect, useState } from "react";
import { Button, Icon, LOCK_SHORTCUT, Menu, MenuItem, MenuSeparator } from "../../components";
import { CollectionContext } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { useSession } from "../session/sessionStore";
import { ChangePassphraseDialog } from "./ChangePassphraseDialog";
import { DatabaseGuide } from "./DatabaseGuide";
import { DatabaseSettingsDialog } from "./DatabaseSettingsDialog";
import { RestoreFromBackupDialog } from "../restore/RestoreFromBackupDialog";
import { RestoreBackupDialog } from "./RestoreBackupDialog";
import "./databases.css";

/** The open database's menu, at the left of the top bar's tools
 * (003 contracts/ui-databases.md §4), with a lock button beside it. Its label
 * is always "Database": the window's title names the open one. Locking
 * asks nothing (003 FR-035) and is the way to close the database from here; it
 * leads to the chooser, which opens this database or another. The menu also
 * holds the database's settings, the passphrase change, the restore dialog and
 * the guide (003 contracts/ui-databases.md §7, §8, §9 and §11 in turn). */
export function DatabaseMenu() {
  const collection = useContext(CollectionContext);
  const session = useSession();
  const navigation = useNavigation();
  const [dialog, setDialog] = useState<
    "settings" | "passphrase" | "restore" | "restoreRecords" | "guide" | null
  >(null);
  // Where the restore dialog was opened from, so closing it goes back there (#33): the Database
  // settings when that is where "Restore from a backup…" was chosen, the collection otherwise.
  const [restoreFrom, setRestoreFrom] = useState<"settings" | null>(null);
  const { settingsRequested, clearSettingsRequest } = session;

  // Asked for from a failed-backup notice before this database was opened.
  useEffect(() => {
    if (!settingsRequested) return;
    clearSettingsRequest();
    setDialog("settings");
  }, [settingsRequested, clearSettingsRequest]);

  if (!session.status) return null;
  const status = session.status;

  return (
    <>
      <Menu
        align="end"
        trigger={
          <Button variant="ghost" size="sm" className="hd-db-menu">
            Database
            <Icon name="chevronDown" size={16} />
          </Button>
        }
      >
        <MenuItem icon="lock" shortcut={LOCK_SHORTCUT} onSelect={() => void session.lockDatabase()}>
          Lock now
        </MenuItem>
        <MenuSeparator />
        <MenuItem onSelect={() => setDialog("settings")}>Database settings…</MenuItem>
        <MenuItem onSelect={() => setDialog("passphrase")}>Change passphrase…</MenuItem>
        <MenuItem
          onSelect={() => {
            setRestoreFrom(null);
            setDialog("restore");
          }}
        >
          Restore from a backup…
        </MenuItem>
        <MenuItem onSelect={() => setDialog("restoreRecords")}>
          Restore records from a backup…
        </MenuItem>
        <MenuItem onSelect={() => navigation.openDialog("linkedCopies")}>Linked copies…</MenuItem>
        <MenuSeparator />
        <MenuItem onSelect={() => setDialog("guide")}>About databases and security</MenuItem>
        <MenuItem onSelect={() => session.showAbout()}>About HoploDex</MenuItem>
      </Menu>
      <Button
        variant="ghost"
        size="sm"
        icon="lock"
        aria-label="Lock now"
        title={`Lock now (${LOCK_SHORTCUT})`}
        onClick={() => void session.lockDatabase()}
      />
      <DatabaseSettingsDialog
        open={dialog === "settings"}
        onOpenChange={(open) => setDialog(open ? "settings" : null)}
        status={status}
        onSaved={() => {
          void session.refreshStatus();
          // 023 US4-3: the lists' flags and the Insurance page's line follow
          // the review periods. Outside a collection (its tests) there is none.
          void collection?.refresh();
        }}
        onRestore={() => {
          setRestoreFrom("settings");
          setDialog("restore");
        }}
        onPassphraseSavedChange={() => void session.refreshStatus()}
      />
      {dialog === "passphrase" && (
        <ChangePassphraseDialog
          open
          onOpenChange={(open) => setDialog(open ? "passphrase" : null)}
        />
      )}
      {dialog === "restore" && (
        <RestoreBackupDialog
          open
          onOpenChange={(open) => setDialog(open ? "restore" : restoreFrom)}
          name={status.name}
          onChangeLocation={() => setDialog("settings")}
        />
      )}
      {dialog === "restoreRecords" && (
        <RestoreFromBackupDialog
          open
          onOpenChange={(open) => setDialog(open ? "restoreRecords" : null)}
          onRestored={() => void collection?.refresh()}
        />
      )}
      <DatabaseGuide
        open={dialog === "guide"}
        onOpenChange={(open) => setDialog(open ? "guide" : null)}
      />
    </>
  );
}
