#!/usr/bin/env node
/**
 * Write the JavaScript API reference pages in docs/developers/api/javascript/
 * from the doc comments and declarations in src/.
 *
 * TypeDoc reads the package's TypeScript entry points, and
 * typedoc-plugin-markdown renders one Markdown page per entry point. This
 * script then cuts each entry point's page into the shorter pages that
 * scripts/api-docs-pages.mjs lists, points every link at its page on the docs
 * site, escapes the characters MDX would read as markup, and adds each page's
 * frontmatter. The index page and the page of files the package ships come
 * from package.json.
 *
 * test/api-docs.test.ts compares the committed pages with this output.
 *
 * Usage: node scripts/generate-api-docs.mjs [--check | --menu]
 *
 * --check fails when the committed pages differ from this output. --menu
 * prints the "JavaScript API" group for the menu in docs/docs.json.
 */
import { readFileSync } from "node:fs";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, posix, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  Application,
  Comment,
  Converter,
  IntrinsicType,
  LiteralType,
  ReferenceReflection,
  ReferenceType,
  ReflectionCategory,
  ReflectionKind,
  ReflectionType,
  RendererEvent,
  TSConfigReader,
} from "typedoc";
import { MarkdownPageEvent } from "typedoc-plugin-markdown";
import { ENTRY_POINTS, FILE_EXPORTS, INDEX_PAGE, FILES_PAGE, SITE_PATH } from "./api-docs-pages.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const packageRoot = resolve(here, "..");
const repositoryRoot = resolve(packageRoot, "..", "..");

/** The folder the pages go in. The generator owns every file in it. */
export const outputDirectory = join(repositoryRoot, "docs", "developers", "api", "javascript");

/** The note at the top of every page. MDX reads it as a comment, not text. */
const GENERATED_NOTE =
  "{/* Generated from the doc comments in `packages/npm/src/` by `npm run docs` in `packages/npm`. Do not edit this page. Change the doc comments, or `packages/npm/scripts/api-docs-pages.mjs`. */}";

/** The format reference pages, one for each record type, on the docs site. */
const RECORD_TYPE_PAGES = "/reference/format/record-types";

/** The longest page description, in characters. tests/docs_site.rs checks it too. */
const DESCRIPTION_LIMIT = 160;

/** A marker heading that starts each page inside an entry point's rendered page. */
const pageMarker = (slug) => `@@page ${slug}@@`;

/** A marker heading that starts each part of an interface spread over several pages. */
const partMarker = (slug) => `@@part ${slug}@@`;

// ---------------------------------------------------------------------------
// TypeDoc
// ---------------------------------------------------------------------------

/**
 * Show each declared type as the source writes it.
 *
 * TypeDoc reads most types from the type checker, which forgets the names of
 * types made with `z.infer`. A function that returns `CurrentRecordT` would
 * then show the whole union of every record shape. The source's own type
 * annotation keeps the name and its link.
 */
function useDeclaredTypes(app) {
  app.converter.on(Converter.EVENT_CREATE_SIGNATURE, (context, signature, declaration) => {
    if (declaration === undefined || !("parameters" in declaration)) {
      return;
    }
    const scope = context.withScope(signature);
    if (declaration.type !== undefined && signature.type?.type !== "predicate") {
      signature.type = context.converter.convertType(scope, declaration.type);
    }
    declaration.parameters.forEach((parameter, index) => {
      const reflection = signature.parameters?.[index];
      if (parameter.type !== undefined && reflection !== undefined && reflection.name === parameter.name.getText()) {
        reflection.type = context.converter.convertType(scope, parameter.type);
      }
    });
  });
  app.converter.on(Converter.EVENT_CREATE_DECLARATION, (context, reflection) => {
    if (!reflection.kindOf(ReflectionKind.Property | ReflectionKind.Variable)) {
      return;
    }
    const declaration = context.getSymbolFromReflection(reflection)?.declarations?.[0];
    if (declaration?.type !== undefined && "name" in declaration) {
      reflection.type = context.converter.convertType(context.withScope(reflection), declaration.type);
    } else if (reflection.kindOf(ReflectionKind.Variable)) {
      shortenZodType(reflection);
    }
  });
}

/**
 * A Zod schema's full type spells out every field as Zod classes, which is
 * long and hard to read. Show the outer class, such as `ZodObject`, instead.
 * The fields are on the format reference pages, and the `T` type of the same
 * name gives the parsed value.
 */
function shortenZodType(reflection) {
  const type = reflection.type;
  if (type instanceof ReferenceType && (type.package === "zod" || type.name.startsWith("Zod"))) {
    type.typeArguments = undefined;
    reflection.defaultValue = undefined;
  }
}

/**
 * A constant object whose members are all plain values, such as
 * `POINT_MEASUREMENT_UNITS`, lists its members below its description, one
 * line each, such as `hrv_rmssd`: `ms`. TypeDoc would give each member its
 * own heading and a one-line code block. On a constant with 24 members, that
 * makes a long page of near-empty sections and fills the page's list of
 * headings. A list keeps each long member name whole on a phone, where a
 * table's narrow first column would break it.
 */
function listPlainMembers(project) {
  for (const reflection of project.getReflectionsByKind(ReflectionKind.Variable)) {
    const members = reflection.type instanceof ReflectionType ? (reflection.type.declaration.children ?? []) : [];
    if (members.length === 0 || !members.every((member) => member.type instanceof LiteralType && !member.hasComment())) {
      continue;
    }
    const lines = members.map((member) => `- \`${member.name}\`: \`${String(member.type.value)}\``);
    reflection.comment ??= new Comment();
    reflection.comment.summary.push({ kind: "text", text: `\n\n${lines.join("\n")}` });
    reflection.type = new IntrinsicType("object");
  }
}

/** Members a class inherits from `Error` are not part of this package. */
function dropInheritedMembers(project) {
  for (const reflection of project.getReflectionsByKind(ReflectionKind.Class)) {
    for (const child of [...(reflection.children ?? [])]) {
      if (child.inheritedFrom !== undefined && child.inheritedFrom.reflection === undefined) {
        project.removeReflection(child);
      }
    }
  }
}

/**
 * Point each record type's `...Data` schema at the format reference page that
 * lists its fields. A record type is a name with `Data`, `Record`, and
 * `Revision` schemas, such as `SleepSessionData`, and its page is named after
 * the record type, such as `record-types/sleep-session`.
 */
function linkRecordTypePages(project) {
  const schema = project.children?.find((child) => child.name === "schema");
  const names = new Set((schema?.children ?? []).map((child) => child.name));
  for (const child of schema?.children ?? []) {
    const base = /^(.+)Data$/.exec(child.name)?.[1];
    if (base === undefined || !names.has(`${base}Record`) || !names.has(`${base}Revision`)) {
      continue;
    }
    const words = base.replace(/([a-z0-9])([A-Z])/g, "$1 $2").toLowerCase().split(" ");
    const text = `\n\nThe [\`${words.join("_")}\` record type](${RECORD_TYPE_PAGES}/${words.join("-")}) page lists every field.`;
    child.comment ??= new Comment();
    child.comment.summary.push({ kind: "text", text });
  }
}

/**
 * Put every export of an entry point into the page that lists it, as one
 * TypeDoc category per page, in the order the page table gives.
 */
function placeMembers(project, entries) {
  const problems = [];
  for (const entry of entries) {
    const module = project.children?.find((child) => child.name === entry.module);
    if (module === undefined) {
      problems.push(`TypeDoc made no module named ${entry.module}`);
      continue;
    }
    const children = new Map((module.children ?? []).map((child) => [child.name, child]));
    module.categories = categoriesFor(entry.pages, children, `${entry.subpath} exports`, pageMarker, problems);
    module.groups = undefined;
    for (const [name, child] of children) {
      if (child instanceof ReferenceReflection && topLevelExport(child.getTargetReflectionDeep()).parent !== module) {
        // A re-export of another entry point's export, which that entry point's pages show.
        continue;
      }
      if (!module.categories.some((category) => category.children.includes(child)) && !(entry.omit ?? []).includes(name)) {
        problems.push(`${entry.subpath} exports ${name}, which no page in scripts/api-docs-pages.mjs lists`);
      }
    }
    // An interface with many methods, such as HostConnection, is spread over
    // several pages. Its first part stays on the page that lists the interface.
    const split = new Map();
    for (const page of entry.pages.filter((item) => item.parts !== undefined)) {
      split.set(page.parts.of, [...(split.get(page.parts.of) ?? []), page]);
    }
    for (const [name, pages] of split) {
      const owner = children.get(name);
      if (owner === undefined || !pages[0].members.includes(name)) {
        problems.push(`the first page of ${name}'s parts must list ${name}`);
        continue;
      }
      const members = new Map((owner.children ?? []).map((child) => [child.name, child]));
      const partPages = pages.map((page) => ({ slug: page.slug, members: page.parts.members }));
      owner.categories = categoriesFor(partPages, members, `${name} has`, partMarker, problems);
      owner.groups = undefined;
      for (const child of members.values()) {
        if (!owner.categories.some((category) => category.children.includes(child))) {
          problems.push(`${name} has ${child.name}, which no page in scripts/api-docs-pages.mjs lists`);
        }
      }
    }
  }
  return problems;
}

/** One TypeDoc category per page, holding the named reflections in order. */
function categoriesFor(pages, reflections, owner, marker, problems) {
  const placed = new Set();
  return pages
    .filter((page) => page.members.length > 0)
    .map((page) => {
      const category = new ReflectionCategory(marker(page.slug));
      category.children = page.members.flatMap((name) => {
        const reflection = reflections.get(name);
        if (reflection === undefined) {
          problems.push(`${page.slug} lists ${name}, but ${owner} no such member`);
          return [];
        }
        if (placed.has(name)) {
          problems.push(`${name} is on more than one page`);
        }
        placed.add(name);
        return [reflection];
      });
      return category;
    });
}

/** Render every entry point with TypeDoc. Returns the pages by URL, the router, and the project. */
async function runTypeDoc() {
  const outDirectory = await mkdtemp(join(tmpdir(), "ath-api-docs-"));
  try {
    const app = await Application.bootstrapWithPlugins(
      {
        entryPoints: ENTRY_POINTS.map((entry) => join(packageRoot, entry.source)),
        tsconfig: join(packageRoot, "tsconfig.build.json"),
        plugin: ["typedoc-plugin-markdown"],
        out: outDirectory,
        router: "module",
        readme: "none",
        fileExtension: ".mdx",
        entryFileName: "index",
        logLevel: "Warn",
        excludeReferences: false,
        excludePrivate: true,
        excludeProtected: true,
        excludeInternal: true,
        excludeExternals: true,
        disableSources: true,
        disableGit: true,
        sourceLinkTemplate: "",
        hidePageHeader: true,
        hidePageTitle: true,
        hideBreadcrumbs: true,
        hideGroupHeadings: true,
        useCodeBlocks: true,
        expandObjects: false,
        // A table of a name, a type, and a description has three or more
        // columns, and Mintlify keeps every column at least 150 pixels wide,
        // so on a phone it scrolls sideways. A list gives each parameter and
        // property a short heading, with its type and description below.
        parametersFormat: "list",
        interfacePropertiesFormat: "list",
        classPropertiesFormat: "list",
        typeAliasPropertiesFormat: "list",
        typeDeclarationFormat: "list",
        propertyMembersFormat: "list",
        enumMembersFormat: "list",
        indexFormat: "list",
        sort: ["source-order"],
        sanitizeComments: true,
        validation: { notExported: false, invalidLink: true, rewrittenLink: true, unusedMergeModuleWith: true },
      },
      [new TSConfigReader()],
    );
    useDeclaredTypes(app);
    const problems = [];
    app.renderer.on(RendererEvent.BEGIN, (event) => {
      dropInheritedMembers(event.project);
      listPlainMembers(event.project);
      linkRecordTypePages(event.project);
      problems.push(...placeMembers(event.project, ENTRY_POINTS));
    });
    const pages = new Map();
    // The renderer lets go of its router when it finishes, so keep it here.
    let router;
    app.renderer.on(MarkdownPageEvent.END, (page) => {
      router = app.renderer.router;
      pages.set(page.url, page.contents ?? "");
    });
    const project = await app.convert();
    if (project === undefined || app.logger.hasErrors()) {
      throw new Error("TypeDoc could not read the package's entry points");
    }
    await app.generateOutputs(project);
    if (app.logger.hasErrors() || app.logger.hasWarnings()) {
      problems.push("TypeDoc reported warnings or errors; see its output above");
    }
    if (problems.length > 0) {
      throw new Error(`The API reference cannot be generated:\n  ${problems.join("\n  ")}`);
    }
    return { pages, router, project };
  } finally {
    await rm(outDirectory, { recursive: true, force: true });
  }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/** The docs-site address of a page, such as /developers/api/javascript/database/records. */
export function pageAddress(slug) {
  return slug === "index" ? SITE_PATH : `${SITE_PATH}/${slug}`;
}

/** The export of a module that holds this reflection, or the module itself. */
function topLevelExport(reflection) {
  let current = reflection;
  while (current.parent !== undefined && !current.parent.kindOf(ReflectionKind.Module | ReflectionKind.Project)) {
    current = current.parent;
  }
  return current;
}

/**
 * Map each TypeDoc address, such as `database.mdx#writerecords`, to the
 * address of the page that shows it. A link to something inside an export,
 * such as one property of an interface, goes to that export's heading. A
 * link to a method of an interface spread over several pages goes to the
 * method's heading on its page.
 */
function linkTargets(project, router) {
  const pageOf = new Map();
  const partOf = new Map();
  for (const entry of ENTRY_POINTS) {
    for (const page of entry.pages) {
      for (const name of page.members) {
        pageOf.set(`${entry.module}\u0000${name}`, page.slug);
      }
      for (const name of page.parts?.members ?? []) {
        partOf.set(`${entry.module}\u0000${page.parts.of}\u0000${name}`, page.slug);
      }
    }
  }
  const anchorOf = (reflection) => router.getAnchor(reflection).split("#").at(-1);
  const targets = new Map();
  for (const reflection of Object.values(project.reflections)) {
    if (!router.hasUrl(reflection)) {
      continue;
    }
    const url = linkKey(router.getFullUrl(reflection));
    if (reflection.kindOf(ReflectionKind.Module)) {
      const entry = ENTRY_POINTS.find((item) => item.module === reflection.name);
      if (entry !== undefined) {
        targets.set(url, pageAddress(entry.pages[0].slug));
      }
      continue;
    }
    const exported = topLevelExport(reflection);
    const module = exported.parent;
    if (module === undefined || !module.kindOf(ReflectionKind.Module)) {
      continue;
    }
    let member = reflection;
    while (member.parent !== undefined && member.parent !== exported && member !== exported) {
      member = member.parent;
    }
    const part = member === exported ? undefined : partOf.get(`${module.name}\u0000${exported.name}\u0000${member.name}`);
    if (part !== undefined) {
      targets.set(url, `${pageAddress(part)}#${anchorOf(member)}`);
      continue;
    }
    const slug = pageOf.get(`${module.name}\u0000${exported.name}`);
    if (slug !== undefined) {
      targets.set(url, `${pageAddress(slug)}#${anchorOf(exported)}`);
    }
  }
  return targets;
}

/**
 * The page and the last anchor of a TypeDoc address. The router writes some
 * addresses with the parent's anchor too, as in `page.mdx#parent#child`,
 * while the rendered link has only `page.mdx#child`.
 */
function linkKey(url) {
  const [path, ...anchors] = url.split("#");
  return anchors.length === 0 ? path : `${path}#${anchors.at(-1)}`;
}

/** Rewrite every Markdown link of a TypeDoc page to its docs-site address. */
function rewriteLinks(text, fromUrl, targets, problems) {
  return text.replace(/\]\(([^)\s]+)\)/g, (whole, link) => {
    // A web address, or an address on the docs site that a doc comment gives.
    if (/^[a-z]+:/i.test(link) || link.startsWith("/")) {
      return whole;
    }
    const [path, ...anchors] = link.split("#");
    const resolved = path === "" ? fromUrl : posix.normalize(posix.join(posix.dirname(fromUrl), path));
    const key = linkKey([resolved, ...anchors].join("#"));
    const target = targets.get(key);
    if (target === undefined) {
      problems.push(`no page shows the link target ${key} (linked from ${fromUrl})`);
      return whole;
    }
    return `](${target})`;
  });
}

/**
 * Escape the characters MDX reads as markup in text outside code: `<`, `>`,
 * `{`, and `}`. Fenced code blocks and inline code stay as they are. A
 * character already escaped with a backslash stays escaped once.
 */
export function escapeMdx(text) {
  const lines = text.split("\n");
  let fence = null;
  return lines
    .map((line) => {
      const opening = /^\s*(```+|~~~+)/.exec(line);
      if (fence !== null) {
        if (opening !== null && opening[1].startsWith(fence)) {
          fence = null;
        }
        return line;
      }
      if (opening !== null) {
        fence = opening[1];
        return line;
      }
      return line
        .split(/(`+[^`]*`+)/)
        .map((part, index) => (index % 2 === 1 ? part : part.replace(/(\\*)([<>{}])/g, (_, slashes, character) =>
          slashes.length % 2 === 1 ? `${slashes}${character}` : `${slashes}\\${character}`)))
        .join("");
    })
    .join("\n");
}

/**
 * Decision numbers belong in the project's own pages, not in the guides or
 * the reference. A doc comment may end a sentence with one in brackets, such
 * as "(D312)", for the people who maintain the code; the page leaves it out.
 */
function dropDecisionNumbers(text, where, problems) {
  const cleaned = text.replace(/ ?\((?:D\d+(?:,? ?(?:and )?D\d+)*)\)/g, "");
  for (const line of cleaned.split("\n")) {
    if (/\bD\d{1,4}\b/.test(line) || line.includes("build-history")) {
      problems.push(`${where} names a decision or links into build-history/: ${line.trim()}`);
    }
  }
  return cleaned;
}

/**
 * Raise every heading by `levels`, but not above `##`: each export starts at
 * `##` on its page. Headings inside code blocks stay as they are.
 */
function raiseHeadings(text, levels) {
  let fence = null;
  return text
    .split("\n")
    .map((line) => {
      const opening = /^\s*(```+|~~~+)/.exec(line);
      if (fence !== null) {
        if (opening !== null && opening[1].startsWith(fence)) {
          fence = null;
        }
        return line;
      }
      if (opening !== null) {
        fence = opening[1];
        return line;
      }
      return line.replace(/^(#{2,6}) /, (_, hashes) => `${"#".repeat(Math.max(2, hashes.length - levels))} `);
    })
    .join("\n");
}

/** Headings that name a part of an export, such as its parameters or what it returns. */
const SECTION_HEADINGS = new Set([
  "Accessors",
  "Call Signature",
  "Constructor",
  "Constructors",
  "Default Value",
  "Deprecated",
  "Example",
  "Examples",
  "Extends",
  "Implementation of",
  "Implements",
  "Index Signature",
  "Inherited from",
  "Methods",
  "Overrides",
  "Parameters",
  "Properties",
  "Remarks",
  "Returns",
  "See",
  "Throws",
  "Type Declaration",
  "Type Parameters",
]);

/** The sections whose headings each name one item, such as one parameter or one property. */
const ITEM_SECTIONS = new Set(["Index Signature", "Parameters", "Properties", "Type Declaration", "Type Parameters"]);

/**
 * TypeDoc's list format gives each parameter and property its own heading,
 * and Mintlify would list every one of them in the page's table of
 * contents. Inside a Parameters or Properties section, an item's heading
 * becomes a bold label instead, such as `records.record_id` for a field of
 * each item of `records`. Section headings, such as Returns, stay headings.
 */
function labelListItems(text) {
  let fence = null;
  const sections = [];
  let items = [];
  return text
    .split("\n")
    .map((line) => {
      const opening = /^\s*(```+|~~~+)/.exec(line);
      if (fence !== null) {
        if (opening !== null && opening[1].startsWith(fence)) {
          fence = null;
        }
        return line;
      }
      if (opening !== null) {
        fence = opening[1];
        return line;
      }
      const heading = /^(#{2,6}) (.+)$/.exec(line);
      if (heading === null) {
        return line;
      }
      const level = heading[1].length;
      const name = heading[2].trim();
      while (sections.length > 0 && level < sections.at(-1)) {
        sections.pop();
        items = [];
      }
      if (SECTION_HEADINGS.has(name)) {
        while (sections.length > 0 && level <= sections.at(-1)) {
          sections.pop();
        }
        items = [];
        if (ITEM_SECTIONS.has(name)) {
          sections.push(level);
        }
        return line;
      }
      if (sections.length === 0) {
        return line;
      }
      items = items.filter((item) => item.level < level);
      const plain = name.replace(/\\/g, "").replace(/`/g, "");
      items.push({ level, name: plain });
      return `**\`${items.map((item) => item.name).join(".")}\`**`;
    })
    .join("\n");
}

/**
 * Remove what Mintlify shows better without: the HTML anchors TypeDoc puts in
 * table rows, which links no longer use, and the rules between exports.
 */
function tidy(text) {
  return text
    .replace(/<a id="[^"]*"><\/a> ?/g, "")
    .split("\n")
    .filter((line) => line.trim() !== "***")
    .join("\n");
}

/** YAML frontmatter with the title, the description, and the search words. */
function frontmatter(page, problems) {
  if (page.description.length > DESCRIPTION_LIMIT) {
    problems.push(`the description of ${page.slug} is longer than ${DESCRIPTION_LIMIT} characters`);
  }
  const lines = ["---", `title: ${JSON.stringify(page.title)}`];
  if (page.sidebarTitle !== undefined) {
    lines.push(`sidebarTitle: ${JSON.stringify(page.sidebarTitle)}`);
  }
  lines.push(`description: ${JSON.stringify(page.description)}`);
  lines.push(`keywords: [${page.keywords.map((keyword) => JSON.stringify(keyword)).join(", ")}]`);
  lines.push("---");
  return lines.join("\n");
}

/**
 * TypeDoc writes a "Throws" heading for each `@throws` tag. Keep the first of
 * a run, so the errors a function throws are listed under one heading.
 */
function mergeThrowsHeadings(text) {
  let previous = null;
  return text
    .split("\n")
    .filter((line) => {
      const heading = /^#{2,6} .*$/.exec(line)?.[0];
      if (heading === undefined) {
        return true;
      }
      const repeated = heading === previous && /^#+ Throws$/.test(heading);
      previous = heading;
      return !repeated;
    })
    .join("\n");
}

/**
 * Put a page together: frontmatter, the generated note, the intro, an import
 * example, then the body. The intro and body are escaped for MDX here.
 */
function assemble(page, body, problems) {
  const parts = [page.intro.trim()];
  if (page.importLine !== undefined) {
    parts.push(["```ts", page.importLine, "```"].join("\n"));
  }
  if (body.trim() !== "") {
    parts.push(mergeThrowsHeadings(body.trim()));
  }
  const text = dropDecisionNumbers(escapeMdx(parts.join("\n\n")), `${page.slug}.mdx`, problems);
  return `${[frontmatter(page, problems), GENERATED_NOTE, text].join("\n\n").replace(/\n{3,}/g, "\n\n")}\n`;
}

/**
 * An import line for the page's exports: up to three values, or up to three
 * types when the page has no values, in the page's order.
 */
function importLine(entry, page, module) {
  const specifier = entry.subpath === "." ? "athleticstandard" : `athleticstandard${entry.subpath.slice(1)}`;
  const children = page.members.map((name) => module.children.find((child) => child.name === name));
  const isValue = (child) =>
    child.kindOf(ReflectionKind.Function | ReflectionKind.Variable | ReflectionKind.Class) ||
    (child instanceof ReferenceReflection && isValue(child.getTargetReflectionDeep()));
  const values = children.filter(isValue).slice(0, 3);
  if (values.length > 0) {
    return `import { ${values.map((child) => child.name).join(", ")} } from "${specifier}";`;
  }
  return `import type { ${children.slice(0, 3).map((child) => child.name).join(", ")} } from "${specifier}";`;
}

/** The index page: every import path, then the pages of each entry point. */
function indexPage(packageJson, problems) {
  const exported = Object.keys(packageJson.exports);
  const specifierOf = (subpath) => (subpath === "." ? packageJson.name : `${packageJson.name}${subpath.slice(1)}`);
  const rows = exported.flatMap((subpath) => {
    const entry = ENTRY_POINTS.find((item) => item.subpath === subpath);
    const file = FILE_EXPORTS.find((item) => item.subpath === subpath);
    if (entry === undefined && file === undefined) {
      problems.push(`package.json exports ${subpath}, which scripts/api-docs-pages.mjs does not describe`);
      return [];
    }
    const where = entry === undefined
      ? `[${FILES_PAGE.title}](${pageAddress(FILES_PAGE.slug)}#${file.heading.toLowerCase().replace(/[^a-z0-9]+/g, "-")})`
      : `[${entry.pages[0].sidebarTitle ?? entry.pages[0].title}](${pageAddress(entry.pages[0].slug)})`;
    return [`- \`${specifierOf(subpath)}\`: ${(entry ?? file).summary} Start at ${where}.`];
  });
  for (const item of [...ENTRY_POINTS, ...FILE_EXPORTS]) {
    if (!exported.includes(item.subpath)) {
      problems.push(`scripts/api-docs-pages.mjs describes ${item.subpath}, which package.json does not export`);
    }
  }
  const table = rows.join("\n");
  const lists = [...ENTRY_POINTS]
    .sort((left, right) => exported.indexOf(left.subpath) - exported.indexOf(right.subpath))
    .map((entry) => {
      const items = entry.pages.map((page) => `- [${page.title}](${pageAddress(page.slug)}): ${page.description}`);
      return [`## \`${specifierOf(entry.subpath)}\``, "", ...items].join("\n");
    });
  const files = `## Files\n\n- [${FILES_PAGE.title}](${pageAddress(FILES_PAGE.slug)}): ${FILES_PAGE.description}`;
  const body = [`## Import paths\n\n${table}`, INDEX_PAGE.after.trim(), ...lists, files].join("\n\n");
  return assemble(INDEX_PAGE, body, problems);
}

/** The page of files the package ships: JSON Schema, the skill, and the WebAssembly module. */
function filesPage(packageJson, problems) {
  const sections = FILE_EXPORTS.map((file) => {
    const target = packageJson.exports[file.subpath];
    const specifier = `${packageJson.name}${file.subpath.slice(1)}`;
    return [`## ${file.heading}`, "", file.summary, "", `- Import path: \`${specifier}\``, `- File in the package: \`${target}\``, "", file.details.trim()].join("\n");
  });
  return assemble(FILES_PAGE, sections.join("\n\n"), problems);
}

/**
 * Render every page. Returns a map from the page's path below
 * docs/developers/api/javascript/, such as `database/records.mdx`, to its text.
 */
export async function generate() {
  const packageJson = JSON.parse(await readFile(join(packageRoot, "package.json"), "utf8"));
  const { pages: rendered, router, project } = await runTypeDoc();
  const targets = linkTargets(project, router);
  const problems = [];
  const output = new Map();
  for (const entry of ENTRY_POINTS) {
    const module = project.children.find((child) => child.name === entry.module);
    const url = router.getFullUrl(module);
    const text = rendered.get(url);
    if (text === undefined) {
      problems.push(`TypeDoc wrote no page for ${entry.subpath}`);
      continue;
    }
    const linked = labelListItems(tidy(rewriteLinks(text, url, targets, problems)));
    const sections = linked.split(/^## @@page (.+)@@$/m);
    if (sections[0].trim() !== "") {
      problems.push(`${entry.subpath} has text before its first page: ${sections[0].trim().slice(0, 80)}`);
    }
    // Each page's text, in order. The parts of a spread interface go to their own pages.
    const bodies = new Map();
    const add = (slug, text) => bodies.set(slug, [...(bodies.get(slug) ?? []), text.trim()]);
    for (let index = 1; index < sections.length; index += 2) {
      const slug = sections[index];
      const parts = sections[index + 1].split(/^#### @@part (.+)@@$/m);
      add(slug, raiseHeadings(parts[0], 1));
      for (let part = 1; part < parts.length; part += 2) {
        add(parts[part], raiseHeadings(parts[part + 1], parts[part] === slug ? 2 : 3));
      }
    }
    for (const page of entry.pages) {
      const body = bodies.get(page.slug);
      if (body === undefined) {
        problems.push(`the page ${page.slug} has no exports`);
        continue;
      }
      const line = page.members.length > 0 ? importLine(entry, page, module) : undefined;
      output.set(`${page.slug}.mdx`, assemble({ ...page, importLine: line }, body.join("\n\n"), problems));
    }
  }
  output.set(`${INDEX_PAGE.slug}.mdx`, indexPage(packageJson, problems));
  output.set(`${FILES_PAGE.slug}.mdx`, filesPage(packageJson, problems));
  matchAnchorsToPages(output, problems);
  if (problems.length > 0) {
    throw new Error(`The API reference cannot be generated:\n  ${problems.join("\n  ")}`);
  }
  return new Map([...output.entries()].sort(([left], [right]) => left.localeCompare(right)));
}

/**
 * The anchors Mintlify gives a page's headings: lower case, punctuation left
 * out, spaces as hyphens, and a second heading with the same anchor gets
 * `-2`, a third `-3`, and so on, as the built site shows. Code headings such as `databaseStats()` lose
 * their punctuation too.
 */
function headingAnchors(text) {
  const anchors = [];
  const seen = new Map();
  let inCode = false;
  for (const line of text.split("\n")) {
    if (line.startsWith("```")) {
      inCode = !inCode;
      continue;
    }
    const heading = /^#{2,6} (.+)$/.exec(line);
    if (inCode || heading === null) {
      continue;
    }
    const name = heading[1].replace(/`/g, "").trim();
    const base = name.toLowerCase().replace(/[^a-z0-9 _-]/g, "").trim().replace(/ /g, "-");
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    anchors.push({
      name: name.replace(/\(\)$/, ""),
      anchor: count === 0 ? base : `${base}-${count + 1}`,
      level: line.indexOf(" "),
    });
  }
  return anchors;
}

/**
 * TypeDoc numbers repeated anchors across a whole module, before the module
 * is cut into pages, so a link can name `#databasestats-3` on a page where
 * Mintlify calls that heading `#databasestats-1`. Point every link at an anchor
 * that exists on its page: keep it if its heading has the link's text,
 * otherwise use the export or method heading whose name is the link's text.
 * A property heading can take an export's anchor first, as `sql_schema_version`
 * does before `SQL_SCHEMA_VERSION`, since anchors are lower case. A link to a
 * member, such as a property, keeps the anchor of the export that holds it.
 */
function matchAnchorsToPages(output, problems) {
  const anchorsOf = new Map([...output.entries()].map(([file, text]) => [file, headingAnchors(text)]));
  const prefix = "/developers/api/javascript/";
  for (const [file, text] of output.entries()) {
    const fixed = text.replace(/\[([^\]]+)\]\((\/developers\/api\/javascript\/[^)#\s]+)#([^)\s]+)\)/g, (whole, label, path, anchor) => {
      const target = anchorsOf.get(`${path.slice(prefix.length)}.mdx`);
      if (target === undefined) {
        return whole;
      }
      const name = label.replace(/`/g, "").replace(/\(\)$/, "").trim();
      const current = target.find((heading) => heading.anchor === anchor);
      if (current !== undefined && current.name === name) {
        return whole;
      }
      const match = target.find((heading) => heading.level <= 3 && heading.name === name);
      if (match !== undefined) {
        return `[${label}](${path}#${match.anchor})`;
      }
      if (current === undefined) {
        problems.push(`${file} links to ${path}#${anchor}, which is no heading there`);
      }
      return whole;
    });
    output.set(file, fixed);
  }
}

/** Every file now in the output folder, by its path below it. */
export async function committedPages() {
  const files = new Map();
  async function walk(directory) {
    let entries;
    try {
      entries = await readdir(directory, { withFileTypes: true });
    } catch (error) {
      if (error.code === "ENOENT") {
        return;
      }
      throw error;
    }
    for (const entry of entries) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) {
        await walk(path);
      } else {
        files.set(relative(outputDirectory, path).split("\\").join("/"), await readFile(path, "utf8"));
      }
    }
  }
  await walk(outputDirectory);
  return new Map([...files.entries()].sort(([left], [right]) => left.localeCompare(right)));
}

/** Write the pages and remove any other file in the folder. */
export async function writePages(pages) {
  await rm(outputDirectory, { recursive: true, force: true });
  for (const [path, text] of pages) {
    const target = join(outputDirectory, path);
    await mkdir(dirname(target), { recursive: true });
    await writeFile(target, text);
  }
}

/**
 * The menu group for docs/docs.json: the index, a group for each entry point
 * in package.json order, then the files page.
 */
export function menuGroup() {
  const exported = Object.keys(JSON.parse(readFileSync(join(packageRoot, "package.json"), "utf8")).exports);
  const path = (slug) => `${SITE_PATH.slice(1)}/${slug}`;
  const pages = [path(INDEX_PAGE.slug)];
  const entries = [...ENTRY_POINTS].sort((left, right) => exported.indexOf(left.subpath) - exported.indexOf(right.subpath));
  for (const entry of entries) {
    const name = entry.subpath === "." ? "athleticstandard" : `athleticstandard${entry.subpath.slice(1)}`;
    pages.push(entry.pages.length === 1 ? path(entry.pages[0].slug) : { group: name, pages: entry.pages.map((page) => path(page.slug)) });
  }
  pages.push(path(FILES_PAGE.slug));
  return { group: "JavaScript API", pages };
}

const isMain = process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  if (process.argv.includes("--menu")) {
    console.log(JSON.stringify(menuGroup(), null, 2));
    process.exit(0);
  }
  const pages = await generate();
  if (process.argv.includes("--check")) {
    const committed = await committedPages();
    const stale = [...new Set([...pages.keys(), ...committed.keys()])].filter((path) => pages.get(path) !== committed.get(path));
    if (stale.length > 0) {
      console.error(`These pages in ${relative(process.cwd(), outputDirectory)} are out of date; run npm run docs:\n  ${stale.join("\n  ")}`);
      process.exit(1);
    }
  } else {
    await writePages(pages);
    console.log(`Wrote ${pages.size} pages to ${relative(process.cwd(), outputDirectory)}`);
  }
}
