# v3.2.1 progress

Status: **built; not released.** The plan is [spec.md](spec.md), and the
decisions are D364–D368 in [decisions.md](decisions.md).

The versions before it are released: 3.1.0 on 5 December 2026, and 3.2.0 on
8 December 2026.

| Step | What | Status |
|---|---|---|
| 0 | Plan and decisions D366 and D367; D364, D365, and the docs study moved here from `v3.2.0/` | done |
| 1 | Two version constants: the software version and the record format version (D366) | done |
| 2 | Software version 3.2.1 in every crate, the npm package, and the Gradle files, with the install lines in the guides; record format 3.2.0 (D366) | done |
| 3 | The developers in the Android POM, and the POM check in `stage-android.sh` (D367) | done; Gradle not run here |
| 4 | The hidden key prompt reads the standard input the command holds; Ctrl-C ends it, and the terminal settings come back | done; Linux and Windows not run here |
| 5 | Docs writing rules, page templates, and the checks: Vale, Mintlify's checks, and `tests/docs_site.rs` (D364) | done |
| 6 | One docs site in `docs/` with two sides, For athletes and For developers, and short one-job pages (D365) | done |
| 7 | Generated reference pages: commands, calculation skills, record types, data categories, providers, the host API, and the JavaScript API (D365) | done |
| 8 | The help of every `ath` command rewritten in plain English, in the six groups of the docs menu (D368) | done |
| 9 | Guides for every tab on both sides, replacing the earlier hand-written guides | done |
| 10 | Redirects for every address of the earlier guides, and every reference to the removed guide files updated | done |
| 11 | Release from `main`, publish the Maven deployment, and run `release-mobile-packages.yml` | not started |

## Step 1: two version constants

- `SOFTWARE_VERSION` and `ATHLETIC_STANDARD_VERSION` sit side by side in
  `core/src/model/package.rs`. `ath --version`, `ath-host --version`,
  `libraryVersion()`, and the `tool_version` and `agent_version` of records `ath`
  writes use the first. Everything that names the data uses the second (D366).
- The WebAssembly `version` answer gains `software_version`, and the npm package's
  generated native constants gain `SOFTWARE_VERSION`. An npm test checks that
  `ATH_PACKAGE_VERSION` equals it.
- The skills name the record format version, so `tests/assets_skill.rs` compares the
  shipped skill's version with it.

## Step 2: software version 3.2.1

- Every crate, `Cargo.lock`, `packages/npm/package.json` and its lock file,
  `ATH_PACKAGE_VERSION`, and both `gradle.properties` files name 3.2.1. The record
  format version, `schema/3.2.0/`, and the SQL migrations are unchanged. The
  regenerated files differ only in the npm `SOFTWARE_VERSION` constant.
- The Swift and Android install lines name 3.2.1. `mobile/README.md` says once that
  3.2.1 is a packaging fix and that the Android library was never published at 3.2.0.
  A test in `mobile/tests/guides.rs` checks every Android install line.
- `SPEC.md` section 13 and the README say that 3.2.1 keeps the 3.2.0 database.
- `docs/hosting.md` still says `ath-host version` prints 3.2.0. The docs rebuild owns
  that file.

## Step 3: the Android POM

- The POM names one developer, `Athletic Standard contributors`, with no email address.
- The check in `stage-android.sh` ran against a POM written from the Gradle
  publication settings, and against six copies, each missing one required field: the
  name, the description, the `url`, the licenses, the developers, or the `scm`. The
  complete POM passed. Each copy failed and named the missing field. An empty license
  list, an empty developer list, and a blank description failed too.
- The machine that made these changes has no Android SDK and no Java, so Gradle did
  not write the real POM here. The next branch run of Release cross-platform writes
  it and runs the check.

## Step 4: the hidden key prompt

- `prompt_secret` in `src/runtime/keyring.rs` takes the standard input that the
  command holds. `Context::ask_secret` in `src/cli/runtime.rs` passes it. `ath key set`
  and `ath connect` call `ask_secret`. The test seam `Services::prompt_secret` takes
  the input too.
- On macOS and Linux the prompt turns off echo and line editing with `tcsetattr`,
  keeps the terminal's Ctrl-C signal, and catches Ctrl-C, Ctrl-Backslash, a closed
  window, and a request to stop. The settings and the signal handlers come back when the
  prompt ends. `libc` is a new dependency of the command line on macOS and Linux.
- Two new tests in `tests/cli_terminal.rs` answer the prompt of `ath connect garmin`
  and press Ctrl-C at the prompt of `ath key set vercel`. Both pass on macOS. Both
  time out when the second lock of standard input is put back. A unit test checks
  that an interrupted read refuses once a signal is recorded.
- This machine runs macOS only, so the Linux build and tests did not run here. Each
  `libc` name the prompt uses exists for Linux in libc 0.2.191, and CI tests on Linux.
  The Windows path did not change.

## Steps 5 to 10: the docs site

- The writing rules are on the site, in `docs/project/contribute/writing-docs.mdx`,
  with a template for each page type in `.mintlify/templates/`. Vale checks the words
  with the Google and Readability rule sets and the project's rules in
  `.vale/styles/ATH/`. A docs pull request also runs `mint validate`,
  `mint broken-links`, and `mint a11y`. `tests/docs_site.rs` checks that every page
  is in the menu, has a title and a short description, and names no decision outside
  the Project pages (D364).
- `docs/docs.json` splits the menu into For athletes and For developers. The Mintlify
  settings moved into `docs/` (D365).
- The command pages, the calculation skill pages, the record type pages, the data
  category pages, the provider sync page, and the host API description for the site
  are written by `ATH_WRITE_GENERATED=1 cargo test --test generated`. The JavaScript
  API pages are written by `npm run docs` in `packages/npm`. Each command page also
  shows a hand-written notes file from `docs/snippets/cli/` (D365).
- In prose the project is Athletic Standard everywhere: the pages, the site name in
  `docs/docs.json`, the command help, the generated pages, the README, and
  `AGENTS.md`. `ath.fit` appears only as the website address (D364).
- The help of every command is plain English, and `ath --help` lists the commands in
  the six groups of the docs menu. Only words change. The help tests check each help
  text's shape instead of its words. The changes are in
  [cli-changes.md](appendix/cli-changes.md) (D368).
- Every tab has its guides. They replace `docs/hosting.md`, `docs/connections.md`,
  `docs/architecture.md`, `docs/what-goes-in-the-record.md`, the skill and
  calculation guides, the upgrade guides, and the mobile guides. The host pages show
  `ath-host 3.2.1`.
- Every address of the earlier guides at `ath.fit/docs`, and its Markdown copy,
  redirects to a new page. `README.md` is now a short introduction that links to the
  site. Code comments name the new files under `docs/`, and text a person reads,
  such as the `ath-host restore` refusal in remote mode, names the published address.

## Maintainer checks

- [ ] A branch run of Release cross-platform passes the Android job with the POM
  check.
- [ ] Release 3.2.1 from `main` with `/release` on the merged pull request.
- [ ] Publish the Maven deployment on central.sonatype.com, then run
  `release-mobile-packages.yml` for `v3.2.1`.

## Docs review and checks (D369)

Added a shorter check for docs-only changes and summaries for Mintlify pull
requests. The contributor guide explains how to keep related edits together.
