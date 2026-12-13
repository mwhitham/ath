# v3.2.1 decisions

Decisions continue after D363 in [v3.2.0](../v3.2.0/decisions.md).

D364 and D365 were first written in the 3.2.0 folder, on the branch that rebuilt the
docs. 3.2.0 was already released, so they moved here with their study before that
branch merged. Their numbers and text did not change.

## D364. The docs are written for a first-time reader, in plain English

Every page on the docs site is written for a reader who has never used ATH.FIT and may
never have used a terminal or a database. The rules are on the site itself, in
[Write the docs](../../docs/project/contribute/writing-docs.mdx), and they extend D24:

- Each page is one of four types: a tutorial, a how-to, a reference page, or an
  explanation. Each type has a template in `.mintlify/templates/`.
- One idea per sentence, 25 words at most, and 3 sentences at most per paragraph. Write
  to "you", in the active voice and the present tense.
- Every technical word and sport word is explained in plain words the first time it
  appears on a page, in the same sentence. Abbreviations are written out first.
- Every command is shown with the output it really prints, from the demo record or an
  invented file. Examples use invented people and values only.
- Task headings start with a verb. Questions are headings only on the common-questions
  and problem pages, and in explanations that answer a question readers ask.
- Each page has a one-sentence description and keywords, and answers its main question
  in its first paragraph, so search engines and AI tools can find and quote it.
- In prose the project is "ATH.FIT" the first time on a page, then "ATH". "Athletic
  Standard" appears only where a page explains the name. Names in code stay
  `athleticstandard`, and the command stays `ath`. The command help text follows the
  same naming, because the command pages are built from it (D365).

Vale, a prose checker, enforces the word list and warns on reading level. Mintlify's
own checks and `tests/docs_site.rs` enforce the page rules that a program can check. A
reviewer reads each new page once against the list.

The earlier docs were written for people who already knew the project. The audit in
[docs-study.md](appendix/docs-study.md) found about 270 technical terms that were never
explained, 165 decision numbers, and 33 links into `build-history/` across 14 published
pages. Readers who are new to training data, to the terminal, or to the project could
not follow them.

Rejected alternatives:

- Write for developers only, and link newcomers to outside tutorials. Rejected because
  athletes who keep their own record are a main reader, and an outside tutorial cannot
  explain ATH's own words.
- Use a published style guide as it is, such as Google's. Rejected because none covers
  this project's needs: sport words, health measures that must stay apart, and
  invented-data rules. The rules cite those guides where they agree.
- Questions as every heading, which some AI search guides advise. Rejected because
  task headings that start with a verb are easier to scan, and GOV.UK advises against
  question headings. Questions stay where readers ask them.
- Keep "Athletic Standard" as the name in prose. Rejected because the site, the
  website, and the address are ATH.FIT, and one project should have one name in front
  of readers.

## D365. One docs site at ath.fit/docs, organized by task, with generated reference pages

The docs are one Mintlify site, built from `docs/` in this repository and served at
`ath.fit/docs`. `docs.ath.fit` redirects there permanently. The menu has six tabs:

1. Get started: a front page with two equal paths, one for athletes and one for app
   builders, plus the quickstarts and the main ideas.
2. Athlete guides: how-to pages for every task with the `ath` command.
3. Build apps: the JavaScript, WebAssembly, iPhone, Android, and host clients.
4. Run a host: setting up and running `ath-host`.
5. Reference: one page per command, the record format, providers, skills, the APIs,
   the glossary, and releases.
6. Project: principles, the research studies, and how to contribute.

Reference pages that a program can write are generated, so they cannot drift from the
code:

- One page per top-level command, from the command table in `src/cli/spec.rs` and the
  examples in `src/cli/examples/`. Subcommands are sections of their parent's page. A
  hand-written notes file in `docs/snippets/cli/` adds what the command does and what
  can go wrong. The menu groups commands the same way `ath --help` does.
- One page per calculation skill, from its `SKILL.md`.
- The record types, from the model in `core/src/model/`.
- The data categories and the provider table, as before (D340, D338).
- The host API pages, from the OpenAPI description that `host/src/operations.rs`
  already generates (D266).

`tests/generated.rs` fails when a generated page is behind its source.
`tests/docs_site.rs` checks that every published page is in the menu, has a title and
a description, and that every command has a page, and that every address of the
earlier guides still leads somewhere.

The earlier guides at `ath.fit/docs` were written by hand in a separate repository.
They fell behind the program: they named 3.1.0 as the latest release after 3.2.0 was
out, had no pages for `ath connect`, `ath disconnect`, or `ath sync`, and described
`ath pull` as it was before 3.2.0. The study is in
[docs-study.md](appendix/docs-study.md).

Rejected alternatives:

- `docs.ath.fit` as the address. Rejected because the earlier guides already live at
  `ath.fit/docs`, so search engines and AI tools know those addresses, and one host
  keeps one set of crawler rules. Google treats both forms the same, so the move would
  cost redirects and gain nothing.
- Hand-written command pages. Rejected because that is how the earlier pages drifted.
- One page per subcommand, as `gh` does. Rejected because most subcommands are a few
  lines, and readers look for the command they typed first.
- Tabs for the four page types (tutorials, how-to, reference, explanation). Rejected
  because readers arrive with a task, not a page type. Each page still has one type.
- Keep publishing the research studies with their decision numbers and appendix links.
  Rejected because a reader cannot follow them. The studies stay on the site, cleaned
  up, with their sources listed at the end.
