# The docs study

This study informed D364 and D365. It has three parts: an audit of the docs as they
stood on 13 December 2026, research on how good docs sites are organized and written,
and the choice of address for the site. Every outside claim names its source. Sources
were read on 13 December 2026.

## 1. The docs before the rebuild

### What was published

Mintlify published every `docs/*.md` file from the repository root (D365 records the
move to `docs/docs.json`). Seven pages were in the menu: `skills`, `sync`,
`connections`, `hosting`, `what-goes-in-the-record`, `data-categories`, and
`architecture`. Seven more were published without a menu entry: the four upgrade
guides, `coaching-skill-standard`, `contributing-a-calculation`, and
`publishing-skills`.

| Page | Reader | Words | Type | Generated |
| --- | --- | --- | --- | --- |
| skills | athletes and agent users | 1,100 | reference and install steps | no |
| sync | athletes | 1,100 | reference | yes, from `connect/src/providers.rs` |
| connections | maintainers | 2,900 | research study, with a 3.2.0 reference part | no |
| hosting | host operators and app developers | 14,800 | reference and how-to | no |
| what-goes-in-the-record | people changing the format | 1,800 | explanation | no |
| data-categories | app developers and host operators | 5,700 | reference | yes, from `core/src/access/` |
| architecture | code contributors | 1,800 | explanation | no |
| upgrading-to-* (4) | people upgrading | 650–1,050 each | how-to | no |
| coaching-skill-standard | skill authors | 680 | reference | no |
| contributing-a-calculation | code contributors | 1,000 | how-to | no |
| publishing-skills | the maintainer | 540 | internal checklist | no |

Other guides lived outside `docs/` and were not published: `README.md` (2,700 words,
also the npm package's readme), `SPEC.md` (11,600 words), `mobile/README.md` and the
Swift and Android guides, and the READMEs of the examples. `host/`, `connect/`, and
`wasm/` had no readme.

### Problems found in the published pages

- **Two titles on every page.** No page had frontmatter, so Mintlify made a title from
  the file name and then showed the page's own `# ` heading.
- **Words a newcomer could not follow.** About 270 uses of 23 technical terms were never
  explained. The most frequent were HRV (39), FIT (31), RMSSD (19), libSQL (17),
  Idempotency-Key (16), SDNN (14), S3 (12), MCP (11), OAuth (11), and WebAssembly (10).
  HRV was never written out.
- **Internal references.** 165 decision numbers (82 in `hosting.md` alone), 33 links into
  `build-history/`, and 122 source paths in backticks. Readers could not follow them.
- **Research tone.** `connections.md` was titled as a study, called itself "frozen",
  graded providers by an internal list, and used build-tier words such as "fast-follow".
  `what-goes-in-the-record.md` marked seven rules "Proposed", although D291 had adopted
  them. `hosting.md` used "the plan", "not built", and "has not been run" in many places.
- **Out-of-date facts.** `skills.md` counted 24 and 27 skills; the repository had 31
  calculation skills, and seven were missing from its tables. `upgrading-to-3-2-0.md`
  did not mention `ath connect`, `ath pull`, or `ath sync`. `connections.md` described
  an iPhone companion app that does not exist.
- **Maintainer notes shown to readers.** Both generated pages showed "Do not edit it by
  hand" to every reader.

No page held a real person's name, a real workout date, a route, or a device list.

### The earlier guides at ath.fit/docs

A separate set of guides was published at `ath.fit/docs` from another repository. It had
32 pages: three introductions, 29 command pages, a command reference, and release notes.
The command pages shared one layout (usage, arguments, what it does, examples, options,
related commands), stated the safety rules plainly, and offered a Markdown copy of every
page.

They had fallen behind the program:

- They named 3.1.0 as the latest release after 3.2.0 was published.
- They had no pages for `ath connect`, `ath disconnect`, or `ath sync`, and described
  `ath pull` as the one-day Garmin read it was before 3.2.0.
- The `ath migrate` and `ath check` pages stopped at migration step 9.
- The release notes skipped from 1.1.0 to 2.1.3.
- Some examples used folder names, an athlete name, a timezone, and a remembered device
  change that together pointed to one real person. The rebuilt docs use invented
  examples only.
- No page showed what a command prints.

### Released features with no user docs

- The npm `database` API, about 90 functions, and the host client, about 60 methods.
- The WebAssembly core in `athleticstandard/core`.
- The access file that `ath export --share` reads.
- The demo record in `examples/demo-athlete/`.
- `ath key set garmin` and `GARMIN_PERSONAL_API_KEY`, which work but were not in the help.

## 2. How good docs sites are organized

### Structure

- Diátaxis names four kinds of page by asking two questions: is the reader doing or
  learning, and are they at work or studying? Doing and learning is a tutorial. Doing at
  work is a how-to guide. Knowing at work is reference. Knowing while learning is an
  explanation. <https://diataxis.fr/compass/>
- Diátaxis is a check on each page, not a menu: it advises against empty sections and
  against organizing docs around the four types. <https://diataxis.fr/how-to-use-diataxis/>,
  <https://diataxis.fr/map/>
- Canonical gives every page one and only one type.
  <https://ubuntu.com/blog/diataxis-a-new-foundation-for-canonical-documentation>
- Cloudflare gives every product an Overview and a Get started page from the start, and
  orders sections from overview to reference and glossary.
  <https://developers.cloudflare.com/style-guide/documentation-content-strategy/information-architecture/>
- Mintlify advises seven or fewer top-level sections, key pages within two levels,
  labels under four words, verbs for task sections and nouns for reference sections, and
  separate tabs only where readers' paths really differ.
  <https://www.mintlify.com/docs/guides/navigation.md>
- Showing the few main options first and moving the rest one level down tests well;
  going past two levels usually tests poorly.
  <https://www.nngroup.com/articles/progressive-disclosure/>

### How similar products organize their docs

| Product | Top level | Command reference |
| --- | --- | --- |
| Supabase | Start, Products, Build, Manage, Reference, Resources | One page per command, grouped by family. <https://supabase.com/docs/reference/cli/introduction> |
| Vercel | Product areas | An overview of every command, then one page per command. <https://vercel.com/docs/cli> |
| GitHub CLI | Commands A to Z | One page per command, generated from the code. <https://cli.github.com/manual/> |
| Deno | Runtime, API reference, Examples | One page per command, grouped by job. <https://docs.deno.com/runtime/reference/cli/> |
| OpenTelemetry | Getting started by role, Concepts, SDKs, Specifications | Specifications kept apart from guides. <https://opentelemetry.io/docs/> |
| FHIR | Getting started for developers, clinicians, and patients | One page per resource type. <https://hl7.org/fhir/> |

### Command pages

- The Command Line Interface Guidelines advise examples first, the common options
  first, and a link from the help text to the web page. <https://clig.dev/>
- `gh` builds its web pages and manual pages from the command definitions.
  <https://cli.github.com/manual/gh_pr_create>
- `kubectl` reference is generated from the source code.
  <https://kubernetes.io/docs/contribute/generate-ref-docs/kubectl/>
- A good command page holds: what it does in one line, usage, arguments, options with
  their defaults, examples, output, and related commands.

### Plain language

- Split sentences over 25 words.
  <https://guidance.publishing.service.gov.uk/writing-to-gov-uk-standards/writing-guidelines/clear-language/>
- Aim for 15 to 20 words a sentence, and a 6th to 8th grade reading level for general
  readers. <https://www.nngroup.com/articles/plain-language-experts/>
- One idea per sentence; short paragraphs on one topic.
  <https://centerforplainlanguage.org/learning-training/tools-training/>
- Use technical terms where you need them, and explain each one the first time.
  <https://guidance.publishing.service.gov.uk/writing-to-gov-uk-standards/style-guides/a-to-z-style-guide/>
- Define a term where it is used, not in a long list at the top.
  <https://developers.google.com/tech-writing/one/words>
- Write "you", use the active voice, use sentence case in headings, and start task
  headings with a verb. <https://developers.google.com/style/highlights>,
  <https://developers.google.com/style/headings>
- Put the most important thing first. Readers read only a fifth to a quarter of a page.
  <https://guidance.publishing.service.gov.uk/writing-to-gov-uk-standards/writing-guidelines/clear-structure/>
- The sources disagree on question headings: GOV.UK advises against them, the US federal
  guidance calls them the most useful kind, and Mintlify's AI search guide recommends
  them. <https://www.mintlify.com/docs/guides/geo.md>
- Vale checks prose against rule sets, including Google, Microsoft, write-good,
  proselint, and Readability. <https://vale.sh/hub/>,
  <https://github.com/errata-ai/readability>

## 3. The address: ath.fit/docs or docs.ath.fit

- Google says either a subdomain or a folder is fine.
  <https://developers.google.com/search/docs/fundamentals/seo-starter-guide>,
  <https://www.seroundtable.com/seo-google-fight-subdomains-subdirectories-25126.html>
- Ahrefs found neither is better in itself; link strength comes from internal links, and
  a move for search alone is not worth it. <https://ahrefs.com/blog/subdomain-vs-subfolder>
- Google treats optimizing for AI search as ordinary search optimization, and does not
  read `llms.txt`.
  <https://developers.google.com/search/docs/fundamentals/ai-optimization-guide>
- No study was found that shows the choice of address changes how often AI tools cite a
  site. What matters is that crawlers can reach the pages, that headings and descriptions
  are clear, and that `robots.txt` lets the AI search crawlers in: OAI-SearchBot
  (<https://developers.openai.com/api/docs/bots>), PerplexityBot
  (<https://docs.perplexity.ai/guides/bots>), and Claude-SearchBot
  (<https://support.claude.com/en/articles/8896518>).
- `robots.txt` applies per host, so a folder keeps one file for the whole site.
  <https://www.rfc-editor.org/rfc/rfc9309>
- Mintlify can serve a folder behind a Vercel rewrite. The rewrite must cover `/docs`,
  `/docs/:match*`, `/_mintlify/:path*`, `/mintlify-assets/:path+`, and `/api/request`.
  <https://www.mintlify.com/docs/deploy/vercel.md>
- Moved pages need permanent redirects, one old address to one new one, kept for at
  least a year.
  <https://developers.google.com/search/docs/crawling-indexing/site-move-with-url-changes>

The earlier guides already lived at `ath.fit/docs`, so the folder keeps every known
address working and needs no move between hosts. D365 records the choice.
