# v3.2.0 progress

Status: **being built; not released.** The plan is [spec.md](spec.md), and the
decisions are D336–D361 in [decisions.md](decisions.md).

| Step | What | Status |
|---|---|---|
| 0 | Plan, decisions D336–D361, and the unapproved 2.2.0 draft kept in the appendix | done |
| 1 | Access categories and the filter, the host's new permissions, the seven gaps, importer categories, generated categories page, docs (#76) | not started |
| 2 | Routes as position recordings, migration step 10, version 3.2.0 (#69) | not started |
| 3 | `connect/` crate, provider readers, `ath connect`, `ath pull`, `ath sync`, Garmin in full, Polar routes, new data kinds, Oura export, generated sync page, notice (#79, #53, #73, #26) | not started |

## Step 0: the plan

- The task asked for decisions from D335. D335 was already used on the 3.1.0 branch,
  so the decisions start at D336 (D336). No other branch uses D336 or later.
- The Open Wearables pull plan was never approved. It is kept unchanged in
  [appendix/draft-2.2.0/](appendix/draft-2.2.0/spec.md), and its D272–D289 stay
  unadopted (D337, D224).

## Maintainer checks

These need real accounts or devices. Code alone cannot finish them.

- [ ] Pull once from each provider with a real developer app or key: Garmin, Polar,
  WHOOP, Withings, Ultrahuman, and Google Health. Record rounded results only, with no
  dates, routes, or device lists.
- [ ] Run `ath sync on` once on macOS, Linux, and Windows, check the scheduler entry,
  and switch it off again.
- [ ] Sign in to a host as a service through a real sign-in provider, and as a coach
  with a converted grant.
- [ ] Import a current Oura membership export and check readiness, sleep score,
  contributors, and SpO2.
