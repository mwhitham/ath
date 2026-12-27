# Writing the Athletic Standard docs

These instructions are for an agent that writes or updates pages on the Athletic
Standard docs site. The site is built from `docs/` in this repository and served at
`https://ath.fit/docs`. `docs/docs.json` holds the menu and the redirects.

## Follow the writing rules

Read `docs/project/contribute/writing-docs.mdx` before you write. Every page follows
it: who the reader is, the four page types, sentence length, banned words, how to
explain technical and sport words, names, examples, and safety notes. In prose, write
"Athletic Standard", never a short form. `ath.fit` is only the website address. Code
names stay `athleticstandard`, and the command is `ath`.

## Write for one side

A switch at the top of the site chooses one of two sides. Each page is on one side,
and is written for that side's reader.

- **For athletes:** people who keep their own record with `ath` and an AI agent. Many
  have no technical background. Tabs: Get started, Add your data, Use your data,
  Share and protect, and Reference.
- **For developers:** people who build apps on the libraries and on `ath-host`. Tabs:
  Get started, JavaScript, Mobile, Host, API reference, Format reference, and
  Contribute.

Every page must be in the menu in `docs/docs.json`. Each page does one job. A topic
that needs more than about six sections becomes several pages. When a page moves, add
a redirect in `docs/docs.json`, so old links keep working.

## Start from a template

Pick the page type first, then copy its template from `.mintlify/templates/`:

- `tutorial.mdx`: teaches by doing one small thing from start to finish.
- `how-to.mdx`: helps a reader who knows what they want to do get it done.
- `reference.mdx`: lists facts to look up.
- `explanation.mdx`: says how something works and why.
- `command-notes.mdx`: the hand-written notes on what one command does, in
  `docs/snippets/cli/`.
- `command-problems.mdx`: what can go wrong with one command, in
  `docs/snippets/cli/what-can-go-wrong/`.

## Do not edit generated pages

A program writes these pages from the code. Change the source instead, then run
`ATH_WRITE_GENERATED=1 cargo test --test generated`:

- `docs/cli/*.mdx`, from `src/cli/spec.rs` and `src/cli/examples/`. To change what a
  command page says about the command, edit its notes files in `docs/snippets/cli/` and
  `docs/snippets/cli/what-can-go-wrong/`.
- `docs/reference/skills/*.mdx`, from each skill's `SKILL.md` in `skills/`.
- `docs/reference/format/record-types/*.mdx`, from `core/src/model/`.
- `docs/reference/format/data-categories/*.mdx`, from `core/src/access/`.
- `docs/reference/providers/sync.mdx`, from `connect/src/providers.rs`.
- `docs/api/host-api.json`, from `host/src/operations.rs` and `host/src/shapes.rs`.
- `docs/developers/api/javascript/*.mdx`, from `packages/npm/src/`. Run `npm run docs`
  in `packages/npm` for these.

## Run every command for real

Show every command with the output it really prints. Never write output by hand.

1. Install the released `ath` with `npm install -g athleticstandard`, or build it with
   `cargo build`. Check `ath --version`, and match the version you name on the page.
2. Work in a new empty folder, with `HOME` set to another new folder, so nothing
   touches a real record.
3. Copy the synthetic demo record `examples/demo-athlete/athlete.ath.sqlite` into that
   folder, or use the synthetic exports in `tests/fixtures/exports/`, or an invented
   file. Use `ath init --no-skill` unless the page is about skills.
4. Paste the output. Record IDs and times change between runs, so say so on the page.

Use invented people and invented values only. Never use real health data. If a
command needs a real provider account, show the command and say that its output is
not shown.

Check code examples the same way. The Node examples are in `packages/npm/examples/`,
the phone examples in `mobile/`, and the host examples in `examples/host-starter/` and
`examples/host-mcp/`. Trace each call to its code or a test before you describe it.

## Check the pages

Run these before you open a pull request:

```sh
cargo test --test docs_site
vale sync && vale docs
(cd docs && npx mint validate && npx mint broken-links --check-anchors --check-redirects --check-snippets)
```

In the pull request, name the version you tested and list anything you could not
check.
