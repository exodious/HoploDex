import { useState } from "react";
import { Checkbox, ConfirmDialog } from "../../components";

interface Props {
  open: boolean;
  /** The copy's name, as its own file says it. */
  name: string;
  onMove: () => void | Promise<unknown>;
  onOpenChange: (open: boolean) => void;
}

/** A linked copy of another computer is never opened here as it stands; it
 * moves here only after the person says the old one is out of use (042 FR-014).
 * The passphrase is typed in the app's own window, never on this page. */
export function MoveHereDialog({ open, name, onMove, onOpenChange }: Props) {
  const [confirmed, setConfirmed] = useState(false);
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) setConfirmed(false);
        onOpenChange(next);
      }}
      title="Move this copy here?"
      description={`${name} belongs to another computer. Moving it here makes this computer its home. HoploDex asks for its passphrase in the passphrase window.`}
      confirmLabel="Move"
      destructive={false}
      confirmDisabled={!confirmed}
      onConfirm={onMove}
    >
      <Checkbox
        label="This copy is no longer used on any other computer"
        checked={confirmed}
        onCheckedChange={setConfirmed}
      />
    </ConfirmDialog>
  );
}
