import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog, TextField } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { ChosenPathField } from "../import-export/ChosenPathField";
import type { Picked } from "./types";
import "../firearms/forms.css";
import "./linked-copies.css";

/** The database-name rule (042 FR-017): 120 characters, 200 bytes. */
const MAX_CHARS = 120;
const MAX_BYTES = 200;

export interface MakeLinkedCopyInput {
  thisName?: string;
  name: string;
  destinationToken: string;
}

interface Props {
  open: boolean;
  /** This copy has no name yet: asked only the first time. */
  needsOwnName: boolean;
  exchangeFolder: string | undefined;
  onChooseFolder: () => Promise<unknown>;
  onChooseDestination: () => Promise<Picked | null>;
  /** The passphrase is asked in the app's own window when this runs. */
  onSubmit: (input: MakeLinkedCopyInput) => Promise<unknown>;
  onExchangeNow: () => void;
  onOpenChange: (open: boolean) => void;
}

const nameProblem = (name: string): string | undefined => {
  if (name.trim() === "") return "Enter a name.";
  if (new TextEncoder().encode(name).length > MAX_BYTES) return "That name is too long.";
  return undefined;
};

/** Makes a linked copy: this copy's name the first time, the new copy's name,
 * the exchange folder if none is chosen on this computer, and where to save
 * the new copy (042 FR-013, FR-017). The passphrase is typed in the app's
 * native window, never here. */
export function MakeLinkedCopyForm(props: Props) {
  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      title="Make a linked copy"
      description="The new copy is a file you take to the other computer. Both copies then pass changes through the exchange folder."
      size="md"
      bare
    >
      {/* Mounted only while open, so every opening starts empty. */}
      <Form {...props} />
    </Dialog>
  );
}

function Form({
  needsOwnName,
  exchangeFolder,
  onChooseFolder,
  onChooseDestination,
  onSubmit,
  onExchangeNow,
  onOpenChange,
}: Props) {
  const [thisName, setThisName] = useState("");
  const [name, setName] = useState("");
  const [destination, setDestination] = useState<Picked | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [failure, setFailure] = useState<CommandFailure | Error | null>(null);
  const [pending, setPending] = useState(false);
  const [made, setMade] = useState<string | null>(null);

  const complete =
    !nameProblem(name) &&
    (!needsOwnName || !nameProblem(thisName)) &&
    exchangeFolder !== undefined &&
    destination !== null;

  async function choose(pick: () => Promise<unknown>, remember?: (picked: Picked) => void) {
    setFailure(null);
    try {
      const picked = await pick();
      if (picked && remember) remember(picked as Picked);
    } catch (e) {
      setFailure(e instanceof Error ? e : new Error("That couldn't be chosen."));
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    event.stopPropagation();
    if (!complete || pending || !destination) return;
    setPending(true);
    setFailure(null);
    setErrors({});
    try {
      await onSubmit({
        ...(needsOwnName ? { thisName: thisName.trim() } : {}),
        name: name.trim(),
        destinationToken: destination.token,
      });
      setMade(name.trim());
    } catch (e) {
      if (e instanceof CommandFailure && e.code === "PASSPHRASE_CANCELED") {
        // Canceled in the passphrase window: nothing was made.
      } else if (e instanceof CommandFailure && e.fieldErrors) {
        setErrors(e.fieldErrors);
      } else {
        setFailure(e instanceof Error ? e : new Error("The copy couldn't be made."));
      }
    } finally {
      setPending(false);
    }
  }

  if (made !== null) {
    return (
      <div className="hd-dialog__form">
        <div className="hd-dialog__body hd-form-section" role="status">
          <p>{`Made a linked copy, “${made}”.`}</p>
          <p>
            Next, move that file to the other computer, open it there, and choose the same exchange
            folder.
          </p>
        </div>
        <footer className="hd-dialog__footer">
          <Button variant="primary" onClick={() => onOpenChange(false)} autoFocus>
            Done
          </Button>
        </footer>
      </div>
    );
  }

  return (
    <form className="hd-dialog__form" onSubmit={(e) => void submit(e)} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {failure && (
          <div className="hd-banner hd-banner--error" role="alert">
            <p>{failure.message}</p>
            {failure instanceof CommandFailure && failure.code === "LINK_CHANGES_WAITING" && (
              <Button size="sm" onClick={onExchangeNow}>
                Exchange now
              </Button>
            )}
          </div>
        )}
        {needsOwnName && (
          <TextField
            label="Name of this copy"
            value={thisName}
            maxLength={MAX_CHARS}
            error={errors.thisName}
            hint="How the other copies will name this computer's copy."
            onChange={(event) => setThisName(event.target.value)}
            autoComplete="off"
            autoFocus
            required
          />
        )}
        <TextField
          label="Name of the new copy"
          value={name}
          maxLength={MAX_CHARS}
          error={errors.newName}
          onChange={(event) => setName(event.target.value)}
          autoComplete="off"
          autoFocus={!needsOwnName}
          required
        />
        {exchangeFolder === undefined && (
          <ChosenPathField
            label="Exchange folder"
            value="None chosen"
            chooseLabel="Choose folder…"
            onChoose={() => void choose(onChooseFolder)}
            hint="The folder both computers can reach, such as one on a shared drive."
          />
        )}
        <ChosenPathField
          label="Save the new copy in"
          value={destination?.label ?? "None chosen"}
          chooseLabel="Choose where to save it…"
          onChoose={() => void choose(onChooseDestination, setDestination)}
          error={errors.destination}
          hint="HoploDex then asks for this collection's passphrase in its own window."
        />
      </div>
      <footer className="hd-dialog__footer">
        <Button onClick={() => onOpenChange(false)}>Cancel</Button>
        <Button type="submit" variant="primary" disabled={!complete} pending={pending}>
          Make a linked copy
        </Button>
      </footer>
    </form>
  );
}
