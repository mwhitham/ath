/**
 * The JavaScript API reference in docs/developers/api/javascript/ is what
 * scripts/generate-api-docs.mjs writes from the doc comments in src/. Run
 * `npm run docs` after changing an export or its doc comment, and commit the
 * pages it writes.
 */
import { describe, expect, it } from "vitest";
// @ts-expect-error The generator is plain JavaScript without declarations.
import { committedPages, generate } from "../scripts/generate-api-docs.mjs";

type Pages = Map<string, string>;

let rendered: Promise<Pages> | undefined;

/** The pages the generator writes, rendered once for every test in this file. */
function generated(): Promise<Pages> {
  rendered ??= generate() as Promise<Pages>;
  return rendered;
}

/** The text of a page outside its frontmatter, its generated note, code blocks, and inline code. */
function proseOf(page: string): string[] {
  const body = page.replace(/^---\n[\s\S]*?\n---\n/, "");
  const lines: string[] = [];
  let fence: string | null = null;
  for (const line of body.split("\n")) {
    const opening = /^\s*(```+|~~~+)/.exec(line);
    if (fence !== null) {
      if (opening !== null && opening[1]!.startsWith(fence)) {
        fence = null;
      }
      continue;
    }
    if (opening !== null) {
      fence = opening[1]!;
      continue;
    }
    if (line.startsWith("{/* Generated from ") && line.endsWith("*/}")) {
      continue;
    }
    lines.push(line.replace(/`+[^`]*`+/g, ""));
  }
  return lines;
}

describe("API reference pages", () => {
  it("match what npm run docs writes", async () => {
    const pages = await generated();
    const committed = (await committedPages()) as Pages;
    expect([...committed.keys()], "run npm run docs in packages/npm").toEqual([...pages.keys()]);
    for (const [path, text] of pages) {
      expect(committed.get(path), `${path} is out of date; run npm run docs in packages/npm`).toBe(text);
    }
  }, 120_000);

  it("give every page a title and a description of 160 characters or fewer", async () => {
    for (const [path, text] of await generated()) {
      const frontmatter = /^---\n([\s\S]*?)\n---\n/.exec(text)?.[1] ?? "";
      expect(frontmatter, path).toMatch(/^title: ".+"$/m);
      const description = /^description: (".*")$/m.exec(frontmatter)?.[1];
      expect(description, path).toBeDefined();
      expect((JSON.parse(description!) as string).length, path).toBeLessThanOrEqual(160);
      expect(text, path).not.toMatch(/^# /m);
    }
  });

  it("escape the characters MDX reads as markup outside code", async () => {
    for (const [path, text] of await generated()) {
      for (const line of proseOf(text)) {
        expect(line, path).not.toMatch(/(^|[^\\])[<>{}]/);
      }
    }
  });

  it("leave decision numbers and build-history out", async () => {
    for (const [path, text] of await generated()) {
      expect(text, path).not.toMatch(/\bD\d{2,4}\b/);
      expect(text, path).not.toContain("build-history");
    }
  });
});
