/** What a record or policy form keeps of its state: the text of the dialog on
 * top only while there is some, so every other draft is as it was before. */
export function draftWithLocationText<
  T extends { newLocationName: string; newLocationNotes: string },
>(form: T): { values: unknown; holdsText: boolean } {
  const { newLocationName, newLocationNotes, ...rest } = form;
  const holdsText = newLocationName !== "" || newLocationNotes !== "";
  return { values: holdsText ? form : rest, holdsText };
}
