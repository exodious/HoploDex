/** The answers on how a database stores photos, in the order offered
 * (040 FR-003, FR-004). */
export const PHOTO_SIZES = [
  {
    value: "full" as const,
    label: "Full size",
    description: "As added. The most detail for markings and insurance.",
  },
  {
    value: "smaller" as const,
    label: "Smaller copies",
    description:
      "Photos over 3200 pixels on the long side, or over 1.5 MiB, are stored as smaller copies.",
  },
];

export const PHOTO_DETAILS = [
  {
    value: "remove" as const,
    label: "Remove all",
    description: "Location, date, camera and the rest.",
  },
  {
    value: "removeLocation" as const,
    label: "Remove location only",
    description: "Keeps date, camera and the rest.",
  },
  { value: "keep" as const, label: "Keep all", description: "Location included." },
];
