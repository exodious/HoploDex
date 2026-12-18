// The words for a field group (041's names), shown above each choice (042 FR-008).
const LABELS: Record<string, string> = {
  added: "Added",
  deleted: "Deleted",
  record: "Whole record",
  notes: "Notes",
  name: "Name",
  storageLocation: "Storage location",
  coverage: "Insurance coverage",
  mainPhoto: "Main photo",
  mount: "Mounted on",
  dispositionHistory: "Disposition history",
};

/** `LABELS`, or the group's own name spelled out ("estimatedValue" → "Estimated value"). */
export function groupLabel(group: string): string {
  const known = LABELS[group];
  if (known) return known;
  const words = group.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}
