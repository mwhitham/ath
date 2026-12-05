# Command-line changes in 3.2.0

This file lists every deliberate difference between the 3.1.0 command line and
3.2.0. Anything not listed here keeps its 3.1.0 words, output, and exit status.
The 3.0.0 changes are in [the 3.0.0 list](../../v3.0.0/appendix/cli-changes.md).

## 1. `ath export --share` writes a shared copy (D361)

`ath export <folder> --share <access file>` writes `shared-copy.json` in a new
folder: the current records an access description allows, each filtered by the
core filter that hosts use (D339). The access file is a JSON access description:
`recipient_kind`, `permissions` (each with `category`, `detail`, `operations`, and
an optional window and end date), and an optional `ends_at`. A permission that
breaks a rule, such as a private category without an end date, is refused and
nothing is written. Without `--share`, `ath export` writes a complete package as
before. Tests: `tests/access_share.rs`, `tests/cli_inventory.rs`, and
`tests/cli_executable.rs`.

## 2. `ath import` refuses a shared copy (D361)

`ath import` refuses a folder or file that is a shared copy, with a message that
says why. A shared copy holds only what one person may see, so it is never
imported as a record. Test: `tests/access_share.rs`.

## 3. `ath import` stores every GPS route as recordings (spec section 5, D348–D350)

A workout from Apple Health, a Garmin GPX file or activity JSON, or a Strava GPX
file no longer holds `route`. Its points are a `position` device recording linked
to it, as a FIT file's points already were (D305). When the points have altitude,
speed, or distance, each becomes its own recording: an Apple Health `Location`'s
`altitude` and `speed`, and a GPX point's `<ele>` and `<speed>`. A recording keeps
each point's instant, and its `input_start_timestamp` keeps the time text and UTC
offset of its first point. Where the offset changes inside a route, each offset gets
its own recordings. D175's reading rules stay: the same points are kept, and a route
file is found the same way.

- **Keys.** A Garmin or Strava route recording's key is the workout's key with
  `:recording:position`, as a FIT file's recordings are keyed. An Apple Health
  route recording's key is `["device_recording", source, "position", workout
  start]`, numbered as the workout's key is. A later offset adds `:2`, `:3`, and so
  on to the name. The same file again matches every recording.
- **Values no recording holds.** A point's course, accuracy, and satellite values,
  and Apple Health's unknown speed of -1, are not recording quantities. An Apple
  Health preview counts them under the skip reason "route point values that no
  recording holds", with the first name as its example. A Garmin or Strava report
  adds the left-out line `<file>: left out <n> route point values that no recording
  holds: <names>`. In 2.1.0 an Apple Health point kept them under its own
  `supplied_fields`, and a GPX point dropped them without a line.
- **Splits and climb.** The kilometre splits and elevation gain of D38 are worked
  out by the core from the position and altitude readings (D350). An Apple Health
  workout still takes them from every route file it overlaps, with the same values.
  A Garmin, Strava, or FIT workout now gets them too: the splits become its segments
  when it has no laps, the climb becomes an `elevation_gain` summary when the source
  states none, and `field_basis.route_summaries` is `calculated_on_import`.
- **Reports.** An Apple Health preview's record lists name the recordings, and
  `route_points_stored` counts the position readings in the new, matching, and
  changed recordings. A keyed report's `record_ids` lists each route recording after
  its workout, and `understood` adds `altitude`, `speed`, and `distance` when the
  route has them, as for a FIT file.
- **A later file without the route.** A later import whose workout no longer has
  route points leaves the stored recordings as they are. 2.1.0 saved a workout
  revision without `route`.

Tests: `tests/import_garmin.rs`, `tests/import_fit.rs`, `tests/import_apple_behavior.rs`,
`tests/cli_executable.rs`, and the core's own tests in `core/src/route/`. The 2.1.0
comparisons go through `tests/import_support/route_fold.rs`. A Garmin or Strava
point held only its instant and position in 2.1.0, so the readings are put back
into the workout exactly, and the splits and climb are removed. An Apple Health
point also held its time text and every other `Location` attribute. The Apple
golden files and retained baselines are compared without `route` and without the
recordings, and each workout's recordings must hold the last route 2.1.0 stored for
it: the same instants, positions, UTC offsets, altitudes, and speeds. The
command-line goldens leave the route recordings out of the output and its counts,
as they do for a FIT file's recordings.

## 4. Stored routes move into recordings (spec sections 5 and 7, D336, D349)

`workout_session.route` stays in the format, so every older file, package, and
database stays valid, but `ath` never leaves a current workout holding it. One
function, in `src/store/routes.rs`, moves a route in three places:

- **`ath migrate`.** Step 10 records version 3.2.0, then moves the route of each
  current, not deleted workout into recordings with the same points, instants, and
  UTC offsets, and saves a new workout revision without `route`. An Apple Health
  `Location`'s `altitude` and `speed`, and a GPX point's `ele` and `speed`, kept
  under the point's `supplied_fields`, become altitude and speed recordings. Each
  recording gets the import key the reader writes, from each of the workout's
  keys, so the next import of the same file matches it. Earlier revisions keep
  their points, and a deleted workout keeps its route. The new revision and records
  are written by the `ath` tool as a local write, and the database revision
  advances once more when anything moved. The preview's step description says so.
- **`ath import <package>`.** After a restore or a merge, in the same transaction,
  each current workout's route moves the same way. A restore whose package held a
  route advances the database revision once past the package's.
- **Every write.** A write that carries `route`, from `ath correct`, the protocol's
  `records.write`, or a host's record routes, is saved as sent and then moved in the
  same transaction. The written workout's result is its moved revision, and the
  recordings follow it.

Erasing a moved route's position recording still lists the workout whose earlier
revisions hold the points, under `also_holding_locations` (3.0.0 release gate 3).
A runner that runs only `010-version-3-2-0.sql` by hand keeps routes inside their
workouts, where they stay valid. `ath-host migrate` runs the SQL files on a host's
remote libSQL database, then moves the routes as one ordinary write. Tests:
`tests/routes_as_recordings.rs` and `host/tests/migrate.rs`.

## 5. `ath connect`, `ath disconnect`, `ath sync`, and a wider `ath pull` (spec section 6.4, D351–D356)

Three commands are new, and the root help lists them around `ath pull`:

- `ath connect <provider>` saves the athlete's own credentials in the password
  store and signs in: a Garmin Personal API key, which is checked before it is
  saved, or the client ID and secret of the athlete's own developer app for Polar,
  WHOOP, Withings, Ultrahuman, or Google Health. It reads no data and switches no
  scheduled pull on. `ath connect list` prints the sync table, and `ath connect
  status` each connection's state and scheduled pulls. Neither prints a secret.
- `ath disconnect <provider>` cancels the login at the provider, then deletes it
  here, and switches off that provider's scheduled pulls. Records already pulled
  stay. Where the provider gives no way to cancel a login (Garmin, Withings), or
  cannot be reached, it says so and still deletes the login here.
- `ath sync on <provider>`, `ath sync off <provider>`, and `ath sync status` manage
  scheduled pulls through the computer's own scheduler (D355).

`ath pull` changes:

- The argument is now `[provider]`, optional, and `--all` pulls every connected
  provider. `--from`, `--to`, and `-y, --yes` are new.
- Without `--date`, a pull reads every kind of data the provider serves, previews
  it, and writes it only with `--yes`. `--json` prints the report; with `--yes` it
  also writes. A provider that stops, such as one that asked to slow down three
  times, ends the command with exit status 1 after the other providers ran.
- `--date` is no longer required. `ath pull garmin --date <day>` keeps its 2.1.0
  behaviour, words, and output: one day, written at once. `--date` with another
  provider keeps the 2.1.0 refusal `pull currently reads garmin`.
- So the 2.1.0 probe `ath pull garmin` without `--date` no longer refuses a missing
  option. It looks for the database, and in a folder without one it refuses with
  `no athlete.ath.sqlite in <folder>`.

Tests: `tests/cli_connect.rs`, `tests/cli_pull.rs`, `tests/cli_inventory.rs`, and
`tests/cli_executable.rs`.
