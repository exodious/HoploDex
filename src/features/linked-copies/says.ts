import { expect } from "vitest";

// 042: the approved wording, matched whatever elements it is split across (a
// bold first sentence, paragraphs) and whichever apostrophe it is set with.

const bare = (text: string) => text.replace(/’/g, "'").replace(/\s+/g, "");

export function says(element: Element, words: string) {
  expect(bare(element.textContent ?? "")).toContain(bare(words));
}

export function doesNotSay(element: Element, words: string) {
  expect(bare(element.textContent ?? "")).not.toContain(bare(words));
}
