# v3.2.1 decisions

Decisions continue after D363 in [v3.2.0](../v3.2.0/decisions.md). The plan is
[spec.md](spec.md).

D364 and D365 were first written in the 3.2.0 folder, on the branch that rebuilt the
docs. 3.2.0 was already released, so they moved here with their study before that
branch merged. Their numbers and text did not change.

## D364. The docs are written for a first-time reader, in plain English

Every page on the docs site is written for a reader who has never used Athletic
Standard and may never have used a terminal or a database. The rules are on the site
itself, in [Write the docs](../../docs/project/contribute/writing-docs.mdx), and they
extend D24:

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
- In prose the project is "Athletic Standard", with no short form. `ath.fit` is the
  address of the website and is written only as an address. Names in code stay
  `athleticstandard`, the command stays `ath`, and the record file stays
  `athlete.ath.sqlite`. The command help text follows the same naming, because the
  command pages are built from it (D365).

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
  explain this project's own words.
- Use a published style guide as it is, such as Google's. Rejected because none covers
  this project's needs: sport words, health measures that must stay apart, and
  invented-data rules. The rules cite those guides where they agree.
- Questions as every heading, which some AI search guides advise. Rejected because
  task headings that start with a verb are easier to scan, and GOV.UK advises against
  question headings. Questions stay where readers ask them.
- Call the project "ATH.FIT", the name of the website, the first time on a page, and
  "ATH" after that. Rejected because the open source project is Athletic Standard, and
  ATH.FIT names the website. The package, the version field, and the format already
  carry the Athletic Standard name, and one project should have one name in front of
  readers.

## D365. One docs site at ath.fit/docs, organized by task, with generated reference pages

The docs are one Mintlify site, built from `docs/` in this repository and served at
`ath.fit/docs`. `docs.ath.fit` redirects there permanently.

A switch at the top of every page chooses one of two sides, built with Mintlify's
navigation versions:

- **For athletes**: Get started, Add your data, Use your data, Share and protect, and
  Reference (the command pages, the calculation skills, the providers, and help).
- **For developers**: Get started, JavaScript, Mobile, Host, API reference, Format
  reference, and Contribute.

The front page appears on both sides and offers both paths equally. Inside a tab, the left
menu holds groups of three to nine short pages, and each page does one job. A topic that
needs more than about six sections becomes several pages, so the menu, not one long page,
shows how the topic is organized.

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
- One menu for both readers, with six tabs. Rejected because athletes and developers
  look for different things, and a mixed menu made each of them read past the other's
  pages. A switch keeps each side's menu short, and the AI index lists the two sides
  separately, so an agent can tell which half answers its question.
- Long pages with numbered sections, as the earlier hosting guide was. Rejected because a
  reader has to scroll a single page to find one task, and search results and AI tools
  land on the whole page instead of the answer.
- Keep publishing the research studies with their decision numbers and appendix links.
  Rejected because a reader cannot follow them. The studies stay on the site, cleaned
  up, with their sources listed at the end.

## D366. A patch release changes the software version only

Version 3.2.1 is a patch under
[D290](../v3.0.0/decisions.md#d290-version-300-under-a-clearer-version-rule). It fixes
how the Android library is packaged (D367) and changes no record, command, or
calculation. A patch release changes the software version only. The record format
version, the SQL schema step, and every database stay as they are. This refines
[D152](../v2.0.0/decisions.md#d152-one-software-version-200) for patches. After a minor
or major release, the program, the record, and the database still share one version.
After a patch, the program's version is the higher one.

The code keeps the two versions as two named constants in
`core/src/model/package.rs`, so no code has to guess which one a number means:

- `SOFTWARE_VERSION` names the program or a package. It is the crates' version, 3.2.1.
- `ATHLETIC_STANDARD_VERSION` names the data. It stays 3.2.0.

A test fails when the two differ in their major or minor number, or when the record
format version is the higher one. Another test fails when a crate, a Gradle file, or
the npm package names a different software version.

These report the software version, 3.2.1, because they name a program or a package:

- `ath --version`, `ath-host --version`, and the version `ath --update` compares with
  the latest release.
- `version` in `packages/npm/package.json`, which the release workflows read to name
  the tag, and `ATH_PACKAGE_VERSION` in the npm package.
- `libraryVersion()` in the Swift and Kotlin library, which
  `release-mobile-packages.yml` compares with the tag.
- The version of every crate, of `mobile/android/gradle.properties`, and of the example
  app's copy. So do the Maven coordinate, the XCFramework zip, the release archives,
  and `version` in `android-report.json` and `apple-report.json`.
- `software_version`, new in the answer to the WebAssembly `version` request, and
  `SOFTWARE_VERSION`, new in the npm package's generated native constants.
- `tool_version` and `agent_version` in the author of a record that `ath` writes,
  because they name the program that wrote it. A host already asks a service for its
  own program version in `tool_version`.

These keep the record format version, 3.2.0, because they name the data:

- `athleticstandard_version` in new databases, exported packages, shared copies,
  recording files, and backtest reports, and in the database information the phone
  library returns.
- `athleticstandard_version` in the WebAssembly `version` answer, and
  `ATHLETIC_STANDARD_VERSION` in the npm package.
- `athleticstandard_version` in a host's `/v1/capabilities`, and the folder of the host
  API description.
- `schema/3.2.0/`, `SPEC.md`, and the SQL migrations. There is no step 11.
- Each skill's `version` and the version it expects. A skill describes the record and
  the commands, and a patch changes neither.

A 3.2.0 database opens in 3.2.1 with no upgrade, because it already has the version and
the SQL step that 3.2.1 writes. A database that 3.2.1 creates opens in 3.2.0 for the
same reason.

A patch release gets its own build-history folder, named for its software version,
such as `v3.2.1/`. The folder of the record format it keeps, `v3.2.0/`, describes a
released version, and the patch has its own decisions and progress. This replaces
[D144](../v1.0.0/decisions.md#d144-npm-package-version-and-format-version-use-different-folder-names)
for patch releases.

Rejected alternatives:

- A migration step 11 that only records 3.2.1. Rejected because every record would
  need `ath migrate`, and a 3.2.0 app could no longer open a record that 3.2.1 had
  upgraded. The release changes no data, so no database should change.
- One constant, with each place comparing only the major and minor numbers. Rejected
  because every place would have to know which number it means, and a later change
  could mix them up without a failing test.
- Skills named for the software version. Rejected because `ath skill install` would
  replace each installed tool skill with the same text, and every calculation skill
  file would change for a release that changes no method.

## D367. The Android POM names its developers, and a branch run checks it

The POM of `ai.athleticstandard:athleticstandard` names one developer. The POM is the
file that describes the library to Maven. The developer's name is
`Athletic Standard contributors`, and its ID and address are the repository owner's
GitHub account. It has no email address. The Maven name does not change.

`mobile/scripts/stage-android.sh` reads the POM as XML right after Gradle writes it,
beside the JNA check. It fails when the POM lacks a field Maven Central requires:

- a name, a description, and an address (`url`);
- at least one license, with a name;
- at least one developer, with a name;
- an `scm` section, with an address.

`validate.yml` runs the script on every branch run of the release workflow, so a
missing field fails before a release.

3.2.0 was released without its Android library, because no Maven Central credential
was set. D332 lets a missing credential block only publication. When the upload ran
later with a credential, Maven Central refused it with one error: "Developers
information is missing". The archive, the signatures, and the checksums passed. No
check read the POM's descriptive fields before a release, so the error showed up only
after one.

Rejected alternatives:

- Check the POM only in the release job, before the upload. Rejected because the
  release has tagged its commit by then, and the fix would need a new version anyway.
- Publish the fixed library as 3.2.0. Rejected because the 3.2.0 tag names a commit
  whose POM has no developers, and a release publishes only what its tagged commit
  built and tested (D332).
- An email address on the developer. Rejected because the POM already names the
  repository, which is where the project is reached.

## D368. The command help is plain English, and tests check its shape

The help of every `ath` command follows the writing rules of D364. Its descriptions
and examples are written for a reader who has never used Athletic Standard. The root
description names Athletic Standard. Each command's description is short enough to be
its docs page's description: 160 characters or fewer once the generator starts it with
a capital and ends it with a full stop. Only words change. Every command, argument,
option flag, default, and behavior stays as it was, and so does every error message
and every other output.

`ath --help` lists the commands under the six groups the docs menu uses, in the
menu's order: Set up, Add your data, Look at your data, Calculate and predict, Fix
your data, and Share and back up (D365).

The tests that compare the command line with the 2.1.0 inventory,
`tests/cli_inventory.rs` and `tests/cli_executable.rs`, check each help text's shape
instead of its words:

- the usage line;
- the argument names;
- the option flags;
- the subcommand names.

Each must be the 2.1.0 one plus the later changes recorded in the `cli-changes.md`
of 2.1.2, 3.0.0, and 3.2.0. The changes are listed once, in
`tests/inventory_support/mod.rs`. A probe that prints help keeps its exit status,
and its help must have the expected shape and be what `ath <command> --help`
prints. Every other probe keeps its 2.1.0 output byte for byte. The full words are
still checked: `tests/generated.rs` fails when
`skills/athletic-standard/references/cli.md` or a command page in `docs/cli/`
differs from the command table. The changes are listed in
[cli-changes.md](appendix/cli-changes.md).

The command pages of the docs site are built from the help (D365), so help written
for people who already knew the project made pages a first-time reader could not
follow. The old help said "v1 package" where the code restores a package that
`ath export` wrote in version 2.0.0 or later. `ath key set` accepted `garmin`, but
its help named only `vercel` and `openrouter`.

The inventory tests compare the native program with the 2.1.0 evidence that D218
keeps in build history. What they protect is the command surface: the commands,
their arguments and options, and what each run prints. The help's words are not part
of it. After this rewrite every help text differs from the inventory, so a
byte-for-byte check would need a second copy of the whole help inside the tests.

Rejected alternatives:

- Keep the byte-for-byte checks, and patch each new help text into the expected
  text as earlier versions did. Rejected because every help text changed, so the
  tests would hold a second copy of all the help, and each later change of words
  would need the same edit in three places. `references/cli.md` already holds the
  whole text, and `tests/generated.rs` already fails when it is behind.
- Write a new inventory with the new words. Rejected because the 2.1.0 inventory is
  preserved evidence of the 2.1.0 program (D218), and `build-history/` is
  append-only.
- Keep the four 3.2.0 help groups and give the docs menu its own groups. Rejected
  because a reader moves between `ath --help` and the docs, and D365 says the menu
  groups commands the way the help does.

## D369. Run the docs checks when only the docs change

For pull requests and pushes to `main`, compare the full change with its base.
If every path is under `docs/`, run Vale, Mintlify, and the Linux tests for the
site, generated files, public data, mobile and host guides, and JavaScript
reference. Skip the release reminder. A change outside `docs/` still runs the
cross-platform checks (D225, D226). A mixed change runs both sets of checks.
The required `checks passed` job fails if a selected job fails or is missing.

A page edit cannot change the executable. Running every platform test on every
save repeats work. Skipping the whole workflow would leave the required check
pending. Selecting by branch name would miss code changes on a docs branch.

Keep related Mintlify edits on one branch. For a same-repository Mintlify pull
request with only docs changes and no written description, list the changed
pages and new headings. Replace date-only titles. Preserve the review link and
human edits. Do not combine branches automatically. Two drafts can change the
same page in different ways.
