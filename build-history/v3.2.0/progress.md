# v3.2.0 progress

Status: **being built; not released.** The plan is [spec.md](spec.md), and the
decisions are D336–D361 in [decisions.md](decisions.md).

| Step | What | Status |
|---|---|---|
| 0 | Plan, decisions D336–D361, and the unapproved 2.2.0 draft kept in the appendix | done |
| 1 | Access categories and the filter, the host's new permissions, the seven gaps, importer categories, generated categories page, docs (#76) | done; live sign-in provider not run |
| 2 | Routes as position recordings, migration step 10, version 3.2.0 (#69) | done |
| 3 | `connect/` crate, provider readers, `ath connect`, `ath pull`, `ath sync`, Garmin in full, Polar routes, new data kinds, Oura export, generated sync page, notice (#79, #53, #73, #26) | not started |

## Step 0: the plan

- The task asked for decisions from D335. D335 was already used on the 3.1.0 branch,
  so the decisions start at D336 (D336). No other branch uses D336 or later.
- The Open Wearables pull plan was never approved. It is kept unchanged in
  [appendix/draft-2.2.0/](appendix/draft-2.2.0/spec.md), and its D272–D289 stay
  unadopted (D337, D224).

## Step 1: access permissions (#76)

- `core/src/access/` holds the 43 categories with their default levels, the
  classification table by record type, field, and name, the permission shapes, the
  filter, the derived-data rule, the write check, and the generated
  `docs/data-categories.md`. A test fails when any field of any record type, or any
  value of a list the table reads, has no class (D339).
- Every name the importers create on their invented fixtures has a category, and a
  test checks it. The shipped mapping files declare `category` on every line that
  creates a name; a declaration that disagrees with the table is refused (D359).
- A record that holds nothing but free text is personal notes, so WHOOP journal
  answers stay private (D341). A test imports the invented WHOOP files and checks
  that a coach with every category that is not private sees none of the journal.
- `ath export --share <access file>` writes a shared copy through the same filter,
  and `ath import` refuses one. The protocol gains `access.categories`,
  `access.classify`, and `access.filter` (D361).
- The host converts existing grants with the same reach and makes every connected
  app a main app (directory step 2). It adds app approvals and main apps, service
  sign-in and service grants, data windows, end dates, private sharing, the yearly
  review, the access log, notices, guardians, `data_freshness`, and the recipient
  routes, and serves the seven 3.0.0 coach routes through the filter (D338–D347).
- Each of the seven gaps has a host test that failed on 3.1.0
  (`host/tests/access.rs`).
- The npm host client gains a method for each new route.
- `SPEC.md` section 9.1 and `docs/hosting.md` sections 7 and 8 describe the
  categories.
- The API description is `schema/3.2.0/host-api.json` (D347).
- Checks when step 1 was committed: `cargo test` 995 passed, 0 failed, 18 ignored;
  the npm tests 105 passed, 2 skipped.

## Step 2: routes as position recordings, step 10, and version 3.2.0

- Version 3.2.0 (D336): every crate, the npm package, and the phone packages name
  3.2.0. Migration step 10 is `010-version-3-2-0.sql`. The build moved past 3.1.0, so
  its migration, JSON Schemas, and host API description are pinned. 3.1.0 was never
  released, so its calculation skills do not join the released list. The generated
  3.2.0 schemas match the 3.1.0 files except for the version list and the schema IDs.
- The splits-and-climb arithmetic moved into the core as
  `athleticstandard_core::route`, unchanged (D350). Every Apple test and golden gives
  the same splits and elevation gain, and the distances still match V8 bit for bit.
- One route writer, `src/import/route_recording.rs`, turns every reader's route into
  position recordings, with altitude, speed, and distance recordings when the points
  carry them, one set per UTC offset (D348). Apple Health, Garmin GPX and activity
  JSON, and Strava GPX use it. Garmin, Strava, and FIT workouts now get splits and a
  climb from their readings; Apple Health keeps taking them from its route files.
- One move, `src/store/routes.rs`, runs at step 10, after a package import, and on
  every write that carries `route` (D349). Each recording gets the import key the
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

## Maintainer checks

These need real accounts or devices. Code alone cannot finish them.

- [ ] Pull once from each provider with a real developer app or key: Garmin, Polar,
  WHOOP, Withings, Ultrahuman, and Google Health. Record rounded results only, with no
  dates, routes, or device lists.
- [ ] Run `ath sync on` once on macOS, Linux, and Windows, check the scheduler entry,
  and switch it off again.
- [ ] Sign in to a host as a service through a real sign-in provider (a
  client-credentials token whose subject is the client ID), and as a coach with a
  converted grant.
- [ ] Upgrade a real 3.1.0 host directory and check that each grant lists the same
  3.0.0 permission names afterwards.
- [ ] Import a current Oura membership export and check readiness, sleep score,
  contributors, and SpO2.
