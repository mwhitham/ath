# v3.3.0 progress

Status: **in progress; not released.** The plan is [spec.md](spec.md), and the
decisions are D370–D428 in [decisions.md](decisions.md).

## Part A. Profile fields and food targets

| Step | What | Status |
|---|---|---|
| 0 | Plan and decisions D370–D374 | done |
| 1 | The calculation skill files 3.1.0 and 3.2.0 shipped, in the list `ath skill install` checks (D370) | done |
| 2 | Version 3.3.0, migration step 11, the profile fields, the `nutrition_target` record, and their categories (D370–D373) | done |
| 3 | An app's change keeps the parts it cannot read, including links, supplied fields, and summaries (D374) | done |
| 4 | Swift and Kotlin round trips of the new data | done; Kotlin not run here |
| 5 | The tool skill, the CrossFit and HYROX skills, and the docs pages | done |

## Part B. The MCP connector

The steps follow spec section 19.

| Step | What | Status |
|---|---|---|
| 0 | Plan and decisions D375–D385; D386–D395 added while building | done |
| 1 | The tool table and the generated tool list | done |
| 2 | `ath mcp serve`: reads, results, errors, protocol | done |
| 3 | Saving: result slot, `preview`, typed confirmation | done |
| 4 | Access levels and the settings file | done |
| 5 | Secret and sign-in pages, files and photos | done |
| 6 | `ath mcp install`, `status`, `access`, `remove`, browser menu, updates | done |
| 7 | Hosted connector: sign-in, approval, pages, host copy | done |
| 8 | Computer links: `ath mcp link`, login item, relay | done |
| 9 | Operator features, releases, container image, recipes | done, except the Railway template, which the maintainer publishes, and a key for each libSQL database (D390) |
| 10 | Docs, generated tools reference, release | done, except the release, which the maintainer runs (section 20) |

## Part B, steps 1 to 3

- `src/mcp/catalog.rs` lists one tool for each of the 52 commands, with its title,
  kind (read, save, or direct change), hints, and the kind of each input. Its tests
  check that every command has a tool and every tool a command, that names and
  titles suit every app, and that no tool offers `--file`, `--json`, `--yes`, or a
  typed confirmation.
- `ath mcp serve` uses `rmcp` 3.17.0 and answers MCP 2025-11-25 and 2026-07-28.
  `src/main.rs` starts it before the command line takes the standard streams.
- Each call runs the command through `cli::run_with_outcome` with its streams in
  memory. The saving commands report what they saved through `Context::report`,
  and the terminal text is unchanged.
- `erase`, `migrate`, and `repair --from-revision` ask the athlete to type the ID
  in a form: on 2026-07-28 as an "input required" result sealed to the call's
  inputs, and on 2025-11-25 as an `elicitation/create` request.
- `tests/mcp_serve.rs` starts the built `ath` on a copy of the demo record and
  checks, through the protocol: the tool list and hints; that a read returns what
  the command prints; refusals; that a preview saves nothing and a save stores the
  report with the app's name and version; a wrong typed ID, a declined form, an app
  without forms, and the right ID; and the sealed 2026-07-28 form, including a
  changed request state and changed inputs.
- Checks on macOS at this step: `cargo fmt --check` and `cargo clippy --all-targets
  -- -D warnings` clean; `cargo test`: 1,160 passed, 0 failed, 18 ignored.
- `link` and `delete` take no `--agent` option, so the records they change name the
  athlete, as on the terminal.

## Part B, step 4

- `src/mcp/settings.rs` keeps each app's record and access in `mcp.json` in the
  settings folder, written in one step and readable only by its owner.
- `src/mcp/access.rs` lists each level's tools. With chosen data it filters every
  record in a result with the core filter, counts only visible records for `stats`,
  refuses a series, recording, or calculation that read a hidden record, checks what
  `log` would add, and puts back the hidden parts of a `correct` (D374). The summary
  line shows a `--data` value as `<data>`, so a change never echoes hidden parts.
- `ath mcp access` shows or changes the access, and refuses a category that is never
  shared with an app.
- New tests in `tests/mcp_serve.rs`: read only, chosen data (a hidden record looks
  like a missing one, counts, and a refused series), a correction and its preview
  that keep a hidden description, and `ath mcp access`.
- Checks on macOS at this step: `cargo fmt --check` and `cargo clippy --all-targets
  -- -D warnings` clean; `cargo test`: 1,168 passed, 0 failed, 18 ignored.

## Part B, step 5

- `Services.person` (`src/cli/runtime.rs`) lets a command ask for a secret, open a
  sign-in link, or take a pasted address. `key set`, `connect`, and the host sign-in
  use it; on the terminal it is empty, and nothing there changed.
- `src/mcp/person.rs` serves the pages, asks the app to open each link on MCP
  2025-11-25, and on 2026-07-28 returns "input required" and keeps the command
  running until the app's next call. `oauth::wait_for_code` now ends at once when the
  athlete declines the sign-in link.
- A linked computer refuses these tools. File inputs must be full paths.
  `host connect` checks that its target file is new before the sign-in.
- Before this step, `key set` and every first provider connection failed through the
  connector, and `connect withings` always failed at its paste step.
- New tests: `src/mcp/person.rs`, `src/mcp/run.rs`, `src/mcp/link.rs`,
  `connect/tests/fake_provider.rs`, and in `tests/mcp_serve.rs` a key typed on a page
  (and a declined link, and an app without links), the same on 2026-07-28 with a
  tampered state and a used step, and a Polar sign-in through the connector: the app
  secret on a page, then the sign-in link, against a fake provider. The password
  store's own program is a stand-in in these tests.
- Checks on macOS at this step: `cargo fmt --check` and `cargo clippy --all-targets
  -- -D warnings` clean; `cargo test`: 1,194 passed, 0 failed, 18 ignored.

## Part B, step 7

Built on `build/3.3.0-host-connector` and merged at `fffb6c0`.

- `/mcp` in `ath-host` answers MCP 2026-07-28 and 2025-11-25, with its protected
  resource page at `/.well-known/oauth-protected-resource/mcp`. A missing or wrong
  token gets a 401 that names that page. Tokens for `/mcp` and for the host's API are
  kept apart (D389). A chat app that registers itself is accepted on `/mcp`.
  `ath-host check-sign-in` reports sign-in problems in plain English.
- An app the athlete has not approved gets the approval link, and an app that can
  open links is asked to open it. The pages sign the athlete in with a code and PKCE,
  keep a 30-minute session, check a token in every form, and run no script. The
  approval and the consent are stored with the wording's version, a hash of its text,
  and the operator's disclosure. The account page lists apps, computers, and consents,
  and can withdraw and unlink.
- `/v1/links` takes a linked computer's hello. Calls to one computer run one at a
  time. An offline computer gives the offline message, and no call waits.
- The host copy runs reads and previews through the real command, and saves through
  the host's write path, with the change log and receipts (D389).
- Directory step 3 holds approvals, consents, and links; a 3.2.0 directory upgrades
  and keeps its data (`host/tests/fixtures/directory-3-2-0.sql`).
- Tests: `host/tests/connector.rs` (8), over real HTTP and a linked computer that runs
  `link::answer` on a copy of the demo record.
- Not built here: a photo sent in the chat (12.7), a sign-in page for computers, and
  `erase`, `migrate`, and `repair` on the host copy, which are refused as needing the
  computer. The audit log and deletion records that section 16 puts in directory step
  3 come with the operator features (15.4). No test covers the 30-second ping of idle
  links.

## Part B, step 8

Built on the computer side and merged at `c2c2f1b9`.

- `src/mcp/computer.rs` holds `ath mcp link`, `ath mcp unlink`, and the link's lines
  in `ath mcp status`; `src/mcp/relay.rs` is the `ath mcp link --run` process, on
  `tungstenite` with TLS checked against the webpki roots, as `ureq` does. The close
  codes moved to `src/mcp/link.rs`.
- `src/runtime/scheduler.rs` adds login items beside the scheduled pulls: a launchd
  agent that runs at load and restarts after a failed exit, a systemd user service
  with `Restart=on-failure`, and a Task Scheduler task with a logon trigger and a
  restart after a failure.
- `ath host connect`, `ath host sign-in`, and `ath host test-kit` hung in the real
  program before the browser opened, because the opener thread waited for the lock on
  standard error that the command held. In-process tests never showed it. The address
  is now printed on the command's own thread.
- A renewed refresh token is saved at once when `ath mcp link` reuses a sign-in, so a
  failed check never leaves the earlier link with an ended token.
- Tests: `tests/mcp_link.rs` (14), against a WebSocket server on 127.0.0.1 that plays
  the host: welcome, a call on a copy of the demo record, pings during a long call,
  each close code, an unreachable host, a missing sign-in, and unlink.
- Not checked here: the real launchd, systemd, and Task Scheduler (tests use
  `ATH_SCHEDULER_FOLDER`), TLS against a real host, and real sleep and wake.

## Part B, step 7 review

A review of the merged steps 7 and 9 by area (connector security, the host copy and
links, releases), with each finding checked a second time, confirmed 17 findings and
rejected 2. All 17 are fixed on `build/3.3.0-host-connector` and merged at
`444a1da4`, each with a test that failed before its fix where one could:

- The pages' forms failed in every real browser, because `Referrer-Policy:
  no-referrer` makes a browser send `Origin: null`.
- Any app token of a person could link as their computer and take over a record's
  chat calls. Only the computer client links now.
- Each unapproved call deleted the approval link the athlete was using.
- A replaced record file made chat say the computer was offline; a withdrawn app's
  queued calls still ran; a stop cancelled running chat calls.
- Minor: the approval page used the name an app gives itself; a key-fetch failure was
  answered as a bad token; repeated saves were not marked; a silent, ended, or slow
  link held calls; hosted `import` and `export` gave the wrong refusal; `grade` was
  refused on the copy; link tasks were not awaited on a stop; the install guide's
  usage block missed `check-sign-in`.
- The Windows run of CI also found that the deploy test compared a path the host
  reads with a drive letter; it now checks the value in the file.
- Not shown before the fix: the lost link close on a stop needs remote libSQL storage,
  which does not run here.

## Part B, step 9: operator features

Built on `build/3.3.0-host-connector` and merged at `39719d60`.

- Deletion of one record or the whole account, export from `/account/export`,
  backups of one athlete with `backup_retention_days`, the audit log in directory
  step 3, log lines scrubbed of paths, addresses, record IDs, tokens, and values,
  limits per person and per address with 429 answers, at most 5 computer links per
  person, `ath-host report-access`, and `/v1/health` and `/v1/ready`. The Compose
  health check uses `/v1/health`.
- `docs/developers/host/duties-of-an-operator.mdx` names the feature for each duty
  and says it is not legal advice. The WorkOS guide covers the hosted connector.
- `ath mcp unlink` closes the link with code 4006, and the host forgets it. The
  computer stops on code 4005 with what to do.
- The log test runs the demo record through a running `ath-host`, with a record it
  cannot open, and finds no value in the log; with the scrubbing off, it fails.
- Not checked here: real Turso, `sqld`, and WorkOS; the remote database deletion uses
  their `DELETE` calls, untested. A computer that is off during `ath mcp unlink` never
  sends the goodbye, so the athlete unlinks it on the account page.
- `open_enrollment` covers the connector: on an invitation-only host, `/mcp`,
  `/v1/links`, and the approval page serve only a person the host knows.

## Part B, photos sent in a chat

Merged at `431152fe` (the computer) and `5773a43e` (the host). ChatGPT's file objects
arrive in a hosted `log` or `correct`; the host downloads each from public HTTPS
addresses only and passes the bytes to a linked computer, or attaches them on its
copy. Tests: `tests/mcp_files.rs` (2) and the host's photo tests with a fake file
server, which cover private addresses, redirects, sizes, types, and both record
homes. Claude passes files only to connectors in its directory, so a private host
gets none from Claude.

Checks on macOS after the merge: `cargo fmt --check` and `cargo clippy --workspace
--all-targets -- -D warnings` clean; `cargo test`: 1,288 passed, 0 failed, 18 ignored.

## Part B, step 9: releases and the container image

Built on `build/3.3.0-host-releases` and merged at `7a81e14`.

- Without `--config`, `ath-host` reads its settings as JSON from `ATH_HOST_SETTINGS`,
  and refuses settings given both ways. It stops cleanly on SIGTERM as well as Ctrl-C.
- Every release builds and checks `ath-host` archives for Linux x64, macOS arm64, and
  Windows x64, and a container image for linux/amd64 and linux/arm64, each built and
  checked on its own runner and joined unchanged. The image goes to
  `ghcr.io/<owner>/ath-host:<version>` and `:latest` after the registry serves the
  checked digest. `SHA256SUMS` covers every archive. Pull requests build and check the
  amd64 image.
- `host/deploy/` holds a Docker Compose example behind Caddy, and the steps to publish
  a Railway template by hand. `docs/developers/host/run-with-docker.mdx` shows the
  deploy files, and `host/tests/deploy.rs` checks that they match.
- Checked on this Mac: the archive smoke script, the arm64 image and its container
  check, joining the images, and the Compose health check. Not run here: the GitHub
  workflows, the Windows archive check, the registry push, and the Compose example
  end to end, because Docker stopped answering when the disk filled.
- Left for the maintainer: make the `ath-host` package public on GitHub after the
  first release, and publish the Railway template.

## Part B, step 10: the tools reference

- `src/mcp/pages.rs` writes `docs/developers/api/mcp/`: an overview of the kinds of
  tool, the preview, the access levels, and hosted limits, and one page for each help
  group with each tool's description, hints, access levels, and inputs. Every value
  comes from the tool list and the schemas an app reads. The pages are in the "API
  reference" tab, and `tests/generated.rs` checks them.
- A list of paths, such as `log`'s `attachment`, now says in its schema that each must
  be a full path, as a single path already did.
- "Connect an AI app" (`docs/guides/ai/connect-an-ai-app.mdx`) has a tab for an app
  on the computer, Claude, and ChatGPT, and says when the computer must be on. The two
  privacy pages say what passes through a hosted connector, and that only a hosted
  connector has accounts.
- The Claude and ChatGPT steps follow their help pages as read on 27 December 2026.
  OpenAI's pages offer a custom connector only to ChatGPT Business, Enterprise, and
  Edu, on the web; they name no personal plan and no phone app. Claude offers one on
  every plan, with one custom connector on Claude Free, on the web, the desktop, and
  the phone apps.
- Checks: `mint validate` and `mint broken-links --check-anchors --check-redirects
  --check-snippets` pass under Node.js 22 (`npx -p node@22 -p mint`). Vale 3.25.1
  (`npx @vvago/vale`) finds 0 errors in the changed pages; CI runs 3.31.0.

## Part B, step 10: the rendered docs

Every changed docs page was looked at in headless Chrome against `mint dev`, at 390
and 1,440 pixels wide, by nine helpers, each with its own group of pages.

- The first look found 172 problems on 33 pages: 4 that broke a page for a reader,
  89 that made it hard to read, and 79 smaller ones. The worst: inside the tabs of
  "Connect an AI app", a style rule meant for tab labels set every command in capital
  letters; Mintlify turns `--` in plain text into a long dash, so options such as
  `--access` and `ath --update` showed wrong; and the `init` tool's `skill` input said
  the opposite of what it does, in the text an AI app reads.
- Six helpers fixed them, each in files no other helper edited. The generators now
  write options and the values a reader types as code, and a test in each fails on a
  plain `--`. A command page's "What can go wrong" now comes last, from
  `docs/snippets/cli/what-can-go-wrong/<name>.mdx`. Tool inputs have words for a tool
  call, not for a terminal. The data category pages list each part under its level.
- A review of those fixes, with each finding checked by a second reviewer, confirmed
  27 and rejected 2. All 27 are fixed. They include two connector problems that were
  older than this pass. A preview of `pull` with a `date` saved that day at once, so
  the tool no longer takes `date`; `from` and `to` on the same day read one day, with
  a preview. The `apply` preview now runs with `--save` and without `--yes`, so it
  returns the record the save writes. `ath-host migrate` copies are in the
  `--backup` folder, which the host does not delete, and the operator page now says so.
- A second look checked 171 of the fixes on the pages: 144 were gone, and the rest
  were partly fixed or needed a change elsewhere. It found 43 new problems, 9 of them
  hard to read, mostly from one style change that made inline code a block.
  Inline code is plain inline text again. `docs/brand/ath.js` keeps a short command
  with a space or a hyphen on one line, sizes a table's first column to its names,
  and gives wrapped error messages no line numbers. Measured afterwards on 14 pages
  at 390 and 1,440 pixels: no full stop or comma split from its chip (1 to 10 a page
  before), no table past the column on a phone (3 before), and no wrapped block with
  line numbers or a hidden copy button (15 before).
- Checks on macOS after the last change: `cargo fmt --check` and `cargo clippy
  --workspace --all-targets -- -D warnings` clean; `cargo test --workspace`: 1,396
  passed, 0 failed, 18 ignored; npm typecheck clean, `npm test`: 110 passed,
  2 skipped; Vale 3.25.1: 0 errors in the 220 changed pages; `mint validate` and
  `mint broken-links --check-anchors --check-redirects --check-snippets` pass with
  mint 4.3.166, the version `ci.yml` pins. That version counts only headings as
  anchors, so glossary links go to the letter headings, as on `main`.
- Not checked: the pages in Safari or Firefox, or on a real phone.

## The link's window on Windows

The maintainer chose a visible terminal window for the link on Windows (D396, which
replaces D394). The login item starts the installed `ath.exe`; the copy
`ath-link.exe` and the code that wrote it are gone. The window's title and first line
say what it is and that closing it stops the link, and closing it ends the link with
status 0, and QuickEdit is off in it. `ath --update` stops the link on Windows before
the install, and tells a Cargo or release-archive install to close the window first. A
Windows test checks the window's first line. A review of the change, with each
finding checked a second time, confirmed 6 findings and rejected 1; all 6 are fixed. Not checked: a real Windows desktop, where the window
can be seen and closed by hand.

## Checks after merging steps 7 and 9

On macOS: `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D
warnings` clean; `cargo test`: 1,223 passed, 0 failed, 18 ignored; `ath-host` tests:
98 passed, 0 failed, 3 ignored; npm typecheck clean, `npm test`: 110 passed,
2 skipped.

## Final review

A review of the whole connector by area (security, docs, the spec, platforms, and
record integrity), with each finding checked a second time, confirmed 44 findings and
rejected 3. Fixed so far, each with a test where one could show it:

- Blocker: the local setup page and the secret and paste pages refused every form a
  real browser sends (`Origin: null` under `Referrer-Policy: no-referrer`).
- Chosen data: recordings, calculations over more than 1,000 inputs, `lookup`, a
  failed correction, data that is not an object, and retired fields leaked or erased
  what the app could not see; a hidden record and a missing one now look the same,
  and a saved time zone is location data (D393). A correction with photos needs
  `attachments_and_files` on the computer and on the host copy.
- A `log` save is refused when it differs from the preview shown for the call.
- The connector reads its settings again before each request, and ends within
  seconds when the app leaves.
- The host copy's `correct` with photos works; the photo download treats NAT64
  addresses as private; chunked bodies are refused with 411; the audit log records a
  change only when something was saved; the breach report lists operator commands.
- Docs: ChatGPT on the web only, `ath mcp link` in the record's folder, Claude
  Desktop restarted after an install, the host's call log and the link's login item
  on the privacy pages, and the routes and limits on the host pages.

- Link: sign-ins refuse metadata naming another host's resource; plain `http://`
  only to this computer's exact names; an answer over 48 MiB is refused for that
  call; a link started from `npx` with no terminal refuses before anything happens;
  an update keeps a lasting stop, and a failed update leaves the link running. On
  Windows the link runs from a copy marked as a Windows program (D394), because
  `conhost.exe --headless` closed the program at once on GitHub's Windows run.

- Section 18 tests: every tool and `preview` through rmcp's client over standard input
  (`tests/mcp_tools.rs`) and over HTTPS (`host/tests/mcp_https.rs`), and the install
  commands through the packed npm package with npm 11.21.3 and 12.2.3. They found that
  `repair` with `from_revision` could never run through the connector, because its
  preview names no database ID; the computer now adds it. `migrate` on a current
  record no longer asks for an ID.
- Questions left: a prediction saved through the connector names `ath-terminal` as
  its author, as on the terminal, where spec 12.8 may mean the AI app; and on Windows
  a global npm install is recognized only under a folder named `npm`, so a custom npm
  prefix counts as a local copy.

- The MCP Apps views (spec 12.9): `src/mcp/views.rs` and `src/mcp/views/` hold a
  workout list and a readings chart, served by `ath mcp serve` and `/mcp`. Tests check
  that every field a page reads is in the real result from the demo record, and that
  no page names an outside address or a network call. The pages were also drawn in
  headless Chrome in a 375-pixel frame that played the app, which is not committed.
  Not checked with a real Claude, ChatGPT, or VS Code.

All 44 findings of the final review are fixed, or recorded above as questions.

## The author of a prediction saved through the connector

`ath predict` takes `--agent`, as `log` and `correct` do, and the connector gives it
the AI app's name and version. A prediction saved from chat names that app as its
agent, with the model named apart (spec section 12.8); typed at a terminal, it is
still `ath-terminal`. Tests check the record and its revision, and that the
connector passes the app's name.

## A global npm install on Windows in another folder

On Windows, a global npm install outside `%APPDATA%\npm`, as nvm-windows or a
changed `prefix` setting makes it, is recognized as global by npm's `ath.cmd`
beside its `node_modules` folder. `ath --update` then updates it with npm, and
`ath mcp install` treats it as installed. A project's copy, whose `ath.cmd` is in
`node_modules\.bin`, stays a local copy. `tests/runtime_update.rs` checks both on
an invented folder. Not checked: a real nvm-windows install.

## WorkOS sign-in, and approving an app ahead

- **WorkOS (D397).** WorkOS gives every app registered by hand, and every service, a
  token whose audience is the environment's client ID, so a host set up as the guide
  said refused all of them. The host API and the host's pages now take
  `sign_in.audience` or the host's own `public_url`; the pages ask for `public_url`
  as their resource; `/mcp` is unchanged. A host with the connector refuses to start
  when `sign_in.audience` is the `/mcp` address. `ath-host check-sign-in` advises the
  change on a WorkOS issuer. The WorkOS guide and five other host pages are
  rewritten, and nothing depends on a request to WorkOS support. Not checked: a live
  WorkOS account.
- **Approving an app ahead (D398).** A main app can mark an app as a main app, or
  approve its categories, before the app first opens the record. The directory's
  step 3 records when each app first used the record, and only a main app that has
  used it counts as the owner's way in, so an unused or mistyped app cannot lock the
  owner out. Services, the host's pages app, client IDs outside `allowed_clients`,
  and malformed IDs are refused, and a record lists at most 20 apps that never used
  it. The app list gains an optional `used` field; the iPhone and Android libraries
  do not read it yet.
- A body sent in chunks is now read to its end, up to 64 KiB for 2 seconds, before
  the host refuses it, so the client reads the refusal instead of finding the
  connection reset.
- Each fix was built, reviewed, and the review's findings checked a second time:
  6 confirmed for WorkOS and 8 for approving ahead, all fixed.

## Review fixes, batch 1: access and app setup

- **A removed app got full access: fixed (D399).** `ath mcp remove` now marks every
  app whose settings it clears or whose entry it takes out, not only apps set up by
  hand. A connector that still runs refuses the app on its next request, and a failed
  reinstall keeps the mark. Tests:
  `a_removed_app_ath_knows_is_refused_by_a_connector_that_keeps_running`,
  `a_failed_reinstall_of_a_removed_app_leaves_it_refused`,
  `remove_with_no_names_covers_apps_ath_knows_and_apps_set_up_by_hand`.
- **A failed Claude Code reinstall printed saved values: fixed (D400).** The failed
  command is shown as `claude mcp add-json -s user ath <entry>`, and each value of 4
  or more characters from the entry is shown as `<hidden>` in what `claude` printed.
  Tests: `a_failed_claude_code_reinstall_never_prints_the_entrys_values`,
  `mcp::apps::tests::a_message_never_holds_an_entrys_values`.
- **A failed reinstall took out a working Claude Code entry: fixed (D400).** `ath`
  reads the whole old entry first, and adds it back when the new one cannot be added.
  This replaces what the step 6 review below records: "a failed Claude Code re-add
  says the old entry was taken out". When the old entry cannot be put back either,
  the message names only its keys that held something. Tests:
  `a_failed_claude_code_reinstall_puts_the_old_entry_back`,
  `a_lost_claude_code_entry_names_only_keys_that_held_something`.
- **Two setup screens left out deleting: fixed.** The terminal question, the install
  page, the `--changes` help, and four docs pages now say "add, change, and delete".
  The docs also say that a deleted record keeps every version of it. Test:
  `both_local_setup_screens_say_that_changes_include_deleting`.
- **Another program's entry was shown with its arguments: fixed (D400).** It is now
  shown by its program alone, at the terminal, on the install page, in the `left`
  outcome, and in `ath mcp status --json`. Test:
  `another_programs_entry_is_shown_without_its_arguments`.
- **Values on Claude Code's command line: kept (D400).** An entry with the athlete's
  own keys still goes to `claude mcp add-json` as one argument, because Claude Code
  offers no other official way. The spec now says so. No test, because the values are
  on the command line only while `claude` runs.
- **The developer guide said the connector reads its settings when it starts: fixed.**
  `docs/developers/ai/add-ath-to-an-mcp-client.mdx` now says it reads them again
  before each request.
- **A second `ath mcp remove <name>` was refused: fixed (D399).** For a name on the
  removed list with no settings, it now says the settings were cleared before, and
  exits 0. Test: the last part of
  `remove_with_no_names_covers_apps_ath_knows_and_apps_set_up_by_hand`.
- **Review of these fixes: 4 findings, all fixed.** The two new test helpers that only
  Unix tests call are marked Unix-only, so clippy passes on Windows. The lost-entry
  message leaves out empty keys, such as the empty `env` that `claude mcp add` writes.
  Two sentences in the developer guide name the record file and the command to run.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,396 passed, 0 failed, 18 ignored; the npm typecheck
  and tests: 110 passed, 2 skipped; Vale and Mintlify found nothing on the 5 changed
  docs pages. The Windows change to the test helpers is checked by CI only.

## Review fixes, batch 2: deleting and downloading hosted records

- **The page said "Nothing was changed" after a deletion, and a fault between files
  and rows left a record nobody could finish: fixed (D401).** The host saves a
  deletion request in the new `deletion_requests` table before it deletes anything,
  and marks each step. A deletion that stops partway is finished when the host
  starts, or with "Finish deleting" on the account page, and its page lists what was
  deleted and what is not finished. A withdrawal whose copy cannot be reached now
  says the approval is withdrawn. Tests:
  `a_fault_on_one_record_says_what_was_deleted_and_deleting_again_finishes`,
  `a_deletion_stopped_between_files_and_rows_is_finished_on_the_page_or_by_a_restart`,
  `directory_step_2_becomes_step_3`,
  `a_withdrawal_that_cannot_reach_the_copy_says_the_approval_is_withdrawn`.
- **`ath-host restore` could bring back a record whose deletion stopped partway:
  fixed (D401).** It now refuses a copy with an unfinished deletion. Test:
  `a_deletion_stopped_between_files_and_rows_is_finished_on_the_page_or_by_a_restart`.
- **Deleting the account wrote no deletion record for moved-away and arriving copies:
  fixed (D401).** Each copy, in any state, gets its own request and deletion record.
  Test: `deleting_the_account_keeps_a_deletion_record_for_every_copy`.
- **Photos and temporary copies could survive a deletion: fixed (D401).** The photo
  list has no limit, a list that cannot be read stops the deletion before the
  database, and the photos go before the database. Tests:
  `a_photo_list_that_cannot_be_read_stops_the_deletion_before_the_database`,
  `the_photo_list_has_no_limit`, `a_restart_clears_account_downloads_and_merges`.
- **A libSQL deletion read the photo list without the record's lock: fixed (D401).**
  The lock is held from the photo list to the end of the database step. No test,
  because the timing cannot be forced.
- **A copy's photo uploads and staged writes stayed after its deletion: fixed
  (D401).** Test: `deleting_a_copy_removes_its_uploads_and_staged_writes`.
- **Start-up cleanup left account downloads and merges in the staging folder: fixed
  (D401).** Test: `a_restart_clears_account_downloads_and_merges`.
- **A libSQL write whose commit failed left its new photos in the bucket: fixed
  (D401).** The host removes each such photo whose record is not on the server. Test:
  `a_failed_commit_leaves_no_photo_in_the_bucket`.
- **"Download everything" could leave records out: fixed (D402).** The download holds
  every copy the host can read, in any state, two copies with one database ID too. A
  copy it cannot read is named in `directory.json` with a plain reason, and
  `INCOMPLETE.txt` says so. The delete form names a copy by its athlete ID. Tests:
  `two_copies_of_one_record_are_both_downloaded_and_deleted_one_at_a_time`,
  `a_copy_that_cannot_be_read_is_named_in_the_download_beside_the_rest`,
  `the_account_page_says_when_it_cannot_list_the_records`.
- **`directory.json` left out many of the host's rows about the person: fixed
  (D402).** It now holds them under `rows`, without code hashes, session keys, or form
  tokens. Test: `a_copy_that_cannot_be_read_is_named_in_the_download_beside_the_rest`.
- **One copy that failed to pack made the whole download fail: fixed (D402).** The
  copy is named with a reason, and the rest is downloaded. Test:
  `a_copy_that_cannot_be_read_is_named_in_the_download_beside_the_rest`.
- **Review of these fixes: 7 findings, 6 fixed and 1 partly fixed.**
  - With libSQL storage, a copy whose database was never made could not be deleted,
    nor its account: fixed (D401). A 404 from Turso's Platform API or the libSQL
    admin address, or a database with no record tables, means there is no photo
    list. Tests: `a_copy_whose_creation_stopped_is_deleted_with_libsql_storage`,
    `the_admin_address_says_whether_a_database_is_there`.
  - `ath-host backup` and `ath-host migrate` read a copy whose deletion was
    unfinished: partly fixed (D401). Both leave it out when they run for every
    athlete. `ath-host migrate --athlete` still migrates such a copy, and neither
    command says what it left out. Test:
    `a_backup_leaves_out_a_copy_whose_deletion_is_unfinished`.
  - A copy being deleted lost its database ID, so a record on a linked computer got a
    second deletion record: fixed (D401). Test:
    `a_copy_and_its_linked_computer_leave_one_deletion_record`.
  - The host did not serve until every unfinished deletion was tried again: fixed
    (D401). It now finishes them in a task while it serves. Test:
    `a_deletion_that_waits_for_the_bucket_does_not_keep_the_host_from_starting`.
  - After deleting a copy it could not read, the page said the approvals and links
    were gone: fixed (D402). The page now says they stay. Test:
    `a_copy_that_cannot_be_read_is_named_in_the_download_beside_the_rest`.
  - A read or write that waited for the record's lock could reach the record after
    its deletion: fixed (D401). Test:
    `a_read_or_write_that_waited_for_a_deletion_is_refused`.
  - Old deletion functions that skip the request were still public: fixed. They are
    removed. No test, because no rule changed.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,414 passed, 0 failed, 18 ignored; the npm typecheck
  and tests: 110 passed, 2 skipped; Vale found no errors on the 3 changed docs
  pages, and Mintlify found no build errors or broken links.

## Review fixes, batch 3: the wrong record or the wrong scope

- **A permanent erasure could delete more than the athlete approved: fixed (D403).**
  The form says how many records and files go, and the typed ID holds only for that
  list. The connector compares the list after the athlete answers, on both MCP
  protocols, and passes the list's code to `ath erase` as `--expect-erasure`. The
  command makes its list again and erases only when the code matches, inside its
  transaction. A linked computer that gets a typed ID without the code refuses the
  call. Tests:
  `an_erasure_stops_when_what_it_removes_changes_while_the_form_is_open`,
  `on_mcp_2026_07_28_an_erasure_stops_when_what_it_removes_changes_between_the_two_calls`,
  `the_form_names_how_many_records_and_files_go`,
  `erase_with_the_list_the_athlete_confirmed_erases_only_that_list`,
  `a_linked_computer_erases_only_the_list_the_athlete_confirmed`,
  `a_hosted_erase_reaches_the_computer_with_the_list_the_athlete_confirmed`,
  `mcp::run::tests::a_typed_id_without_the_confirmed_list_is_refused`,
  `mcp::confirm::tests::the_form_reads_its_list_from_the_preview_and_names_the_counts`,
  `store::fingerprint::tests::the_order_does_not_matter_and_every_part_does`.
- **`repair --from-revision` could rebuild more records than the athlete confirmed:
  fixed (D403).** The form says how many records it rebuilds. `ath repair` takes
  `--expect-revision-align`, compares the list before it makes a backup, and repairs
  only that list at that database revision. Tests:
  `a_repair_from_the_saved_versions_stops_when_its_list_changes_on_either_protocol`,
  `repair_with_the_list_the_athlete_confirmed_rebuilds_only_that_list`.
- **A hosted save could reach a record its preview did not run on: fixed (D404).**
  The host remembers, for an hour, which record answered each preview, for every
  saving tool. A save of that call that would reach another database ID saves
  nothing. The preview a form makes before an erase, a migration, or a repair is
  refused the same way, before the form. Tests:
  `a_save_goes_only_to_the_record_its_preview_showed`,
  `an_erase_previewed_on_another_record_is_refused_before_its_form`,
  `a_save_may_move_between_the_computer_and_the_copy_of_one_record`,
  `a_preview_is_found_by_the_person_the_app_the_tool_and_the_inputs_in_any_order`,
  `each_person_keeps_their_newest_previews_and_a_save_forgets_its_own`.
- **A hosted `log` save that moved between the computer and the copy skipped the
  plan check: fixed (D404).** A `log` save that reaches another home of the same
  record is compared with the plan the athlete saw, in both directions. The copy
  compares its own plan. A computer is first asked for a preview of the same call.
  Tests: `a_save_that_moves_to_the_other_home_is_compared_with_the_preview_shown`,
  `a_shown_plan_matches_the_same_plan_with_new_ids_and_entry_time`.
- **An app could change parts of a record it could only read: fixed (D405).** An app
  must read the category of each part it adds, changes, or removes, and hold
  `change` on it. This covers fields, supplied fields, summaries, free text, and
  named time zones. A new value must come back whole through the read filter. Tests:
  `an_apps_change_keeps_the_parts_it_cannot_read`,
  `an_apps_change_needs_change_access_to_each_part_it_adds_changes_or_removes`,
  `an_apps_change_keeps_hidden_supplied_fields_and_summaries`,
  `an_apps_change_to_a_summary_needs_change_access_to_its_category`,
  `an_apps_change_cannot_save_a_part_the_app_could_not_read_back`,
  `a_change_that_moves_a_record_to_another_category_needs_both`.
- **A private meal description blocked an app's corrections on a host: fixed
  (D405).** The host now puts back the parts the app cannot read before it decodes
  the record, as `ath mcp` does. Test:
  `an_apps_correction_keeps_a_required_part_it_cannot_read`.
- **Reordering laps could move hidden readings to the wrong lap: fixed (D405).** A
  lap that holds a hidden summary is matched by its times, or by a label no other lap
  has. A lap that cannot be told apart must stay where it was, or the change is
  refused. Tests: `an_apps_change_keeps_each_laps_hidden_summaries_with_that_lap`,
  `an_apps_change_keeps_each_laps_hidden_summaries_in_place`.
- **An app's add was checked only on the record's own category: fixed (D405).** Each
  part with its own category needs `add` on that category, such as `location` for a
  workout's route. Tests: `an_apps_add_needs_add_access_to_each_part_it_holds`,
  `an_apps_add_needs_add_access_to_each_parts_category`,
  `mcp::access::tests::a_planned_record_needs_the_category_of_each_part`.
- **Review of these fixes: 9 findings, all fixed.**
  - The connector compared the erase and repair lists but did not pass the code to
    the command, and a linked computer erased a call without it: fixed (D403). Tests:
    `a_linked_computer_erases_only_the_list_the_athlete_confirmed`,
    `a_hosted_erase_reaches_the_computer_with_the_list_the_athlete_confirmed`.
  - `expect_erasure` and `expect_revision_align` were offered to apps as tool inputs:
    fixed (D403). Test:
    `an_app_sees_one_tool_for_each_command_with_titles_hints_and_schemas`.
  - The help, the change list, and the code notes said the connector passed the code
    before it did: fixed. No test, because only text changed.
  - The new refusals were missing from the docs: fixed. The `erase` and `repair`
    pages name each refusal, and the MCP page says the form names the counts.
  - Two computers with the same database ID counted as one home, so a `log` save
    moved between them was not compared: fixed (D404). Tests:
    `a_log_save_on_another_link_of_the_record_is_compared_with_the_preview_shown`,
    `the_copy_is_one_home_and_a_computer_is_not_the_copy`.
  - A `log` save that stayed on the copy lost its check after 100 other previews on
    the host: fixed (D404). Test:
    `a_log_save_on_the_copy_is_compared_after_many_other_previews_on_the_host`.
  - The proposed spec text promised more than the code does: fixed. No test, because
    only text changed.
  - Laps reordered with every time removed or shifted kept their readings by place:
    fixed (D405). Test:
    `an_apps_change_keeps_each_laps_hidden_summaries_with_that_lap`.
  - A misspelled field in an app's correction got `403 permission_denied`: fixed
    (D405). It now gets `400 invalid` in the decoder's words. Tests:
    `an_apps_correction_with_a_misspelled_field_is_invalid`,
    `an_apps_change_with_data_of_the_wrong_shape_is_refused_in_the_decoders_words`.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,446 passed, 0 failed, 18 ignored; the npm typecheck
  and tests: 110 passed, 2 skipped; Vale found no errors on the 8 changed docs
  pages, and Mintlify found no build errors or broken links.

## Review fixes, batch 4: scheduling, links, and the gaps from batch 3

- **Chat said "Done" for `ath sync on`, but nothing was scheduled: fixed (D406).**
  `ath sync on --json --yes` now adds the entry and prints only JSON, and `--json`
  alone still only previews. Tests:
  `json_alone_previews_the_entry_and_json_with_yes_adds_it`,
  `a_chat_save_switches_scheduled_pulls_on`,
  `chat_previews_the_entry_then_adds_it_once`,
  `without_json_a_script_still_reads_what_the_entry_does_first`,
  `chat_saves_a_calculation_and_says_done`.
- **The connector said "Done" for every save that exited with status 0: fixed
  (D406).** A save whose result says `write_confirmed` or `sync_on` is false now
  says "Nothing was saved", and one that says `already_on` says "Nothing changed".
  Tests: `a_save_says_done_only_when_its_result_says_it_saved`,
  `chat_previews_the_entry_then_adds_it_once`.
- **The `sync on` preview did not show the entry it adds: fixed (D406).** It now
  names the database, how often it runs, the scheduler, and the command. Tests:
  `chat_previews_the_entry_then_adds_it_once`,
  `json_alone_previews_the_entry_and_json_with_yes_adds_it`.
- **A chat `migrate` on a current record, or a `repair` with nothing to repair,
  said "Done": fixed (D406).** The summary reads the preview at the start of their
  output, so they say "Nothing was saved". Tests:
  `a_chat_save_that_changes_nothing_never_says_done`,
  `a_save_says_done_only_when_its_result_says_it_saved`.
- **The `sync on` and option notes on the command pages were out of date: fixed.**
  They say that `--json --yes` writes for `ath pull`, `ath sync on`, and `ath apply
  --save`. No test, because only text changed.
- **Unlinking an old laptop disconnected the new one: fixed (D407).** Each `ath mcp
  link` saves a new link identity, and `ath mcp unlink` sends a goodbye that never
  ends another computer's link. Tests:
  `unlinking_the_old_computer_leaves_the_new_one_linked`,
  `a_computer_without_an_identity_never_takes_or_ends_another_link`,
  `unlink_makes_no_connection_after_another_computer_took_the_link`,
  `unlink_tells_the_host_to_forget_the_computer_and_removes_everything`,
  `every_close_reason_fits_in_a_close_frame`, `a_hello_without_an_identity_is_read`,
  `messages_round_trip_as_tagged_json`.
- **An old laptop that was off when a new one linked took the link back when it
  woke: fixed (D407).** Its hello is refused with code 4003. Test:
  `an_old_computer_that_wakes_does_not_take_the_link_back`.
- **An old laptop that slept through the new one's link and unlink linked again by
  itself: fixed (D407).** Only `ath mcp link` makes a link row now, and a `--run`
  hello that finds no row is refused with code 4002. Test:
  `an_old_computer_that_slept_through_the_new_one_s_unlink_stays_unlinked`.
- **`ath mcp unlink` said the host had no link to forget, after the stopping link
  process had just forgotten it: fixed (D407).** The answer now says what the host
  holds now. Test:
  `a_goodbye_after_the_link_process_ended_its_link_says_what_the_host_holds_now`.
- **Running `ath mcp link` again could break the working link when a later step
  failed: fixed (D407).** The new identity is saved in the earlier link as soon as
  the host welcomes the check. Test:
  `a_link_again_that_fails_after_the_check_keeps_the_identity_the_host_saved`.
- **`ath mcp unlink` said the host could not be told when the host had unlinked the
  computer already: fixed (D407).** Test:
  `unlink_of_a_computer_the_host_unlinked_already_says_so`.
- **A deleted record's computer link could come back: fixed (D408).** The deletion
  keeps the link row and marks it unlinked, so a computer that wakes is refused with
  code 4001 until the athlete chooses "Allow again". Test:
  `a_computer_whose_record_was_deleted_stays_unlinked_until_the_athlete_allows_it`.
- **A computer could bring back a deleted account: fixed (D408).** The link route
  no longer makes the person again, and refuses each hello with code 4002 until the
  person signs in to the host again. Test:
  `a_computer_does_not_bring_back_a_deleted_account`.
- **An unlinked computer still admitted its person on an invitation-only host:
  fixed (D408).** Test: `an_unlinked_computer_alone_does_not_admit_its_person`.
- **After a record deletion, the computer was told it was unlinked on the account
  page: fixed (D408).** The reason now says the record was deleted. Tests:
  `a_computer_whose_record_was_deleted_stays_unlinked_until_the_athlete_allows_it`,
  `the_host_close_codes_that_stop_the_link_say_what_to_do`.
- **The docs said that only a sign-in on the account page brings back a deleted
  account: fixed in the text (D408).** They now say any sign-in to the host does,
  as the code works. No test, because only text changed.
- **The operator duties page said a deletion removes the record's computer links:
  fixed.** It now says the link stays, marked unlinked. No test, because only text
  changed.
- **A save whose inputs came in another order than its preview's was not checked:
  fixed (D409).** Tests:
  `a_log_save_with_its_inputs_in_another_order_is_compared_with_its_preview`,
  `a_preview_is_found_by_its_inputs_in_any_order_until_it_is_forgotten`,
  `a_grade_on_the_copy_saves_only_what_its_preview_showed`.
- **A `grade` save planned again and was not compared with its preview: fixed
  (D409).** Tests: `a_grade_on_the_copy_saves_only_what_its_preview_showed`,
  `a_grade_saves_only_what_its_preview_showed`,
  `a_grade_plan_without_its_new_ids_and_time`.
- **An app's add did not check the level each category allows: fixed (D409).** A
  route needs `add` on `location` at the detail level. Test:
  `an_apps_add_needs_the_level_of_each_part`, on the core and on the host.
- **An app's delete was checked only on the record's own category: fixed (D409).**
  The app must read each part with its own category and hold `delete` on it. Tests:
  `an_apps_delete_needs_each_part_it_takes`,
  `a_delete_with_chosen_data_needs_each_part_it_takes`.
- **An app's add could link to a record it cannot see: fixed (D409).** Test:
  `an_apps_add_links_only_to_records_it_can_see`, on the core and on the host.
- **An app could change or delete a record it cannot see on a host: fixed (D409).**
  It gets the answer a missing record gets, whatever data it sends. Test:
  `an_app_changes_and_deletes_only_records_it_can_see`.
- **Laps that lost their times and labels together kept hidden readings by place:
  fixed (D409).** Such a lap is refused with the reason. Test:
  `laps_that_lost_their_times_and_labels_together_are_refused`.
- **The sharing pages, the host API descriptions, and comments in the host's
  preview memory described the write rules from before this batch: fixed.** No
  test, because only text changed.
- **A chat import of a package with fields it cannot read still says "Done": open.**
  `ath import` writes nothing and reports nothing in that case. The fix is one
  report call in `src/cli/commands/package.rs` and a test, and it waits for the
  maintainer.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,480 passed, 0 failed, 18 ignored; the npm typecheck
  and tests: 110 passed, 2 skipped; Vale found no errors on the 9 changed docs
  pages, and Mintlify found no build errors or broken links.

## Review fixes, batch 5: backups, operators, and the gaps from batches 2 and 4

- **The backup cleanup could delete files it did not make (#17): fixed (D410).** It
  follows no link, enters only real `ath_…` folders, and deletes only files named
  exactly as a backup names them. Tests:
  `backup_cleanup_deletes_only_the_backups_it_made`,
  `only_names_in_the_exact_form_are_backups`.
- **One failed backup stopped the other backups and the cleanup (#14): fixed
  (D410).** Each athlete goes on, each failure is named, and the command then exits
  with status 1. Test: `one_failed_backup_does_not_stop_the_others`.
- **A run with `--athlete` deleted the last good backup of another athlete whose
  backups failed: fixed (D410).** The cleanup keeps the newest backup of each record
  on the host. Test: `a_named_backup_keeps_the_newest_backup_of_every_other_record`.
- **One folder the cleanup could not clean stopped it for every folder after it:
  fixed (D410).** It names each folder or file it could not clean, cleans the rest,
  and exits with status 1. Test:
  `a_folder_the_cleanup_cannot_clean_does_not_stop_the_others`.
- **A backup that read the record and then failed was not in the audit log: fixed
  (D410).** It is logged as `backup-failed`. Test:
  `a_backup_that_read_a_record_and_failed_is_in_the_audit_log`.
- **Half-written `.zip.partial` files, and the directory copies the guide saves in
  the backups folder, never expired: fixed (D410).** Tests:
  `a_backup_that_cannot_be_kept_leaves_no_partial_file`,
  `half_written_backups_and_old_directory_copies_go`.
- **`ath-host backup` and `ath-host migrate` did not say which copies they left out
  (open from batch 2): fixed (D410).** Each prints `skipped` with the reason, and
  `--athlete` refuses such a copy. Test:
  `backup_and_migrate_name_the_copies_they_leave_out`.
- **With libSQL storage, a record at an older SQL step whose deletion was open
  could never be deleted: fixed (D410).** The deletion now reads the photo names
  from the server database with a plain query, so it builds no working copy.
  Tests: `remote_mode_deletes_a_record_at_an_older_step`, and
  `a_photo_list_that_cannot_be_read_stops_the_deletion_before_the_database`, which
  now breaks the list on the server database.
- **A libSQL backup kept copies of records, deleted ones too, in its data folder
  (#18): fixed (D411).** It removes each record's working copy after its backup,
  clears the folder when it starts and before it ends, and refuses a folder a
  running host uses. Test:
  `a_libsql_backup_leaves_no_copy_of_a_record_in_its_data_folder`.
- **A backup that stopped partway left an unpacked record in `staging/verify/` or
  `staging/exports/`: fixed (D411).** Each backup makes its package and trial
  restore in its own folder in `staging/verify/`, and one backup at a time uses a
  data folder. Tests:
  `a_folder_backup_runs_beside_the_host_and_clears_old_trial_restores`,
  `a_folder_backup_unpacks_packages_only_in_its_own_folder`.
- **An existing Docker setup stopped on upgrade (#23): fixed (D412).** With
  neither `--config` nor `ATH_HOST_SETTINGS`, the host reads `/config/ath-host.json`
  if it is there, and says so in its log. This changes the rule of Part B, step 9,
  where the settings came only from `ATH_HOST_SETTINGS` without `--config`. Tests:
  `without_named_settings_the_container_file_is_read`,
  `without_any_settings_there_is_nothing_to_choose`,
  `named_settings_win_and_the_container_file_is_not_read`,
  `settings_in_both_named_places_are_refused`,
  `the_image_reads_the_settings_where_the_example_mounts_them`,
  `the_install_guide_shows_the_usage_the_host_prints`. The container check in
  `tools/container-smoke.sh` now saves the log before it searches it.
- **A coach's reads left the breach report when the coach or the record was deleted
  (#24): fixed (D413).** The read counts stay, and the report marks a deleted
  reader as `(account deleted)`. Test:
  `reads_stay_in_the_breach_report_after_the_reader_or_the_record_is_deleted`.
- **The account download left out the kept reads of a deleted record: fixed
  (D413).** It lists them, marked `record_deleted`. Test:
  `the_download_keeps_the_reads_of_a_deleted_record`.
- **The ready check could fail when two ran at once, and with libSQL storage it did
  not check the working folder (#27): fixed.** Each check writes its own file where
  the host keeps records. Tests:
  `many_ready_checks_at_once_all_pass_and_leave_no_files`,
  `with_remote_storage_the_ready_check_writes_where_the_working_copies_go`,
  `each_check_writes_a_file_of_its_own`.
- **The sign-in check gave an all-clear without the sign-in and token addresses
  (#26): fixed.** Both must be whole `https` addresses, and the last line says a
  real sign-in is the final test. Test: `check_sign_in_needs_both_sign_in_addresses`.
- **Any sign-in brought back a deleted account (open from batch 4): fixed (D414).**
  A chat app, a host API app, and a computer are refused until the person signs in
  on the host's own pages. One statement checks and makes the person, also for a
  computer's link. Tests: `only_the_host_s_own_pages_bring_back_a_deleted_account`,
  `a_computer_does_not_bring_back_a_deleted_account`.
- **A chat import that wrote nothing said "Done" (open from batch 4): fixed
  (D415).** Test: `a_chat_import_that_writes_nothing_says_nothing_was_saved`.
- **An app's add was not checked against its data window (open from batch 4):
  fixed (D415).** Tests: `an_apps_add_stays_in_its_data_window`,
  `an_apps_add_and_change_stay_in_its_data_window`.
- **An app's change could move a record out of its data window, take a part it
  reads out of view, or bring a hidden part into view: fixed (D415).** Tests:
  `an_apps_change_keeps_the_record_in_its_data_window`,
  `an_apps_add_and_change_stay_in_its_data_window`.
- **A saved calculation was checked against the `training_load` window only, not
  its inputs' windows: fixed (D415).** Tests:
  `a_saved_calculation_stays_in_its_inputs_windows`,
  `an_apps_saved_calculation_stays_in_its_inputs_window`.
- **A chat `apply` save was not compared with its preview (open from batch 4):
  fixed (D415).** Tests:
  `a_chat_apply_saves_only_the_calculation_its_preview_showed`,
  `an_apply_plan_without_its_time`.
- **The host pages, the sharing guides, the host API descriptions, the JavaScript
  client's notes, and the comments described the rules from before this batch:
  fixed.** No test, because only text changed.
- **Not run here:** `tools/container-smoke.sh` and the Docker Compose commands in
  the upgrade guide, because this machine cannot reach Docker. They wait for a real
  container run.
- **Open:** a copy that moved away is still left out of a backup with no `skipped`
  line, because no directory query returns such copies. The guide already says
  moved-away records are not backed up.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,514 passed, 0 failed, 18 ignored; the npm typecheck
  and tests: 110 passed, 2 skipped; Vale found no errors on the 13 changed docs
  pages, and Mintlify found no build errors or broken links.

## Review fixes, batch 6: smaller corrections

- **A link or a deletion made through an AI app named the athlete (#9): fixed
  (D416).** `ath link` and `ath delete` take `--agent`, and the connector gives
  both the app's name, on the computer and on a copy on the host. This replaces the
  step 3 note that `link` and `delete` name the athlete. Tests:
  `a_link_and_a_deletion_from_an_app_name_the_app`,
  `a_link_and_a_deletion_on_the_copy_name_the_app`,
  `a_link_and_a_deletion_name_the_app`.
- **The workout list could say "No workouts" when the record held one (#10): fixed
  (D417).** `ath records list --json` ends with `more`, and the view says "No
  workouts" only when the answer holds no records and `more` is false. Tests:
  `the_list_says_whether_more_records_exist_past_the_limit`,
  `a_hundred_readings_before_a_workout_do_not_read_as_no_workouts`,
  `the_workout_view_says_no_workouts_only_for_a_complete_empty_answer`,
  `the_list_tool_says_how_to_find_workouts_and_the_newest_records`,
  `a_limit_too_large_for_any_list_is_refused`.
- **The list always started from the first saved records, so a chat could not reach
  the most recent ones: fixed (D417).** `--newest`, the `newest` input, lists the
  most recently saved records first. The order is by when each record was added,
  and the tool tells the app to compare `start_at` before it names the latest
  workout. Tests: `newest_starts_the_list_from_the_newest_records`,
  `newest_is_the_order_of_saving_not_of_the_workouts`,
  `a_page_starts_from_either_end_and_counts_only_what_it_keeps`,
  `with_chosen_data_the_newest_records_are_the_newest_the_app_may_see`.
- **With chosen data, hidden records used up the list's limit: fixed (D417).** The
  connector lists only records the app may see, up to the limit, and `more` counts
  only those. Its numbers are written as with full access. Tests:
  `with_chosen_data_hidden_records_take_no_room_in_a_list`,
  `with_chosen_data_a_list_writes_numbers_as_full_access_does`.
- **A repeated save on a host copy showed the current record beside the first
  save's revision (#15): fixed.** It shows each record as the first save wrote it,
  says whether it is deleted now, and names each changed record in
  `repeat.changed_since`. With chosen data, it leaves out and never names a record
  the app may not see now. This follows spec sections 13.1 and 15.3, so it needs no
  new decision. Tests:
  `a_repeat_after_a_correction_shows_the_first_version_and_names_the_newer_one`,
  `a_repeat_of_a_correction_with_chosen_data_hides_what_the_app_cannot_read`,
  `a_repeat_after_the_access_narrows_names_no_hidden_record`,
  `a_repeat_after_a_deletion_shows_the_record_as_deleted`,
  `a_repeat_with_chosen_data_leaves_out_a_record_deleted_since`,
  `a_repeat_names_no_record_a_correction_moved_out_of_the_shared_categories`.
- **The terminal command for an app without forms failed with "too many arguments"
  (#16): fixed (D418).** The connector builds it from the command's words, with
  `--file` before the record ID. Tests:
  `the_printed_erase_command_runs_in_a_terminal_and_asks_for_the_id`,
  `the_terminal_command_parses_as_the_command_it_names`.
- **Summary lines and the terminal command quoted words wrongly, and a preview's
  summary dropped the words " --json" from an entry: fixed (D418).** One quoting
  rule serves both. It escapes a quote inside a word, and on Windows it doubles
  each of the five characters PowerShell reads as a single quote. Tests:
  `a_preview_summary_keeps_the_words_of_each_input`,
  `a_word_is_quoted_as_the_athletes_shell_reads_it`,
  `a_word_is_quoted_as_powershell_reads_it`,
  `a_word_is_quoted_as_the_shell_on_macos_and_linux_reads_it`.
- **The JavaScript, iPhone, and Android host clients did not read the hosted
  connector, and the phone libraries did not read `used` (#25): fixed (D419).** This
  replaces the note in the WorkOS entry that the iPhone and Android libraries do not
  read `used`. Tests: `reads the hosted connector from a host that runs one, and
  none from a host that does not` and `lists an app approved ahead as not used until
  it opens the record` (JavaScript); `HostReplyTests`, built and run alone against
  the real Swift types; `anAppApprovedAheadIsNotUsedUntilItOpensTheRecord` (Swift
  and Kotlin) and `capabilitiesReadTheConnectorOnlyWhenTheHostRunsOne` (Kotlin),
  which run in the release check.
- **The install guide's download name matched both the `ath-` and the `ath-host-`
  file (#28): fixed.** Each tab names the whole download, and the guide says what
  the `ath-host-` files are. Tests: `the_install_guide_names_each_download_in_full`,
  `release_names_in_the_docs_name_the_current_version`,
  `release_names_are_found_with_their_version_and_system`.
- **`ath --update` told a copy from a release archive to download "the newest
  archive" for its system, which also matched the `ath-host-` file: fixed.** It
  names `ath-<version>-<system>` and says not to take the `ath-host-` file, and
  "Keep ath up to date" quotes the new message. Tests:
  `pages_name_a_release_system_only_inside_a_download_name`,
  `a_release_system_counts_only_inside_a_download_name`,
  `a_release_archive_gets_download_instructions_and_is_not_mistaken_for_npm`.
- **The guides promised a preview and a confirmation before every save: fixed
  (D420).** "Connect an AI app", "Ways to add your data", and "Pull new data" now
  say when a save asks and when it does not. No program changes. No test, because
  only text changed.
- **"Move to a new computer" had no step for AI apps: fixed.** It lists
  `ath mcp install` and `ath mcp link`, and says to run `ath mcp unlink` on the old
  computer. No test, because only text changed.
- **The spec's header named the decisions as D370–D385: fixed.** It now names
  D370–D420.
- **Not run here:** the Swift host tests that need the phone test host, and the
  Kotlin tests, because this machine has no Java, Kotlin, or Android SDK. They run
  in the release check.
- **Open:** no test covers a repeated `grade` whose grade or link the app may no
  longer see. Through a linked computer, the terminal command is quoted with the
  host's rule, so a Windows computer linked to a host on Linux gets macOS and Linux
  quoting. A hosted command has no `--file`, and record IDs need no quotes, so
  nothing is quoted there today.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,545 passed, 0 failed, 18 ignored; the npm typecheck
  and tests: 112 passed, 2 skipped; Vale found no errors on the 15 changed docs
  pages, and Mintlify found no build errors or broken links.

## Review fixes, final round: what the final check found

A final check read every batch's fixes against their tests and looked for problems
between batches. These are its findings.

- **A deletion that stopped partway left the record's chat app approvals and
  computer link working (batch 2): fixed (D421).** Before it deletes any part of the
  record, the host now unlinks the computer and withdraws the approvals and
  consents. Test:
  `a_deletion_that_stops_partway_has_withdrawn_the_approvals_and_unlinked_the_computer`.
- **Sending the delete form again with only `record` did not finish a copy deletion
  that stopped (batch 2): fixed (D421).** When two unfinished copy deletions name the
  record, the host deletes nothing more and answers `400` "Choose a deletion to
  finish". Test: `the_form_with_only_the_record_finishes_a_copy_deletion_that_stopped`.
- **With libSQL storage, a photo fetched during a deletion could be written after it
  (batch 2): fixed (D421).** The host still fetches photos without the record's lock.
  It writes each one with the lock, and only while the record is not being deleted.
  Test: `a_photo_fetched_while_the_record_is_deleted_is_not_written`.
- **No deletion test used more photos than the old limit (batch 2 gap): test added.
  The code was already right.** Test:
  `deleting_a_record_with_more_photos_than_the_old_limit_leaves_none_in_the_bucket`,
  with 10,001 photos. It takes about 3 seconds alone and over 60 seconds beside the
  other host tests.
- **No test deleted the last of two copies that share a database ID (across
  batches): test added. The code was already right.** The test
  `two_copies_of_one_record_are_both_downloaded_and_deleted_one_at_a_time` now links
  a computer. It checks that the link stays after the first deletion, and that the
  link is marked unlinked and the approvals and consents are gone after the second.
- **The backup cleanup could delete every copy of the directory (batch 5): fixed
  (D421).** The newest `host-<time>.sqlite` stays past `backup_retention_days`, and
  `ath-host backup` prints it as `kept`. The backup guide and the operator duties
  page say that, until a newer copy is saved, it still holds the entries of accounts
  deleted since it was made. Test:
  `the_newest_directory_copy_stays_past_the_retention_setting`.
- **With libSQL storage, a backup that built the working copy and then failed logged
  no data category (batch 5): fixed (D421).** A failure after the working copy is
  built names every category. A failure while it is built names none. Test:
  `a_libsql_backup_leaves_no_copy_of_a_record_in_its_data_folder`, extended with a
  missing photo and a package folder that cannot be made.
- **With folder storage, a host start during a backup removed that backup's trial
  restores (across batches): fixed (D421).** The host leaves `staging/verify/` while
  a backup holds `.ath-host-backup.lock`. When the host takes the lock itself, it
  holds it until the staging folders are clear. Test:
  `a_restart_during_a_backup_leaves_its_trial_restores`.
- **The operator duties page read as if no chat app could reach the record on the
  athlete's computer after a deletion: fixed.** It now says this of chat apps that
  connect through the host, and says that apps set up on the computer with
  `ath mcp install` still read the record there. No test, because only text
  changed.
- **`ath mcp remove` said "left alone" for an app whose settings it had cleared
  (batch 1): fixed.** When the app's entry starts another program, the entry is left
  alone, and the line now says that the saved settings were cleared and that the
  connector refuses the app until `ath mcp install` sets it up again. Test:
  `remove_says_it_cleared_the_settings_of_an_app_whose_entry_starts_another_program`.
- **The erase preview read its list before the database revision (batch 3): fixed
  (D403).** The preview reads the revision first. `ath erase` also checks that each
  record is still at the revision the preview listed. Tests:
  `a_dependent_saved_again_during_the_preview_is_not_erased`,
  `a_preview_that_lists_an_older_revision_of_a_dependent_is_refused`.
- **After the host accepted the check, a failed `ath mcp link` still said "nothing
  was changed" (batch 4): fixed (D407).** The four failures after the check are
  installing `ath`, saving the sign-in, saving the link settings, and adding the
  login item. Each now says that the host already counts this computer as the one
  linked to the record, and that it disconnected any other computer that held the
  link. After a new browser sign-in, when this computer already linked the same
  record, the first two also say that the earlier link may be refused. Tests:
  `a_link_again_that_fails_after_the_check_keeps_the_identity_the_host_saved`,
  `a_link_again_that_fails_after_a_new_sign_in_says_the_earlier_link_may_be_refused`,
  `an_install_that_fails_after_the_check_says_what_the_host_changed`,
  `link_settings_that_cannot_be_saved_after_the_check_say_what_the_host_changed`,
  `link_keeps_what_another_command_saved_while_the_browser_was_open`.
- **The workout view said "No workouts" for an empty list of another type (batch 6):
  fixed (D422).** The view never says "No workouts" by itself. An answer without a
  workout says "No workouts in this answer". This replaces the rule in the #10 entry
  of batch 6. The test that entry names,
  `the_workout_view_says_no_workouts_only_for_a_complete_empty_answer`, is now
  `the_workout_view_says_only_that_an_answer_holds_no_workouts`. Tests: that one and
  `an_empty_list_of_another_type_does_not_read_as_no_workouts`.
- **Through a hosted connector, the terminal command for an app without forms named
  no file and did not say where to run it (batch 6): fixed (D418).** The refusal now
  says to run the command in the folder that holds the record. "Connect an AI app"
  says the same. Test: `a_terminal_command_with_no_file_says_where_to_run_it`.
- **The glossary and "What leaves your computer" still promised a preview before
  every write (batch 6): fixed (D420).** Both now say that pulls on a schedule and
  `ath pull --date` write without a preview. The glossary also names an AI app that
  the athlete lets save without asking. No test, because only text changed.
- **Open:** a backup that fails while it builds the working copy names no category,
  though it may have fetched some tables first. D421 keeps that rule. A record that
  is only a copy on the host has no terminal command for `migrate` or `repair`
  through a hosted connector. The text of `POST /account/records/delete` does not
  yet say that the approvals and the link end first.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,560 passed, 0 failed, 18 ignored, where the 10 tests
  that open a pseudo-terminal passed in a second run; the npm typecheck and tests:
  112 passed, 2 skipped; Vale found no errors on the 6 changed docs pages, and
  Mintlify found no build errors or broken links.

## Review fixes, last round: the newest commits

A review read the 8 newest commits and the four items the final round left open. A
second reader checked each finding, and a second review read the fixes.

Backups:

- **The backup cleanup chose the newest copy of the directory by its name only:
  fixed (D423).** An empty copy, or one with no tables, from a failed `sqlite3` run
  made the cleanup delete the last good copy, and the command exited with status 0.
  The cleanup now keeps the newest good copy: a SQLite database that passes the quick
  check and has the directory's tables. A newer copy that is not good is named, and
  the command exits with status 1. Tests:
  `the_newest_directory_copy_stays_past_the_retention_setting`,
  `only_a_whole_directory_database_is_a_good_copy`,
  `the_newest_good_copy_of_the_directory_stays`,
  `a_copy_that_is_not_good_says_when_no_good_copy_stays`.
- **A good copy on a Windows network share counted as not good: fixed (D423).** An
  error while SQLite opens a copy now means that the copy cannot be opened, so it
  stays. A copy on a network share gets the address `file:////server/share/…`. Test:
  `a_copy_that_sqlite_cannot_open_may_be_good`. Not run on Windows.
- **The guide's directory command made an empty `host.sqlite` when the folder had
  none, and its crontab line could not run: fixed (D423).** The command opens
  `host.sqlite?mode=rw`, saves to `host-<time>.sqlite.partial`, and renames the file
  only when SQLite ends without an error. The crontab line writes each `%` as `\%`
  and has no `sudo`. The cleanup deletes a `.sqlite.partial` file after an hour.
  Test: `half_written_backups_and_old_directory_copies_go`. The commands were also
  run with `sqlite3` 3.54.
- **The closing line said that the cleanup "could not read or delete" a copy it
  chose to leave: fixed (D423).** It now reads "the cleanup could not clean each
  folder or file named above, for the reason given". A reason says "The newest good
  copy stays" only when there is one.
- **The guide's check by hand counted every row of `athletes`: fixed (D423).** It
  now leaves out records that moved to another host, and says which backup lines to
  compare it with. No test, because only text changed.
- **A host start cleared trial restores without the backup's lock when the lock file
  was missing or could not be locked: fixed (D423).** The host creates the lock
  file, and clears `staging/verify/` only while it holds the lock. Tests:
  `a_host_start_makes_the_backup_lock_file`,
  `a_host_start_clears_trial_restores_only_while_it_holds_the_backup_lock`.
- **With libSQL storage, a backup that failed while it built the working copy named
  no category (open in the final round): fixed (D423).** A failure after the host
  asks the server for the record's rows now names every category. The revision check
  and the SQL step check before that still name none. Tests:
  `a_libsql_backup_that_fails_while_copying_the_record_names_every_category`,
  `a_catch_up_that_fails_after_the_log_arrived_is_a_read`.
- **With libSQL storage, a slow photo download let the idle sweep remove the working
  copy between two photos: fixed.** Each photo written marks the copy as used. Test:
  `a_slow_photo_download_keeps_its_working_copy`.
- **Each request to the bucket opened a new connection: fixed.** Deleting 10,001
  photos left 16,335 connections waiting to close, and a second run right after ran
  out of ports. The bucket client now shares its connections, and about 25 are left
  after the same deletion. Test: `requests_to_the_bucket_share_their_connections`.
- **The deletion paragraph of the operator duties page had 12 sentences: fixed.** It
  is now five short paragraphs. No test, because only text changed.
- **The test that deletes 10,001 photos waited about 60 seconds behind another
  test's sign-in: fixed.** It signs in as its own person. The `storage_deletion`
  program went from 63 seconds to 4.

Deletions:

- **A delete form with only `record` finished an old copy deletion instead of
  deleting the record on a linked computer that the account page lists: fixed
  (D424).** The host now takes what the page lists first, and finishes the unfinished
  copy deletion only when the page lists nothing by that ID. Tests:
  `the_form_with_only_the_record_deletes_the_record_the_page_lists_before_a_stopped_copy`,
  `the_form_with_only_the_record_finishes_a_copy_deletion_that_stopped`.
- **A finished copy deletion always said that another copy kept the approvals and
  links: fixed (D424).** It says so only while such a copy is still on the host.
  Test: `a_finished_copy_deletion_says_the_approvals_stay_only_while_another_copy_stays`.
- **An account deletion ended each record's approvals and link only at that record's
  turn: fixed (D424).** It ends them for every record before it deletes any part of
  any record. A host start does the same for every unfinished deletion. Tests:
  `deleting_the_account_ends_every_record_s_approvals_and_link_before_any_photo`,
  `a_host_start_ends_every_deletion_s_approvals_and_link_before_any_photo`.
- **The text of `POST /account/records/delete` did not say that the approvals and
  the link end first (open in the final round): fixed (D424).** It now says so, and
  so does `POST /account/delete`, including what happens when this fails for one
  record. No test, because only text changed. The generated check covers the two
  copies of the host API description.
- **On a copy on the host, `migrate`, `repair`, and `erase` said they need the
  athlete's computer (open in the final round): fixed (D424).** Each refusal now says
  what is true for a copy and names the route that works. The generated tool pages
  say the same. Tests:
  `a_migration_a_repair_and_an_erase_on_the_copy_say_what_works_instead`, and the
  shared check in `every_tool_on_the_copy_on_the_host_over_https`.
- **The account module's comment said that a stopped deletion leaves nothing a chat
  app can reach: fixed (D424).** It now says "through the host". No test.

Links and the terminal command:

- **A folder of the HTTPS connector tests stayed in the temporary folder after every
  run: fixed.** It now goes under the run's own folder in `ath-native-tests`. Test:
  `the_stand_ins_folder_is_under_this_runs_folder`.
- **On a computer with no password store, `ath mcp link` moved the link and then
  failed, with advice about gateway keys and a double period: fixed (D425).** It
  checks for the store before it signs in. Tests:
  `a_computer_with_no_password_store_is_refused_before_the_host_check`,
  `a_store_can_save_only_when_its_program_is_there`, and the period checks in
  `a_link_again_that_fails_after_the_check_keeps_the_identity_the_host_saved`,
  `a_link_again_that_fails_after_a_new_sign_in_says_the_earlier_link_may_be_refused`,
  and `a_new_sign_in_that_cannot_be_saved_is_kept_and_used_for_the_next_renewal`.
- **A link check that failed after the hello said that nothing was changed: fixed
  (D425).** It now says that the host may already count this computer as linked, and
  asks the athlete to run `ath mcp link` again. The problems section of `ath mcp`
  names the new texts. Tests:
  `a_link_check_that_fails_after_the_hello_says_what_the_host_may_have_changed`,
  `a_link_check_that_fails_before_the_hello_says_nothing_was_changed`.
- **`ath mcp remove` said that an entry that is a web address "starts another
  program": fixed.** It says that the entry is a server that is not a program on this
  computer. Test:
  `remove_says_an_entry_that_is_a_web_address_is_a_server_and_not_a_program`.
- **Through a hosted connector, the terminal command did not say to add `--file`
  when the record's file has another name: fixed (D425).** Test:
  `a_terminal_command_with_no_file_says_where_to_run_it`.
- **The Android test's one-reply server could stop the test process when its socket
  closed: fixed.** Not run here, because this machine has no Android tools. The
  release check runs it.
- **Two guides said that every pull or every write shows a preview, and two
  sentences had more than 25 words: fixed.** No test, because only text changed.
- **D417 still gave a reason that D422 removed: recorded in D425.** Decisions are
  not edited, so D425 says that the "No workouts" reason no longer holds, and that
  `more` stays for D417's other reason.

- **Open:** the address for a copy on a Windows network share has not been run on
  Windows. If it is wrong there, such a copy is named as one that cannot be opened,
  and it stays. The reason D424 gives for keeping `erase` refused on a copy, that the
  host's own erasure saves an erasure intent first, waits for the maintainer to
  confirm it. The password store check also refuses `ath mcp link` on macOS when the
  `security` program is not on the `PATH`.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,581 passed, 0 failed, 18 ignored, where the 10 tests
  that open a pseudo-terminal passed in a second run; the run left no folder straight
  in the temporary folder; the npm typecheck and tests: 112 passed, 2 skipped; Vale
  found no errors on the 10 changed docs pages, and Mintlify found no build errors or
  broken links.

## Release check fixes and test folders

These five commits were made outside the review batches. The release check failed
before them, in run 52737336287, on the Android library, the container image for
both platforms, and the archive test on darwin-arm64. It passed on every job after
them, in run 52742747970 on 15cd10dc.

- **c2e746e7: `ath` failed when the program reading its output stopped early: fixed
  (D426).** It now drops the text nobody reads and finishes the command. The test
  `a_reader_that_stops_early_gets_no_error` in `tests/cli_executable.rs` failed
  before with status 1 and "ath: Broken pipe (os error 32)", and passes after.
- **957a0470: the image join copied a file that both platform images share, and
  failed with "Permission denied": fixed.** It now copies a shared file once.
  `tools/container-index-check.sh` joins two invented images in pull request CI, and
  it fails on the old script.
- **3e17a132: the library built without its command line warned about an unused
  import: fixed.** Pull request CI now lints that build.
- **15cd10dc: the Android test called an internal function that the installed
  library hides: fixed.** It now reads the capabilities through `HostClient` from a
  one-reply server.
- **15bfcecc: the host tests left each test's folder in the system's temporary
  folder: fixed.** About 25,750 folders and 62 GB had built up on the maintainer's
  computer and filled the disk. The host tests now use `tests/temporary_root.rs`. CI
  on Linux and macOS fails when a test run leaves a folder straight in the temporary
  folder. This commit came after the release check run on 15cd10dc.

## Checks on bf03bc46

CI (run 52781243080) and the release check (run 52781245402) on bf03bc46 failed in
one test on Windows only, and passed every other job, including the Android library,
the container image for both platforms, and the archive checks.

- **`a_host_start_ends_every_deletion_s_approvals_and_link_before_any_photo`
  (`host/tests/connector.rs`) timed out on Windows: the test no longer runs there.**
  It starts a second host in the same test program while the first one still holds
  the copy's server database open in its connection cache. The restarted host closes
  only its own connection, then deletes the database file, and Windows does not delete
  a file that is open. So the deletion stays open and the wait ends after 10 seconds.
  A real host cannot meet this, because `ath-host` refuses a data folder that another
  host is using. The test still runs on macOS and Linux, and passes on macOS.
- **`a_good_copy_on_a_windows_network_share_is_good` (`host/src/backup.rs`): passed on
  Windows.** It reaches a good directory copy as `\\localhost\C$\…`, so the four-slash
  address in D423 works on Windows.

## Erase on a copy on the host

The maintainer chose that a chat app can erase on a copy of the record kept on the
host. This replaces D424's refusal of `erase` on a copy, and keeps its refusals of
`migrate` and `repair`. A review read the change, and its four findings were fixed.

- **Through a hosted connector, `erase` was refused on a copy, so a record that lives
  only on the host could not be erased from a chat: built (D427).** A chat app with
  full access erases on the copy after the athlete types the record ID in the form.
  The save goes through the host's own erasure, which the host API's erasure route now
  uses too. Tests:
  `an_erase_on_the_copy_goes_through_the_host_s_erasure_and_reaches_the_computer`,
  `a_wrong_id_or_a_changed_list_erases_nothing_on_the_copy`,
  `a_chat_app_with_chosen_data_is_told_that_erase_needs_full_access`,
  `a_repeated_erase_on_the_copy_returns_the_first_result`,
  `a_restore_after_an_erase_on_the_copy_erases_each_record_again`,
  `an_app_without_forms_is_told_what_erases_a_copy`,
  `an_erasure_that_stops_after_its_notes_takes_them_back`, and
  `every_tool_on_the_copy_on_the_host_over_https`, whose sweep now erases on the
  copy. The D424 test is now
  `a_migration_and_a_repair_on_the_copy_say_what_works_instead`.
- **The host API's erasure saved its note before it checked the revision, and kept
  the note when it refused: fixed (D427).** The next host start then erased the
  record, though the answer said nothing was erased. It also noted only the record
  named, so a restore from an older backup could bring back a record linked to it
  after that backup. It now reads the list first, notes each record on it, and takes
  back the notes of an erasure that erased nothing. Test:
  `a_refused_host_api_erasure_leaves_no_note_for_a_host_start`.
- **The refusal of an owner tool said that only an app with full access can use it,
  also for owner tools that only read, such as `check`: fixed (D427).** For those it
  now says full access or read-only access. Test:
  `an_owner_tool_s_refusal_names_the_access_that_has_it`.
- **An erase's repeat was not tied to its copy, so the same call on another copy of
  the same person got the first copy's result and erased nothing: fixed (D427).** The
  receipt's key now holds the copy's athlete ID. Test:
  `a_repeated_erase_matches_only_the_copy_it_was_made_on`.
- **The erasure notes were written one statement per record while the directory's
  write lock was held: fixed (D427).** They are now written up to 400 in each
  statement. Test: `many_erasure_notes_are_written_completed_and_taken_back`. Not run
  on a libSQL server, because none is installed here.
- **One sentence in the tools overview was hard to read: fixed.** No test, because
  only text changed.

- **Open:** the libSQL qualification test was not run, because no libSQL server is
  installed here.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,592 passed, 0 failed, 18 ignored; the run left no
  folder straight in the temporary folder; the npm typecheck and tests: 112 passed,
  2 skipped; Vale found no errors on the 3 changed docs pages, and Mintlify found no
  build errors or broken links.

## The maintainer's answers on open choices

- **Erase on a copy on the host:** the maintainer chose to let a chat app with full
  access erase there. That is D427, built in the entry above. It answers the open
  item in the last round's entry about D424's reason for refusing erase on a copy.
- **An athlete's own read counts after a record is deleted:** the maintainer chose to
  keep them, as D413 says. The fix brief's default for #24 was to delete them with the
  record. They hold an ID with no name, the data categories, the days, and the counts,
  and no health values, so the operator's breach report still names everyone who read
  the record before it was deleted. No code changed.

## Review of erase on a copy on the host

A review of D427, with each finding checked a second time, confirmed 14 problems. All
14 are fixed. A second review of the fixes found 7 more, and they are fixed too. The
rules are D428.

- **An erasure whose form waited still ran after the owner's main app froze the
  record for a move: fixed (D428).** The host's erasure and a save on a copy now read
  the record's state after the access epoch, and refuse unless the record is active.
  A freeze raises the access epoch. Test:
  `an_erasure_whose_form_waited_is_refused_when_the_record_freezes_for_a_move`.
- **With libSQL storage, an erased photo stayed in the bucket for good, and the result
  counted 0 files: fixed (D428).** Each note of an attachment holds its file's stored
  name, and the host deletes each listed file from the bucket by that name. Test:
  `an_erased_photo_leaves_the_bucket_when_the_working_copy_holds_no_photo`.
- **An erasure that removed the records but not a file answered status 1 with no
  receipt, and the audit log said read: fixed (D428).** It now answers with the result
  `ath erase` reports and says how many files stay. It keeps the receipt and logs a
  change. The host removes the file when it next starts. Test, on Unix only:
  `an_erasure_whose_photo_stays_says_the_records_are_gone_and_the_host_removes_it_later`.
- **No test reached the list check inside the erasure's write, and a test comment said
  one did: fixed (D428).** That step is now the public function `erase_if_unchanged`,
  which a test calls directly, and the comment is corrected. Test:
  `the_step_that_erases_erases_nothing_when_the_list_changed_after_the_notes`.
- **When the host could not read the record after a stopped erasure, a later start
  could erase records and revisions the athlete never confirmed: fixed (D428).** Each
  note now names its erasure and the confirmed revision. A later start erases a noted
  record only when it, and every record that depends on it now, are on the confirmed
  list at the confirmed revisions. The host also tries again every 30 seconds for 10
  minutes. Test: `a_host_that_starts_erases_no_more_than_the_athlete_confirmed`.
- **Spec sections 15.3 and 15.4 said a stopped erasure takes back its notes, and left
  out the case where the notes stay: fixed (D428).** The spec now says when the notes
  stay and what the host erases later, in sections 13.1, 15.3, 15.4, and 16. No test,
  because only text changed.
- **With libSQL storage, a host that starts finished the notes of an erasure that
  another host process was still making: fixed (D428).** A start leaves an erasure
  whose newest note is less than 30 minutes old, and finishes it once that time has
  passed. The erasure never writes more than 5 minutes after its notes. Test:
  `a_host_that_starts_leaves_a_young_erasure_of_another_process_alone`.
- **Through a hosted connector, the refusal of a tool that does not run on a copy,
  such as `pull`, said full access could use it: fixed (D428).** The refusal that is
  true on the copy now comes first. Test:
  `a_tool_no_access_can_use_on_the_copy_is_not_sent_to_full_access`.
- **A refusal from the library's erasure on a copy showed the host's own folder: fixed
  (D428).** Test: `a_refused_erase_on_the_copy_shows_no_host_folder`.
- **A new generated docs sentence and a guide sentence were too long: fixed.** The
  longest new sentence has 25 words. No test, because only text changed.
- **D427 cited D384 for the rule that a result on a copy never shows the host's own
  folder, but D384 does not hold that rule: fixed (D428).** D428 and spec section 15.3
  now state the rule and its reason. No test, because only text changed.
- **The refusal for an app without forms did not say that the other chat app needs
  full access, and the guide did not explain "main app": fixed (D428).** Test,
  updated: `an_app_without_forms_is_told_what_erases_a_copy`.
- **The check that the host's folder is absent from a preview could never fail on
  Windows, because JSON text doubles each backslash: fixed.** The helper
  `assert_no_host_folder` now checks every string value. Test, updated:
  `an_erase_on_the_copy_goes_through_the_host_s_erasure_and_reaches_the_computer`.

The second review's findings:

- **With libSQL storage, an erasure that `ath host sync` brings left the erased photo
  in the bucket: fixed (D428).** The host now notes each record the merge erases, with
  its file's stored name, and removes each file after the merge. Test:
  `a_synced_erasure_removes_the_photo_from_the_bucket_when_the_working_copy_holds_no_photo`.
- **`ath-host restore` kept a noted record whose revision in the backup was older
  than the confirmed one, so a record the erasure may have removed came back: fixed
  (D428).** A restore erases a noted record at the confirmed revision or an older one.
  A newer revision still keeps it. Tests:
  `a_restore_erases_a_record_the_athlete_confirmed_at_a_later_revision` and
  `a_restore_covers_older_revisions_and_never_newer_ones`.
- **With libSQL storage, a changed access epoch or a commit conflict was treated as an
  erasure whose outcome is unknown: fixed (D428).** Nothing was saved, so the host now
  takes back the notes at once. Test:
  `a_changed_epoch_with_libsql_storage_is_a_certain_refusal`.
- **The decision draft and the message for an erasure whose outcome is unknown did not
  say which records stay as the code does: fixed (D428).** Both now match the code. No
  new test, because `a_host_that_starts_erases_no_more_than_the_athlete_confirmed`
  already covers the rule.
- **A staged write's commit carried no access epoch, so it could save after a freeze:
  fixed (D428).** It now writes under the epoch. The move page says what happens to a
  write that began before the freeze. Test:
  `a_staged_commit_that_waits_through_a_freeze_saves_nothing`.
- **With folder storage, a file that the host's second try removed was not counted:
  fixed (D428).** Test: `a_file_the_second_try_removes_is_counted`.
- **The decision draft cited D266 for keeping the host's paths out of results, and
  D266 does not say that: fixed (D428).** The reason now cites no decision. No test,
  because only text changed.

- **Open:** a restore still applies a completed note at any revision (D264). So a
  record that depended on the erased one when the backup was made, and was unlinked
  before the erasure, is erased by the restore too.
- **Open:** the retry after the host cannot read the record, and the 5-minute limit on
  the erasure's write, have no test of their own. A test needs a fault or time setting
  in the host.
- **Open:** the new erasure note columns are in directory step 3, which is not
  released. A development directory that an earlier build of this branch already moved
  to step 3 does not get them.
- **Open:** the glossary has no entry for "main app", so the guide links to "What a
  coach or app sees" instead.
- Checks on macOS: `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo test --workspace`: 1,606 passed, 0 failed, 18 ignored; the run left no
  folder straight in the temporary folder; the npm typecheck and tests: 112 passed,
  2 skipped; `cargo test --test docs_site`: 14 passed; Vale found no errors on the 5
  changed docs pages, and Mintlify found no build errors or broken links.

## Part B, step 6 review

A review of step 6 by area (page security, app settings files, Windows and Linux,
behaviour), with each finding checked a second time, confirmed 33 findings and
rejected 3. All 33 are fixed:

- Access is saved before any app's entry is written, and an app whose entry cannot be
  written keeps its old settings. Before, a failed save left apps with full access.
- An update keeps the keys the athlete added to the `ath` entry. A linked settings
  file is followed. An inline `mcp_servers` table is accepted. The new file is private
  until it replaces the old one.
- The page: each request has 10 seconds to arrive; the browser opens through a private
  file, so the address is not on a command line; the address is printed before the
  browser opens; a failed start stops the page process. The access offered is only
  what the chosen apps already have, and a typed path with another record chosen is
  refused.
- Windows: `USERPROFILE` before `HOME`, the page process gets none of this process's
  handles, no console windows for `npm` or `claude`, `claude.exe` in Claude Code's own
  folders, and paths without the `\\?\` prefix. The install tests compare values, not
  quoted text, and put only their stand-ins on `PATH`.
- Messages: nothing set up exits 1 before installing or creating anything, remove
  says when there was nothing to remove, the done page says when nothing was set up,
  a failed Claude Code re-add says the old entry was taken out, and `--json` carries
  the note about an uninstalled copy.
- A record that exists is opened first, an empty path at the prompt is refused, a
  bare `ath` command is found on `PATH`, `ath --update` repairs entries even when it
  cannot update, and on Windows it waits for the athlete to close their apps.
- New tests in `tests/mcp_install.rs` (8) and `src/mcp/page.rs` (a slow request).
  The Windows fixes are checked by CI only.
- Checks on macOS: `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`
  clean; `cargo test`: 1,203 passed, 0 failed, 18 ignored.

## Part B, step 6

- `src/mcp/apps.rs` lists the nine apps and where each keeps its MCP servers. Claude
  Code changes through `claude mcp add` and `claude mcp remove`; every other app's
  JSON or TOML file is changed with every other entry kept, its key order or
  comments kept, and replaced in one step. A file that is not plain JSON is left
  alone.
- `src/mcp/install.rs` holds `ath mcp install`, `status`, and `remove`. The menu
  starts with the apps found selected. With no terminal, a second `ath` process
  serves the page from `src/mcp/page.rs`, and the command prints its address and
  ends. Run through `npx`, it installs the same version with `npm install -g` first.
  `ath --update` points apps at the installed program when theirs is gone.
- A check with Claude Code 2.1.325 and Codex 0.169.0 in temporary folders showed
  that `claude mcp add` refuses a name it already has, so the install removes the
  old entry first, and that `codex mcp add` replaces one without asking.
- New tests: `src/mcp/apps.rs` and `src/mcp/page.rs` (the page refuses another host
  name, a guessed path, a form from another site, and a missing form value), and
  `tests/mcp_install.rs` (10 tests: `--yes`, refusals, another program's entry, the
  terminal menu, status and remove, Claude Code's command, `npx`, the update, the
  page with a new record, and the page left running after the command ends).
- Checks on macOS at this step: `cargo fmt --check` and `cargo clippy --all-targets
  -- -D warnings` clean; `cargo test`: 1,187 passed, 0 failed, 18 ignored; npm
  typecheck clean, `npm test`: 110 passed, 2 skipped. Vale is not installed on this
  Mac, and Mintlify does not run on its Node.js 25, so both run in CI only.

# Part A notes

## Built on

The profile work was first built on the docs site branch at `7d76648`, which plans 3.2.1
(D364–D368). On 26 December 2026 it moved onto `main` at `a53a8ee`. Main already holds
D369, so the profile decisions were renumbered from D369–D373 to D370–D374. The results
under "Checks" come from the earlier branch. They are run again on this branch before
the release.

## Step 1: shipped skill files

The 31 calculation `SKILL.md` files of 3.1.0 and of 3.2.0 are read from the `v3.1.0` and
`v3.2.0` tags. None matched a hash already in the list, and the two releases share none,
so the list gains 62 hashes. `tests/skill_install.rs` counts them.

## Step 2: version, step 11, fields, record, categories

- Step 11 inserts `nutrition_target` into `record_types` and creates
  `nutrition_targets` with an index on nutrient and date. `tests/migration.rs`,
  `tests/record_3_0_0.rs`, and `tests/cli_golden.rs` run it after the published steps.
- The published 3.2.0 schema files and `010-version-3-2-0.sql` are pinned in
  `tests/published_files.rs`. The pinned `schema/3.2.0/host-api.json` is the copy 3.2.1
  ships, with the docs-site address in its description.
- `tests/published_schema.rs` removes exactly the 3.3.0 additions from the generated
  schemas and compares the rest with 3.2.0: 8 in the package schema (two
  `nutrition_target` variants and three profile fields in two places) and 1 in the
  manifest.
- The demo history gains one invented `nutrition_target` set by the demo coach, in the
  same batch as the 3.0.0 records. The demo database's reviewed hash in
  `tools/public-data-allowlist.json` changes with it.
- Tests that fake an older database by rewinding its step also drop the step-11 table
  and row, as an older database never had them.
- The frozen 2.1.0 golden outputs list every record type in some messages and
  manifests. The tests that compare them now also ignore `nutrition_target`, as they
  ignore the 3.0.0 types.
- A nested sharing rule, `FieldRule::Parts`, classifies the parts of an object field.
  `preferences` moved onto it with the same result. A test checks every part of every
  object field both ways.

## Step 3: an app's change

`keep_unread_parts` in `core/src/access/write.rs` runs in the host's change route for
apps. A core test and a host test change the units through an app that cannot read
allergies; the allergies and the schedule note stay, and a changed allergy is refused.

## Checks

Run on the earlier branch, before the move onto `main`:

| Check | Result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo test` | 1,136 passed, 0 failed, 18 ignored. The 9 terminal tests in `tests/cli_terminal.rs` need a pseudoterminal, so they ran outside the build sandbox. |
| `npm ci`, `npm run typecheck`, `npm test` | 110 passed, 2 skipped |
| `mobile/scripts/test-apple.sh --mac-only` | 42 passed on this Mac, including the new round trip. The iPhone simulator was not run. |
| Kotlin (`mobile/scripts/test-android.sh`) | not run here: no Android SDK or device. CI's `mobile-android` job runs it. |
| Vale and Mintlify | not run here: neither is installed. CI's docs job runs them. |

A real upgrade of a 3.2.0 record ran step 10 to 11, and `ath check` reported a valid
3.3.0 database. `ath correct` saved a profile with every new field, and `ath log` saved
a food target.

Moving onto `main` closed the gap the earlier branch left. `keep_unread_parts` now
compares each field with what the app was shown and puts back hidden links, supplied
fields, summaries, and lap summaries one by one (D374). Three core tests cover links,
supplied fields with summaries, and laps; a host test changes a report whose workout
link the app cannot see. The pin on `schema/3.2.0/host-api.json` now holds the bytes of
the `v3.2.1` tag. The earlier branch had pinned the copy from its docs-site base.
