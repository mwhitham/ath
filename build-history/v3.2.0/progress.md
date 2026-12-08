# v3.2.0 progress

Status: **being built; not released.** The plan is [spec.md](spec.md), and the
decisions are D337–D362 in [decisions.md](decisions.md).

| Step | What | Status |
|---|---|---|
| 0 | Plan, decisions D337–D362, and the unapproved 2.2.0 draft kept in the appendix | done |
| 1 | Access categories and the filter, the host's new permissions, the seven gaps, importer categories, generated categories page, docs (#76) | done; live sign-in provider not run |
| 2 | Routes as position recordings, migration step 10, version 3.2.0 (#69) | done |
| 3 | `connect/` crate, provider readers, `ath connect`, `ath pull`, `ath sync`, Garmin in full, Polar routes, new data kinds, Oura export, generated sync page, notice (#79, #53, #73, #26) | done; the maintainer checks below remain |

## Step 0: the plan

- The task asked for decisions from D335. 3.1.0 used D335 and, in its last commits
  before it merged, D336. So the decisions start at D337 (D337). They were first
  numbered from D336 and moved up by one when this branch was rebased onto `main`.
  No other branch uses D337 or later.
- The Open Wearables pull plan was never approved. It is kept unchanged in
  [appendix/draft-2.2.0/](appendix/draft-2.2.0/spec.md), and its D272–D289 stay
  unadopted (D338, D224).

## Step 1: access permissions (#76)

- `core/src/access/` holds the 43 categories with their default levels, the
  classification table by record type, field, and name, the permission shapes, the
  filter, the derived-data rule, the write check, and the generated
  `docs/data-categories.md`. A test fails when any field of any record type, or any
  value of a list the table reads, has no class (D340).
- Every name the importers create on their invented fixtures has a category, and a
  test checks it. The shipped mapping files declare `category` on every line that
  creates a name; a declaration that disagrees with the table is refused (D360).
- A record that holds nothing but free text is personal notes, so WHOOP journal
  answers stay private (D342). A test imports the invented WHOOP files and checks
  that a coach with every category that is not private sees none of the journal.
- `ath export --share <access file>` writes a shared copy through the same filter,
  and `ath import` refuses one. The protocol gains `access.categories`,
  `access.classify`, and `access.filter` (D362).
- The host converts existing grants with the same reach and makes every connected
  app a main app (directory step 2). It adds app approvals and main apps, service
  sign-in and service grants, data windows, end dates, private sharing, the yearly
  review, the access log, notices, guardians, `data_freshness`, and the recipient
  routes, and serves the seven 3.0.0 coach routes through the filter (D339–D348).
- Each of the seven gaps has a host test that failed on 3.1.0
  (`host/tests/access.rs`).
- The npm host client gains a method for each new route.
- `SPEC.md` section 9.1 and `docs/hosting.md` sections 7 and 8 describe the
  categories.
- The API description is `schema/3.2.0/host-api.json` (D348).
- Checks when step 1 was committed: `cargo test` 995 passed, 0 failed, 18 ignored;
  the npm tests 105 passed, 2 skipped.

## Step 2: routes as position recordings, step 10, and version 3.2.0

- Version 3.2.0 (D337): every crate, the npm package, and the phone packages name
  3.2.0. Migration step 10 is `010-version-3-2-0.sql`. The build moved past 3.1.0, so
  its migration, JSON Schemas, and host API description are pinned. 3.1.0 was never
  released, so its calculation skills do not join the released list. The generated
  3.2.0 schemas match the 3.1.0 files except for the version list and the schema IDs.
- The splits-and-climb arithmetic moved into the core as
  `athleticstandard_core::route`, unchanged (D351). Every Apple test and golden gives
  the same splits and elevation gain, and the distances still match V8 bit for bit.
- One route writer, `src/import/route_recording.rs`, turns every reader's route into
  position recordings, with altitude, speed, and distance recordings when the points
  carry them, one set per UTC offset (D349). Apple Health, Garmin GPX and activity
  JSON, and Strava GPX use it. Garmin, Strava, and FIT workouts now get splits and a
  climb from their readings; Apple Health keeps taking them from its route files.
- One move, `src/store/routes.rs`, runs at step 10, after a package import, and on
  every write that carries `route` (D350). Each recording gets the import key the
  readers write. A later import of the same Apple export matches every record.
- The 2.1.0 goldens and retained baselines still compare routes, through
  `tests/import_support/route_fold.rs`. The deliberate changes are listed in
  [appendix/cli-changes.md](appendix/cli-changes.md), changes 3 and 4.
- [docs/upgrading-to-3-2-0.md](../../docs/upgrading-to-3-2-0.md) and `SPEC.md` describe
  one route shape.
- Checks: `cargo test` 990 passed, 0 failed, 18 ignored (978 before this step);
  the npm tests 104 passed and 2 skipped.
- `ath-host migrate` on a remote libSQL database first left routes inside their
  workouts, and its row-for-row check would then have failed against a trial copy
  that moved them. The trial copy now runs the SQL files alone, as the server does,
  and the host then moves the routes as one replicated write
  (`Store::move_stored_routes`). `host/tests/migrate.rs` checks it on a stand-in
  server.

## Step 3: provider connections (#79, #53, #73, #26)

Built on a separate branch, then moved onto this one:

- **The `connect/` crate** (`athleticstandard-connect`, D357). It holds the provider
  table, sign-in, the token rules, the HTTP rules, pacing and back-off, date
  windows, and where a pull starts, with no file or database code. Garmin's key
  exchange moved here; `ath pull garmin --date` keeps its 2.1.0 behaviour. Only the
  command line depends on the crate, so the phone library has no HTTP client. The
  pull size and time limits are in `core/src/limits.rs`, and
  `src/input_policy.rs` names them.
- **Readers** in `src/import/<provider>_api.rs` for Garmin, Polar, WHOOP,
  Withings, Ultrahuman, and Google Health (D358). Each page is one preview and one
  write. Records come from a `connector` source with `connector_received_time`
  and `field_basis.value: provider`. Every new name has a category (D360), and
  `tests/access_names.rs` runs every reader on its invented pages.
- **Routes** (#73). Garmin activities read their FIT file with the FIT reader.
  Polar exercises ask for `route=true`, and the shared route writer from step 2
  stores the route as a position recording.
- **New data kinds** (#53). Per-second power, cadence, speed, heart rate,
  altitude, temperature, and distance become device recordings, device settings
  become intensity references, and `docs/connections.md` lists what each live
  connection gives that no export file does, and the reverse.
- **Commands**: `ath connect <provider>`, `ath connect list`, `ath connect status`,
  `ath disconnect`, `ath pull <provider>` and `ath pull --all`, and `ath sync on`,
  `off`, and `status` (D356). The changes are change 5 in
  [appendix/cli-changes.md](appendix/cli-changes.md).
- **`docs/sync.md`** is generated from the provider table, as `ath connect list`
  is (D353).
- **Oura** (#26, D359): the current membership export's readiness score and
  contributors, sleep score and contributors, and SpO2 average are stored, and a
  recognised file whose filled columns made no record is counted as left out.
- **`NOTICE.md`** credits Open Wearables (MIT) for the adapted tables and rules.

Tests, all with invented data: 26 unit tests in the crate; 13 against a fake
provider on 127.0.0.1 (`connect/tests/fake_provider.rs`: code exchange and refresh
rotation, a 401 with one refresh and one retry, 429 and Withings 601 back-off,
`Retry-After`, paging and window splitting, revocation, files only from the
provider's own hosts, and no key or token in any message); 9 reader tests with
invented pages and golden Garmin and Polar route files
(`tests/import_connect.rs`); 11 command tests (`tests/cli_connect.rs`), including
fake Garmin and Polar servers whose pulled workouts get position recordings; 6
unit tests of the password-store logins and the scheduler entries; and 1 Oura
membership export test. On its own branch, without step 1's host work, the whole
run had 1,052 Rust tests passing, 0 failing, and 18 ignored, and 104 npm tests
passing with 2 skipped.

Choices made while building, each closest to the plan's words:

- A day with no time from a provider (Polar dates, Google dates) is placed at noon
  UTC, so it stays on that day in every time zone; its receipt says the provider
  gave no time. Where the provider gives the day's start instant (Garmin, WHOOP,
  Withings, Ultrahuman), that instant is used.
- Polar's aerobic and anaerobic thresholds in its physical settings name no sport,
  and a threshold is kept for a sport and machine, so they are left out with a line
  that says so, as the FIT reader leaves out a threshold in a file with no sport.
  Polar's maximum heart rate setting is stored.
- The sync table also has a row for the Fitbit Web API, which D353 lists as shut by
  the provider, so every "who decided" value of D353 appears.
- A `Retry-After` longer than 5 minutes stops the provider for this run instead of
  waiting.
- `ath disconnect` deletes the login here even when the provider cannot be
  reached or gives no way to cancel it (Garmin, Withings), and says so.
- A one-day server error after splitting skips that day and reports it; the other
  days are still read.
- Scheduled pulls run every 6 hours.
- The older Oura member-portal tables, which have no `id` column, keep their 2.1.0
  behaviour, so the 2.1.0 comparisons still hold; the sleep contributors are
  stored for the current membership export.

## The combined branch

The three steps were built on separate branches, then moved onto one branch and
rebased onto `main` after 3.1.0 merged. Two fixes came from combining them:

- `ath sync on` read the host's service grants under the wrong name, so it found no
  sync service and would have switched on beside one. It now reads the host's
  `grants` list and skips a revoked or ended grant. The host's own test runs the
  check on the host's answer.
- 3.1.0 added D336 before it merged, so the 3.2.0 decisions moved up by one, to
  D337–D362.

Checks on the rebased branch: `cargo fmt --check` and `cargo clippy --all-targets
-- -D warnings` pass; `cargo test` 1,074 passed, 0 failed, 18 ignored; the npm
typecheck passes, and the npm tests 105 passed and 2 skipped.

## The first release run

The first release run stopped in the full check. Nothing was tagged or staged. The
iPhone package and the Android library each failed one host test,
`aRevokedCoachAndADisconnectedAppAreRefused`. The test signs in to a record with a
second app and still expected the role `owner`. Under D343 an app that is not a main
app has the role `app`, and the host returned `app`. The npm client test had been
changed for D343; the phone tests had not. The quick check in `ci.yml` does not run
the phone tests, so the failure first showed in the release run. Both phone tests
now expect `app` before the app is disconnected and after it is connected again.

## Phone host clients: the 3.2.0 access routes (D363)

- The Swift and Kotlin host clients ask for app access, approve an app, mark and
  unmark a main app, and read and write shared records. They also offer access by
  category, narrow a grant, create and list service grants, show and complete the
  yearly review, read the access log and notices, and invite, accept, and list
  guardians. Kotlin gains `grants`, which Swift already had. Grants, offers, roster
  entries, apps, capabilities, and the athlete summary carry their 3.2.0 fields.
  Swift names the `app_limited` and `guardian_control` codes.
- The phone library exports the category list, category names, permission JSON in
  both directions, the app permission check, and the restricted categories, all from
  the core (`mobile/src/access.rs`).
- The phone test host names a test service client, `sync-service`
  (`mobile/scripts/host-test-env.sh`).
- Tests: 5 Rust tests in `mobile/tests/access.rs`. Three host tests on each platform
  run against a real `ath-host`:
  - `anAppSeesAndAddsOnlyWhatTheAthleteApproved`: no access before approval, a
    request, a refused approval without the restricted confirmation, an approval,
    filtered reads, an added and a deleted workout, a refused write outside the
    categories, and the main-app mark.
  - `anAthleteSharesByCategoryAndReviewsWhoCanSee`: an offer by category, a coach's
    note and its withdrawal with the notice, the access log, a narrowed grant, a
    service grant, and the yearly review that revokes the coach.
  - `aGuardianDecidesWhoCanSeeAYoungAthletesRecord`: an invitation, its acceptance,
    the athlete's refused offer, and the guardian's accepted one.
- The Swift and Android guides, `mobile/README.md` step 5, and `docs/hosting.md`
  section 7 describe these calls.

## Maintainer checks

These need real accounts or devices. Code alone cannot finish them.

- [ ] Pull once from each provider with a real developer app or key: Garmin, Polar,
  WHOOP, Withings, Ultrahuman, and Google Health. Record rounded results only, with no
  dates, routes, or device lists.
  - [ ] Garmin: with a real Personal API key, confirm each path in
    `connect/src/providers.rs`: the key exchange, the daily summary, sleep with
    naps, stress and Body Battery, HRV, the activity search, and the FIT download
    and the hosts it redirects to. Confirm the field names the reader expects.
  - [ ] Polar: sign in with the loopback redirect, register the user, and confirm
    the exercise route's point times and the physical settings fields.
  - [ ] WHOOP: sign in, refresh once, and confirm the rotated refresh token is saved.
  - [ ] Withings: sign in with a pasted address, confirm `sleep_hrv` returns
    `rmssd` and `sdnn_1`, and that a 601 is retried.
  - [ ] Ultrahuman: sign in, confirm the loopback redirect is allowed, and confirm
    the metric names.
  - [ ] Google Health: sign in with a Desktop client and PKCE, confirm the list
    filters and the daily roll-up, and note the 7-day testing-mode sign-out.
- [ ] Run `ath sync on` once on macOS, Linux, and Windows, check the scheduler entry,
  and switch it off again.
  - [ ] macOS: the launchd agent in `~/Library/LaunchAgents` loads, runs the pull,
    and `ath sync off` removes it.
  - [ ] Linux: the systemd user timer starts, and `ath sync off` removes it.
  - [ ] Windows: the Task Scheduler task under `AthleticStandard\` runs, and
    `ath sync off` removes it.
- [ ] Sign in to a host as a service through a real sign-in provider (a
  client-credentials token whose subject is the client ID), and as a coach with a
  converted grant.
- [ ] Upgrade a real 3.1.0 host directory and check that each grant lists the same
  3.0.0 permission names afterwards.
- [ ] Import a current Oura membership export and check readiness, sleep score,
  contributors, and SpO2.
