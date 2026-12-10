# Upgrading to 3.2.0

Version 3.2.0 keeps every GPS route as a position recording, moves the routes a
database already holds into recordings, and adds data categories and access
permissions. The plan and its decisions are in
[build-history/v3.2.0](https://github.com/mwhitham/ath/blob/main/build-history/v3.2.0/spec.md).

3.2.0 is a minor version (D290, D337). It removes and refuses nothing: every 3.1.0
record, package, and database stays valid, and `workout_session.route` stays in the
format.

## The program

Check what you have with `ath --version`.

- From 3.x, run `ath --update`. It updates `ath` with the tool that installed it, and
  replaces the tool skill and any calculation skill you never edited.
- From an earlier version, run `npm install -g athleticstandard@latest`, then
  `ath skill install` in each folder that has agent skills.

## A database

A 3.1.0 database is at SQL schema step 9; 3.2.0 writes step 10. An older database
goes through each step it is missing, in the same run. `ath` refuses to write to an
older database until it is migrated.

First look at the plan. It names the steps, the backup it will make, and the
database ID:

```sh
ath migrate
```

Then apply it. At a terminal, `ath migrate --yes` asks you to type the database ID.
In a script, give it:

```sh
ath migrate --yes --confirm-migration <database-id>
```

It makes a verified backup beside the database, then migrates in one transaction.
Step 10 records the version and changes no table. In the same transaction it moves
each stored route into recordings, as the next section says. Then check it:

```sh
ath check
```

A 3.1.0 program refuses a step-10 database and asks for an update, because the SQL
step is newer. To go back, put the backup that `ath migrate` named in place of the
database.

A 3.1.0 or older package restores into a new, empty 3.2.0 database:

```sh
ath init --yes --empty
ath import <package> --yes
```

## Routes

From 3.2.0 every GPS route is a `position` device recording linked to its workout
(D349). When the points have altitude, speed, or distance, each becomes its own
recording. A recording keeps each point's instant, and its `input_start_timestamp`
keeps the time text and UTC offset of its first point. When the offset changes
inside a route, such as when daylight saving time ends during a run, each offset
gets recordings of its own.

### Imports

Apple Health, Garmin GPX and activity JSON, Strava GPX, and FIT routes all become
recordings. The same points are kept as before, and a route file is found the same
way.

- A point's course, accuracy, and satellite values are not recording quantities.
  The import counts them as left out. An Apple Health preview lists them under
  "route point values that no recording holds". A Garmin or Strava report adds a
  left-out line for the file.
- The kilometre splits and the elevation gain are worked out from the position and
  altitude readings (D351). An Apple Health workout gets them from its route files,
  as before. A Garmin, Strava, or FIT workout now gets them too: the splits when it
  has no laps, and the climb when the source states none. Its
  `field_basis.route_summaries` is then `calculated_on_import`.
- `route_points_stored` in a preview counts the route's position readings.

[cli-changes](https://github.com/mwhitham/ath/blob/main/build-history/v3.2.0/appendix/cli-changes.md), change 3, lists
every difference in the import output.

### Routes you already have

A route stored inside a workout moves into recordings in three places, all with the
same points, instants, and offsets (D350):

- **`ath migrate`.** Step 10 moves the route of each current, not deleted workout.
  An Apple Health `Location`'s `altitude` and `speed`, kept with each point, become
  altitude and speed recordings. The workout gets a new revision without `route`,
  written by the `ath` tool.
- **`ath import <package>`.** A package from before 3.2.0 moves its routes after the
  restore or merge, in the same transaction.
- **Any write.** A write that carries `route`, from `ath correct`, a program that
  uses the npm client's `writeRecords`, or a host, is saved as sent and then moved
  in the same write.

What stays:

- The workout's earlier revisions keep their points as history. A deleted workout
  keeps its route.
- Each recording gets the import key the readers write, so importing the same
  export again matches the recordings instead of adding new ones. A Garmin or
  Strava route stored before 3.2.0 kept no UTC offset text or altitude, so the
  next import of its file corrects the recording with them.
- Erasing a route's position recording names the workout whose earlier revisions
  still hold the points, under `also_holding_locations`. Erase it as well to remove
  every coordinate.

To read a route, use `ath recordings <recording-id>`, or `ath recordings --quantity
position --from <time> --to <time>` across every recording.

### Direct SQL and hosts

The step-10 move needs the program's block encoding, so it is not in
`spec/sql/migrations/010-version-3-2-0.sql`. A runner that runs only that file
leaves routes inside their workouts, where they stay valid. `ath-host migrate`
moves a host's local database files with `ath migrate`, so their routes move. On a
host's remote libSQL database it runs the SQL files on the server, then moves the
routes as one ordinary write, which reaches the server the way every remote write
does.

## Access permissions

[hosting.md](hosting.md) describes the new data categories and access permissions.
