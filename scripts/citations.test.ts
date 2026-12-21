// The spec citation check (#121, scripts/citations.mjs): its rules on small
// texts against the real specs, then the whole tree.
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  check,
  checkE2eDescribes,
  checkedFiles,
  checkText,
  loadSpecs,
  ROOT,
  walkedFiles,
} from "./citations.mjs";

let specs: ReturnType<typeof loadSpecs>;
beforeAll(() => {
  specs = loadSpecs();
});

function problems(text: string): string[] {
  return checkText(text, specs).map((p: { token: string }) => p.token);
}

describe("spec citations", () => {
  it("accepts a citation that names its spec", () => {
    expect(problems("// 003 FR-040, 006 SC-002, 001 US2, 007 US3-2, 008 T050")).toEqual([]);
    expect(
      problems("// 003 US3-4a; 007 research.md §5; 006 contracts/ui-accessories.md §3"),
    ).toEqual([]);
  });

  it("refuses a bare FR, SC, story, scenario or task ID", () => {
    expect(problems("// FR-040 and SC-002")).toEqual(["FR-040", "SC-002"]);
    expect(problems("// (US2-3; T050)")).toEqual(["US2-3", "T050"]);
  });

  it("lets one spec number cover a list, wrapped or not", () => {
    expect(problems("// (006 FR-001, FR-002 and SC-003)")).toEqual([]);
    expect(problems("// 003 research.md §1, §11 and 008 T005-T008")).toEqual([]);
    expect(problems("/// (006 FR-001,\n/// FR-002)")).toEqual([]);
    expect(problems("// (006 FR-006; FR-004)")).toEqual(["FR-004"]);
  });

  it("refuses a bare document or section, but not a path into a spec folder", () => {
    expect(problems("// research.md §5")).toEqual(["research.md", "§5"]);
    expect(problems("// (§12)")).toEqual(["§12"]);
    expect(problems("// specs/007-document-preview/research.md §4 and §23")).toEqual([]);
    expect(problems("# specs/007-document-preview/\n# research.md §23")).toEqual([]);
    expect(problems("// W3C WebDriver §13.2.2")).toEqual([]);
  });

  it("treats a contract's name as a document, with or without its folder", () => {
    expect(problems('// spreadsheet-format.md "Origin values"')).toEqual(["spreadsheet-format.md"]);
    expect(problems("/// (contracts/\n/// tauri-commands.md)")).toEqual([
      "contracts/tauri-commands.md",
    ]);
    expect(problems("// 002 spreadsheet-format.md, 003 contracts/ui-databases.md §0")).toEqual([]);
    expect(problems("// 002 FR-010/research.md §8")).toEqual([]);
  });

  it('refuses "User Story" and "Scenario" wording, qualified or not', () => {
    expect(problems("// User Story 2, Scenario 3")).toEqual(["User Story 2", "Scenario 3"]);
    expect(problems("// 001 US1 Scenario 9")).toEqual(["Scenario 9"]);
  });

  it("refuses a spec's section named without its spec", () => {
    expect(problems("// (spec Edge Cases)")).toEqual(["spec Edge Cases"]);
    expect(problems("// (004 spec.md Edge Cases)")).toEqual([]);
  });

  it("refuses what the named spec doesn't have", () => {
    const text = "// 001 FR-999, 002 US9, 003 US1-99, 004 T999, 005 research.md §99, 006 nope.md";
    const found = checkText(text, specs).map((p: { message: string }) => p.message);
    expect(found).toEqual([
      expect.stringContaining("no such requirement"),
      expect.stringContaining("no User Story 9"),
      expect.stringContaining("no scenario 99"),
      expect.stringContaining("no such task"),
      expect.stringContaining("no section §99"),
    ]);
  });

  it("checks that an E2E describe() quotes its story's heading", () => {
    const ok =
      'describe("006 US2 - Mount an Item on a Firearm (was us12-accessories-mounting)", () => {';
    expect(checkE2eDescribes(`${ok}\ndescribe("Issue #44 - Enter", () => {`, specs)).toEqual([]);
    const messages = (text: string) =>
      checkE2eDescribes(text, specs).map((p: { message: string }) => p.message);
    expect(messages('describe("006 US2 - Mounting", () => {')).toContainEqual(
      expect.stringContaining(`heading is "Mount an Item on a Firearm"`),
    );
    expect(messages('describe("User Story 2 - Mounting", () => {')).toContainEqual(
      expect.stringContaining("isn't"),
    );
    expect(messages('describe("Issue #44 - Enter", () => {')).toEqual([
      "no describe() names a story",
    ]);
  });

  // Whether this checkout is a git work tree; the macOS VM's copy is not
  // (scripts/tart-vm.sh), and there the comparison can't be made.
  const inGit = (() => {
    try {
      execFileSync("git", ["-C", ROOT, "rev-parse", "--is-inside-work-tree"], { stdio: "ignore" });
      return true;
    } catch {
      return false;
    }
  })();

  it.skipIf(!inGit)("walks to every tracked file and to nothing git ignores", () => {
    const tracked = execFileSync(
      "git",
      ["-C", ROOT, "ls-files", "--", "src", "src-tauri", "e2e", "scripts", "tools"],
      { encoding: "utf8" },
    )
      .split("\n")
      .filter(Boolean);
    const walked = walkedFiles();
    expect(tracked.filter((file) => !walked.includes(file))).toEqual([]);
    let ignored = "";
    try {
      ignored = execFileSync("git", ["-C", ROOT, "check-ignore", "--no-index", "--stdin"], {
        encoding: "utf8",
        input: walked.join("\n"),
      });
    } catch (error) {
      // Exit status 1: none of them is ignored.
      if ((error as { status?: number }).status !== 1) throw error;
    }
    expect(ignored).toBe("");
  });

  it("walks the folders where git has no repository", () => {
    const copy = fs.mkdtempSync(path.join(os.tmpdir(), "hoplodex-citations-"));
    try {
      fs.copyFileSync(path.join(ROOT, ".gitignore"), path.join(copy, ".gitignore"));
      fs.mkdirSync(path.join(copy, "src"));
      fs.writeFileSync(path.join(copy, "src", "a.ts"), "// FR-001\n");
      fs.mkdirSync(path.join(copy, "src", "node_modules"));
      fs.writeFileSync(path.join(copy, "src", "node_modules", "b.ts"), "// FR-002\n");
      expect(checkedFiles(copy)).toEqual(["src/a.ts"]);
    } finally {
      fs.rmSync(copy, { recursive: true, force: true });
    }
  });

  // A whole-tree read; under the full suite's load it can pass 5 s.
  it("finds nothing wrong in the code, tests and tooling", { timeout: 30_000 }, () => {
    expect(check()).toEqual([]);
  });
});

// Every user story in spec 040 and later has an E2E journey or an approved
// exception (#462), each case on a temporary tree of specs and E2E files.
describe("story coverage", () => {
  const roots: string[] = [];
  afterAll(() => {
    for (const root of roots) fs.rmSync(root, { recursive: true, force: true });
  });

  function tree(files: Record<string, string>): string {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "hoplodex-coverage-"));
    roots.push(root);
    for (const [name, text] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(root, name)), { recursive: true });
      fs.writeFileSync(path.join(root, name), text);
    }
    return root;
  }

  const report = (files: Record<string, string>): string[] => check(undefined, tree(files));

  /** Whether the report says `id` (`040 US1`) has no journey and no exception. */
  const uncovered = (lines: string[], id: string) =>
    lines.some((line) => new RegExp(`${id}(?!\\d)`).test(line) && line.includes("No E2E journey"));

  const stories = (...numbers: number[]) =>
    numbers.map((n) => `### User Story ${n} - Story ${n} (Priority: P1)\n\nText.\n`).join("\n");

  const journey = (spec: string, n: number) =>
    `describe("${spec} US${n} - Story ${n}", () => {});\n`;

  const APPROVED = "Approved by the maintainer on 2026-12-20.";
  const exception = (n: number) =>
    `**No E2E journey for US${n}**: The real app can't show it. ${APPROVED}`;

  const plan = (body: string) =>
    `# Plan\n\n## Test Levels\n\n| Story | E2E journey |\n|-------|-------------|\n| US1 | none |\n\n${body}\n\n## Project Structure\n`;

  const SPEC = "specs/040-a/spec.md";
  const PLAN = "specs/040-a/plan.md";
  const E2E = "e2e/specs/coverage-fixture.e2e.ts";

  it("accepts a journey, also with the old file name, and reports a story without one", () => {
    const found = report({
      [SPEC]: stories(1, 2, 3),
      [E2E]: journey("040", 1) + 'describe("040 US2 - Story 2 (was us2-old-name)", () => {});\n',
    });
    expect(uncovered(found, "040 US1")).toBe(false);
    expect(uncovered(found, "040 US2")).toBe(false);
    expect(uncovered(found, "040 US3")).toBe(true);
  });

  it("names the spec, story, heading and both ways to fix it, with no plan.md", () => {
    const found = report({ [SPEC]: stories(1) });
    expect(found).toHaveLength(1);
    expect(found[0]).toContain("040 US1");
    expect(found[0]).toContain("Story 1");
    expect(found[0]).toContain("describe(");
    expect(found[0]).toContain("**No E2E journey for US1**");
  });

  it.each([
    ["describe.skip", E2E, 'describe.skip("040 US1 - Story 1", () => {});\n'],
    ["a nested describe", E2E, `describe("Issue #1 - x", () => {\n  ${journey("040", 1)}});\n`],
    ["a describe in a block comment", E2E, `/*\n${journey("040", 1)}*/\n`],
    ["a wrong heading", E2E, 'describe("040 US1 - Another heading", () => {});\n'],
    ["a describe outside e2e/specs", "e2e/screenshots/coverage-fixture.e2e.ts", journey("040", 1)],
  ])("does not count %s", (_name, file, text) => {
    expect(uncovered(report({ [SPEC]: stories(1), [file]: text }), "040 US1")).toBe(true);
  });

  it("accepts an approved exception, also wrapped, for its own story only", () => {
    const found = report({
      [SPEC]: stories(1, 2, 3),
      [PLAN]: plan(
        `${exception(1)}\n\n**No E2E journey for US2**: The real app can't\nshow it. Approved by the\nmaintainer on 2026-12-20.`,
      ),
    });
    expect(uncovered(found, "040 US1")).toBe(false);
    expect(uncovered(found, "040 US2")).toBe(false);
    expect(uncovered(found, "040 US3")).toBe(true);
  });

  it("does not let an exception cover another story or another spec", () => {
    const found = report({
      [SPEC]: stories(1, 10),
      [PLAN]: plan(exception(1)),
      "specs/042-b/spec.md": stories(1),
    });
    expect(uncovered(found, "040 US1")).toBe(false);
    expect(uncovered(found, "040 US10")).toBe(true);
    expect(uncovered(found, "042 US1")).toBe(true);
  });

  it("does not let an exception borrow the next line's approval", () => {
    const found = report({
      [SPEC]: stories(1, 2),
      [PLAN]: plan(`**No E2E journey for US1**: Nobody was asked.\n${exception(2)}`),
    });
    expect(uncovered(found, "040 US1")).toBe(true);
    expect(uncovered(found, "040 US2")).toBe(false);
  });

  it("does not let an exception borrow an indented next line's approval", () => {
    const found = report({
      [SPEC]: stories(1, 2),
      [PLAN]: plan(`**No E2E journey for US1**: Nobody was asked.\n  ${exception(2)}`),
    });
    expect(uncovered(found, "040 US1")).toBe(true);
  });

  const marker = "**No E2E journey for US1**:";
  const reason = "The real app can't show it.";
  it.each([
    ["a marker in a list item", `- ${exception(1)}`],
    ["a marker after other text", `Note: ${exception(1)}`],
    ["an empty reason", `${marker} ${APPROVED}`],
    ["a TBD reason", `${marker} TBD. ${APPROVED}`],
    ["a TODO reason", `${marker} TODO. ${APPROVED}`],
    ["a placeholder reason", `${marker} <why it can't run in the real app>. ${APPROVED}`],
    ["a reason without a period", `${marker} The real app can't show it ${APPROVED}`],
    [
      "an approval still to be given",
      `${marker} ${reason} To be approved by the maintainer on 2026-12-20.`,
    ],
    [
      "an approval not capitalized",
      `${marker} ${reason} approved by the maintainer on 2026-12-20.`,
    ],
    ["a date not filled in", `${marker} ${reason} Approved by the maintainer on YYYY-MM-DD.`],
    ["an approval after a blank line", `${marker} ${reason}\n\n${APPROVED}`],
    ["an approval after a heading", `${marker} ${reason}\n### Note\n${APPROVED}`],
    ["an approval in a list item", `${marker} ${reason}\n- ${APPROVED}`],
    ["an approval in a table row", `${marker} ${reason}\n| ${APPROVED} |`],
    ["an exception in a code fence", `\`\`\`markdown\n${exception(1)}\n\`\`\``],
    ["an exception in an HTML comment", `<!--\n${exception(1)}\n-->`],
  ])("does not accept %s", (_name, body) => {
    expect(uncovered(report({ [SPEC]: stories(1), [PLAN]: plan(body) }), "040 US1")).toBe(true);
  });

  it("does not accept an exception outside Test Levels", () => {
    const found = report({
      [SPEC]: stories(1),
      [PLAN]: `${plan("")}\n${exception(1)}\n`,
    });
    expect(uncovered(found, "040 US1")).toBe(true);
  });

  it("takes no exception from the unedited plan template", () => {
    const template = fs.readFileSync(
      path.join(ROOT, ".specify/templates/plan-template.md"),
      "utf8",
    );
    const found = report({ [SPEC]: stories(1, 2, 3), [PLAN]: template });
    for (const id of ["040 US1", "040 US2", "040 US3"]) expect(uncovered(found, id)).toBe(true);
  });

  it("reports a User Story heading not in the template's form", () => {
    const found = report({
      [SPEC]: `${stories(1)}\n### User Story 2 – En dash (Priority: P2)\n`,
      [E2E]: journey("040", 1),
    });
    expect(found).toEqual([expect.stringContaining("User Story 2 – En dash")]);
  });

  it("reports two spec folders with one number", () => {
    const found = report({
      "specs/044-first/spec.md": "# First\n",
      "specs/044-second/spec.md": "# Second\n",
    });
    expect(found.some((line) => line.includes("044-first") && line.includes("044-second"))).toBe(
      true,
    );
  });

  it("checks specs from 040 on and leaves earlier ones alone", () => {
    const found = report({
      "specs/039-old/spec.md": `${stories(1)}\n### User Story 2 – En dash\n`,
      "specs/039-twin/spec.md": "# Twin\n",
      [SPEC]: stories(1),
    });
    expect(found).toHaveLength(1);
    expect(uncovered(found, "040 US1")).toBe(true);
  });

  it("reads E2E files from disk, and only when no files are named", () => {
    const root = tree({ [SPEC]: stories(1, 2), [E2E]: journey("040", 1) });
    // A repository that tracks nothing: the journey still counts.
    execFileSync("git", ["-C", root, "init", "--quiet"]);
    const whole = check(undefined, root);
    expect(uncovered(whole, "040 US1")).toBe(false);
    expect(uncovered(whole, "040 US2")).toBe(true);
    expect(check([E2E], root)).toEqual([]);
  });
});
