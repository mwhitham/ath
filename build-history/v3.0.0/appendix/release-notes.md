# Athletic Standard 3.0.0 release notes

This is the draft text for the 3.0.0 release. The upgrade steps are in
[docs/upgrading-to-3-0-0.md](../../../docs/upgrading-to-3-0-0.md).

## Before you upgrade

**Migration step 8 rebuilds one table.** A 2.x database must be migrated before
3.0.0 writes to it. `ath migrate` previews the plan, makes a verified backup, and
then runs step 8 in one transaction. Step 8 rebuilds the `records` table once, so
record types become rows of a new `record_types` table, and adds the tables for the
new record types and device recordings. Every record, revision, and typed row stays
as it was. A 2.x program refuses a step-8 database; to go back, restore the backup.
On a host, `ath-host migrate` does the same for every athlete, after a checked copy
of each database and, in remote mode, a complete package.

**Two workout fields are retired.** New writes refuse `maximum_heart_rate_bpm` and
`resting_heart_rate_bpm` on a workout. Existing records keep them. A maximum heart
rate is now an `intensity_reference`, and the heart-rate zone and load skills read it
from there. This is why 3.0.0 is a major version.

## New

- **Record types:** intensity references (thresholds, maximums, one-rep maximums),
  events, approvals, saved calculation results, and device recordings with every
  reading, stored in blocks so one minute is found quickly among years of data.
- **Fields:** preferences, injury and illness reports, benchmark scores in power,
  distance, or energy, a workout's sport, machine, and environment, planned-block
  groups and targets, and the original file a workout came from.
- **Imports:** every reading of a FIT file, a device's threshold settings, sport and
  machine on every import, and more from the Apple, WHOOP, and Strava importers.
- **Calculations:** best efforts, 10 critical power methods, 7 critical speed
  methods, maximum heart rate, power zones, work-capacity balance, and a planned
  session against its laps. `ath apply` runs a method over a window of workouts and
  saves its result.
- **Follow-up questions:** `ath log` asks what a record still needs, such as the
  machine of a workout.
- **References:** `athleticstandard:<database_id>/<record_id>@<revision>` names a
  record anywhere, and `ath lookup` answers for it.
- **One core:** the model, checks, arithmetic, and save statements are one Rust core,
  with a WebAssembly build in the npm package (`athleticstandard/core`).
- **`ath` and a host:** `ath host connect` signs in through the browser and keeps a
  local copy of a hosted record that works offline; `ath host sync` keeps it in
  step. `ath host test-kit` checks that a host lets the owner take the complete
  record away.
- **`ath-host`:** seven coach permissions the athlete approves and can switch off,
  large writes sent in pieces, `ath-host migrate`, and the sync routes.

The full list of command-line changes is in
[cli-changes.md](cli-changes.md), and the evidence is in
[release-evidence.md](release-evidence.md).
