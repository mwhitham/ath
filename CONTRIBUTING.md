# Contributing

Use a feature branch and open a pull request against `main`. Keep each commit to one logical change.

## Edit the docs in Mintlify

Use one branch for related edits. To continue an open pull request, choose
**Review in Mintlify** on GitHub. Check the branch name before editing.
Mintlify saves edits to that branch automatically.

To collect edits before committing them, an admin can turn off **Auto-create
branches** and **Auto publish** in [editor settings](https://app.mintlify.com/settings/project/editor).
Start on the protected `main` branch. Preview the edits, then choose **Create
branch** once for the whole set. Mintlify opens a pull request on the first
commit. Choose **Request review** when a draft is ready.

Give the pull request a title and describe what changed for readers. GitHub
fills in a summary for Mintlify requests with no description. You can edit it.

Changes confined to `docs/` run the site checks and the tests that read the docs.
Changes outside `docs/` also need the full project checks.

## Roadmap

Use the Roadmap idea issue form for something to build. The issue is labeled `roadmap` and starts in Backlog. The Roadmap workflow places it on the board, and moves it to Done when the issue closes. The repository owner moves work to Up next. Build from Up next.

The public board is the project titled Roadmap: <https://github.com/users/mwhitham/projects/3>.

Do not put real health numbers, dates, or places in an issue. Describe the request. A public issue keeps whatever you write.

## Protect health data

Never commit a real health export or athlete file. This rule applies to public and private repositories because clones, logs, and old commits retain deleted data.

Keep real validation data in encrypted storage outside Git. Public bug reports, tests, and decisions must use the smallest invented example that proves the behavior. Remove exact workout dates, locations, birth dates, travel clues, device inventories, and sample values.

Files under `tests/fixtures/` and `examples/demo-athlete/` are synthetic. Adding a health-shaped file requires an entry with its exact path and SHA-256 in `tools/public-data-allowlist.json`. Health-data files also require an explicit exception in `.gitignore`. `tests/public_data.rs` enforces both.

Do not upload real exports to public continuous integration. Run private validation locally and publish only a sanitized conclusion.

## Build

Install the Rust toolchain named in `rust-toolchain.toml`, then build from the repository root:

```sh
cargo build
```

The npm package in `packages/npm/` has its own dependencies. Install them with `npm ci` in that folder. Its tests run `target/debug/ath`, or the executable named by `ATH_NATIVE_EXECUTABLE`.

## Verify a change

Run:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd packages/npm
npm ci
npm run typecheck
npm test
```

`cargo test` also checks public data and every generated file.

## What GitHub checks

- **Every pull request push, and every push to `main`:** the quick check. Linux
  runs formatting, Clippy, every Rust test, and the npm tests on Node 24.
  macOS and Windows run Clippy and every Rust test. The `checks passed` job
  must pass before a merge. A new push cancels the run for the push before it.
- **A release:** the full check on Linux, macOS, and Windows, with release
  builds, archive and npm install checks, and Node 22 and 24. If everything
  passes, it tags the tested commit, stages the package on npm, and creates the
  GitHub release. The package is public only after the maintainer approves the
  staged version with their two-factor code (D251). The maintainer starts a
  release by commenting `/release` on a merged pull request, by Actions >
  Release cross-platform > Run workflow on `main` with `publish` ticked, or by
  pushing a version tag (D252). Comments from anyone but a repository admin
  start nothing. To run the full check on a branch without publishing, use Run
  workflow without `publish`.
- **The speed comparison with 2.1.0** runs only by hand: Actions > Release
  performance > Run workflow.

## Generated files

JSON Schema, the npm protocol module, the skill's command reference, the host API description (`schema/<version>/host-api.json`), and the demo database are generated from the Rust sources. After changing the record model, a command or its help, a protocol operation, or a host API operation or body, regenerate them and commit the result:

```sh
ATH_WRITE_GENERATED=1 cargo test --test generated
```

Do not edit a generated file by hand. Published historical schemas, the SQL files in `spec/sql/`, and the fixtures in `tests/fixtures/` are never regenerated.

## Skills

A change to a calculation skill keeps its worked example true:
`tests/skill_examples.rs` runs every `ath-example` block against the program. A
changed method gets a new operation name (`use:`); the old name keeps its
arithmetic so an edited file still gives its old answer (D230). Add the shipped
file's previous SHA-256 to `PREVIOUSLY_SHIPPED_CALCULATIONS` so `ath skill install`
can update unedited copies (D231).

A new coaching skill, such as running or cycling, must meet the standard in
[Write a coaching skill](https://ath.fit/docs/project/contribute/write-a-coaching-skill)
(source: [`docs/project/contribute/write-a-coaching-skill.mdx`](docs/project/contribute/write-a-coaching-skill.mdx)),
including an independent review by a qualified coach. Start from
[`docs/templates/coaching-skill/SKILL.template.md`](docs/templates/coaching-skill/SKILL.template.md).

Never publish a skill or list it on skills.sh from a pull request. Test installs
locally with `DISABLE_TELEMETRY=1 DO_NOT_TRACK=1`. Publishing is a manual step for
the maintainer: [`.github/publishing-skills.md`](.github/publishing-skills.md).
