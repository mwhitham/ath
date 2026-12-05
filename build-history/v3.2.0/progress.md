# v3.2.0 progress

Status: **being built; not released.** The plan is [spec.md](spec.md), and the
decisions are D336–D361 in [decisions.md](decisions.md).

| Step | What | Status |
|---|---|---|
| 0 | Plan, decisions D336–D361, and the unapproved 2.2.0 draft kept in the appendix | done |
| 1 | Access categories and the filter, the host's new permissions, the seven gaps, importer categories, generated categories page, docs (#76) | done; live sign-in provider not run |
| 2 | Routes as position recordings, migration step 10, version 3.2.0 (#69) | not started |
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
