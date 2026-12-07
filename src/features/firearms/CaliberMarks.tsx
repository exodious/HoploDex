import { Button } from "../../components";

/** 004 FR-005: marked as a guess in words, not by color alone. */
export function GuessTag({ fieldId }: { fieldId: string }) {
  return (
    <span className="hd-guess-tag" aria-describedby={`${fieldId}-hint`}>
      Guess
    </span>
  );
}

/** 004 contracts/ui-entry.md §3: what the cartridge derives, beside a caliber
 * the user has edited. */
export function CaliberSuggestion({
  suggestion,
  onUse,
}: {
  suggestion: string;
  onUse: () => void;
}) {
  return (
    <p className="hd-caliber-suggestion">
      <span>The cartridge suggests “{suggestion}”.</span>
      <Button variant="secondary" size="sm" onClick={onUse}>
        Use {suggestion}
      </Button>
    </p>
  );
}
