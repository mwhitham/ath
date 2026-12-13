# ath command reference

Generated from the command definitions by `ATH_WRITE_GENERATED=1 cargo test --test generated`.
Do not edit by hand.
This is the text `ath <command> --help` prints, for every command, so an agent
can read the whole surface without a round trip.

Every command takes `--json` where output is meant for an agent. Commands that
write show a summary and ask once; `-y` answers yes in advance. Where `--dry-run`
is offered, it shows the write and writes nothing.

## Contents

- [ath](#ath)
- [ath init](#ath-init) — create a new athlete.ath.sqlite here, with the well-known benchmarks defined
- [ath skill](#ath-skill) — where the agent skill is installed, and whether each copy is current
- [ath skill install](#ath-skill-install) — copy the skill into .agents/skills and every harness folder here
- [ath migrate](#ath-migrate) — preview and apply a SQL schema migration after a verified backup
- [ath repair](#ath-repair) — repair typed-table JSON bytes left by npm 1.0.0 provider imports
- [ath import](#ath-import) — preview and import a package or an Apple Health, WHOOP, Oura, Garmin, or Strava export
- [ath conflicts](#ath-conflicts) — review and resolve the temporary conflicts from a package import
- [ath conflicts show](#ath-conflicts-show) — show complete local and imported values from the current conflict preview
- [ath conflicts resolve](#ath-conflicts-resolve) — choose the local, imported, or a corrected value for one conflict
- [ath export](#ath-export) — write a complete deterministic Athletic Standard JSON package
- [ath host](#ath-host) — keep a local copy of a record on a host, and work on it offline
- [ath host connect](#ath-host-connect) — sign in through the browser and download your record into a new local database
- [ath host sign-in](#ath-host-sign-in) — sign in to the host again through the browser
- [ath host sync](#ath-host-sync) — receive the host's changes, then send the changes made here
- [ath host status](#ath-host-status) — show the host, what waits to be sent, and records waiting for your choice
- [ath host resolve](#ath-host-resolve) — choose the version to keep of a record changed here and on the host
- [ath host disconnect](#ath-host-disconnect) — forget the host and its saved sign-in; the local copy stays as it is
- [ath host test-kit](#ath-host-test-kit) — check that a host lets the owner download the complete record at any time; exits 1 when it does not
- [ath log](#ath-log) — write one plain-text record or one validated structured batch
- [ath link](#ath-link) — attach a benchmark result to the workout session it happened in
- [ath correct](#ath-correct) — replace one record's complete data and retain its prior revision
- [ath delete](#ath-delete) — hide one current record while retaining its complete history
- [ath erase](#ath-erase) — permanently remove one record and every record that depends on it
- [ath check](#ath-check) — make sure the file still obeys every rule of the format
- [ath key](#ath-key) — save or show a gateway key — never stored in the athlete file
- [ath key set](#ath-key-set) — save a Vercel or OpenRouter key in the OS password store
- [ath key clear](#ath-key-clear) — delete the saved gateway key from the password store
- [ath models](#ath-models) — list live text models that can reason, or save your usual one
- [ath predict](#ath-predict) — predict a benchmark — needs a model in a bare terminal; --json is evidence
- [ath backtest](#ath-backtest) — replay history with one or more models — writes a report, not the athlete file
- [ath share](#ath-share) — not built yet — names the latest backtest report
- [ath grade](#ath-grade) — grade an existing prediction against an existing benchmark result
- [ath apply](#ath-apply) — run one calculation skill file on one record
- [ath connect](#ath-connect) — sign in to a provider with your own developer app or key, or list who syncs
- [ath connect garmin](#ath-connect-garmin) — save your own Garmin Personal API key and check it
- [ath connect polar](#ath-connect-polar) — sign in to Polar AccessLink with your own app's client ID and secret
- [ath connect whoop](#ath-connect-whoop) — sign in to WHOOP with your own app's client ID and secret
- [ath connect withings](#ath-connect-withings) — sign in to Withings with your own app; paste back the address the browser lands on
- [ath connect ultrahuman](#ath-connect-ultrahuman) — sign in to Ultrahuman with your own app's client ID and secret
- [ath connect google](#ath-connect-google) — sign in to the Google Health API with your own Google Cloud project's client
- [ath connect list](#ath-connect-list) — show which providers sync, how, what you need, and if not, why and who decided
- [ath connect status](#ath-connect-status) — show each connection and its scheduled pulls; no secret is printed
- [ath disconnect](#ath-disconnect) — cancel a provider login at the provider, then delete it here; your records stay
- [ath pull](#ath-pull) — get new data from a provider you connected; shows a preview, then writes with --yes
- [ath sync](#ath-sync) — pull a provider on a schedule with this computer's scheduler; off until you switch it on
- [ath sync on](#ath-sync-on) — after you confirm, pull a provider into this database every 6 hours
- [ath sync off](#ath-sync-off) — remove every scheduled pull of a provider from this computer
- [ath sync status](#ath-sync-status) — list every scheduled pull on this computer, each with its off switch
- [ath calculate](#ath-calculate) — run a named calculation without writing athlete data
- [ath series](#ath-series) — read a sample series back: one row per day, or the raw samples
- [ath recordings](#ath-recordings) — read a device recording's readings, or one quantity across recordings in a time range
- [ath stats](#ath-stats) — what is in the file: counts, date ranges, sources, and baselines
- [ath records](#ath-records) — find stable record IDs, inspect one record, and read its revision history
- [ath records list](#ath-records-list) — list current records in stable order
- [ath records show](#ath-records-show) — show one record, one revision, its history, or its links
- [ath lookup](#ath-lookup) — look up a reference to a record: available, changed since, deleted, erased, not found, or another database

## ath

```
Usage: ath [options] [command]

Athletic Standard — an open, local-first format for training and recovery data
that keeps measured signals apart from self-reported ones.

Options:
  -V, --version                               output the version number
  --update                                    install the latest ath with the tool that installed it, replace an older tool skill, and add skill files that are not already here
  -h, --help                                  display help for command

Set up:
  init [options]                              create a new athlete.ath.sqlite here, with the well-known benchmarks defined
  skill [options]                             where the agent skill is installed, and whether each copy is current
  migrate [options] [file]                    preview and apply a SQL schema migration after a verified backup
  repair [options] [file]                     repair typed-table JSON bytes left by npm 1.0.0 provider imports
  key [options]                               save or show a gateway key — never stored in the athlete file
  models [options]                            list live text models that can reason, or save your usual one

Get your data in:
  import [options] <path>                     preview and import a package or an Apple Health, WHOOP, Oura, Garmin, or Strava export
  conflicts                                   review and resolve the temporary conflicts from a package import
  export [options] <directory>                write a complete deterministic Athletic Standard JSON package
  host                                        keep a local copy of a record on a host, and work on it offline
  log [options] [entry...]                    write one plain-text record or one validated structured batch
  link [options] <result-id> <session-id>     attach a benchmark result to the workout session it happened in
  correct [options] <record-id>               replace one record's complete data and retain its prior revision
  delete [options] <record-id>                hide one current record while retaining its complete history
  erase [options] <record-id>                 permanently remove one record and every record that depends on it
  connect                                     sign in to a provider with your own developer app or key, or list who syncs
  disconnect [options] <provider>             cancel a provider login at the provider, then delete it here; your records stay
  pull [options] [provider]                   get new data from a provider you connected; shows a preview, then writes with --yes
  sync                                        pull a provider on a schedule with this computer's scheduler; off until you switch it on

Read your data:
  check [options] [file]                      make sure the file still obeys every rule of the format
  apply [options] <calculation>               run one calculation skill file on one record
  calculate [options] <operation> <quantity>  run a named calculation without writing athlete data
  series [options] <quantity>                 read a sample series back: one row per day, or the raw samples
  recordings [options] [recording]            read a device recording's readings, or one quantity across recordings in a time range
  stats [options] [file]                      what is in the file: counts, date ranges, sources, and baselines
  records                                     find stable record IDs, inspect one record, and read its revision history
  lookup [options] <reference>                look up a reference to a record: available, changed since, deleted, erased, not found, or another database

Predict and grade:
  predict [options] <benchmark>               predict a benchmark — needs a model in a bare terminal; --json is evidence
  backtest [options]                          replay history with one or more models — writes a report, not the athlete file
  share [options]                             not built yet — names the latest backtest report
  grade [options] <prediction-id>             grade an existing prediction against an existing benchmark result
```

## ath init

```
Usage: ath init [options]

create a new athlete.ath.sqlite here, with the well-known benchmarks defined

Options:
  --name <name>        your name, so the file says whose it is
  --birth-year <year>  birth year, which some readings are read against
  --sex <sex>          male | female, for the same reason
  --units <units>      metric | imperial — display only; stored values are
                       always metric (default: "metric")
  --timezone <name>    default IANA timezone for calendar views, such as
                       America/Chicago
  --file <path>        write somewhere other than the default name (default:
                       "athlete.ath.sqlite")
  -y, --yes            skip the questions and use the flags and defaults
  --empty              create no athlete records, for restoring a v1 package
  --no-skill           do not install the agent skill, even if an agent folder
                       is here
  --json               structured output, for an agent rather than a person
  -h, --help           display help for command

Examples:

  Answer three questions, then write the file:
    $ ath init

  Skip the questions:
    $ ath init -y --name "Sam Reyes" --birth-year 1991 --sex female

The file is created here, called athlete.ath.sqlite, with the well-known
benchmarks already defined. Nothing leaves your machine.

For a complete v1 package restore, create an empty destination:
    $ ath init -y --empty
    $ ath import ./saved-package
    $ ath import ./saved-package --yes

The agent skill is written to .agents/skills, which Claude Code, Cursor,
Codex, and Gemini CLI read, and into any of .claude, .cursor, .codex,
.gemini, or .github already here. An agent in this folder then knows how
to read and write the file. Pass --no-skill to skip that.
```

## ath skill

```
Usage: ath skill [options] [command]

where the agent skill is installed, and whether each copy is current

Options:
  --json                       structured output, for an agent rather than a
                               person
  -h, --help                   display help for command

Commands:
  install [options] [name...]  copy the skill into .agents/skills and every
                               harness folder here

Examples:

  Where the skills are installed:
    $ ath skill

  Upgrade ath. An older tool skill is replaced, and an unedited calculation
  skill is updated:
    $ ath --update

  Add skill files that are not already here, replace an older tool skill,
  and update an unedited calculation skill:
    $ ath skill install

  Install a coaching skill, which is installed only when named:
    $ ath skill install hyrox

A skill is a folder an agent reads. The tool skill teaches the file and the
commands. Each calculation skill runs one calculation. A coaching skill
plans and reviews training for one sport; it is installed only when you
name it.

ath init writes the tool and calculation skills to .agents/skills and into
any harness folder already here. An older copy of the tool skill or a
coaching skill is replaced, so the agent does not keep reading old
instructions. A calculation skill you never edited is updated to the
shipped method. One you edited is kept, and ath skill marks it edited.

Mapping files are copied into .agents/mappings when that copy is missing.
An installed mapping file is not replaced.
```

## ath skill install

```
Usage: ath skill install [options] [name...]

copy the skill into .agents/skills and every harness folder here

Arguments:
  name        install only these skills, such as a coaching skill: crossfit or
              hyrox

Options:
  --json      structured output, for an agent rather than a person
  -h, --help  display help for command
```

## ath migrate

```
Usage: ath migrate [options] [file]

preview and apply a SQL schema migration after a verified backup

Arguments:
  file                               the database to migrate (default: the one
                                     in this folder)

Options:
  --file <path>                      migrate a database other than the one in
                                     this folder
  --confirm-migration <database-id>  repeat the database ID exactly for
                                     non-interactive use
  -y, --yes                          apply the preview after reviewing it
  --dry-run                          show the preview and write nothing
  --json                             structured preview; never confirms the
                                     migration
  -h, --help                         display help for command

Examples:

  Preview the SQL schema migration plan:
    $ ath migrate

  Apply after reviewing the preview:
    $ ath migrate -y --confirm-migration <database-id>

  Return the preview as JSON for an agent:
    $ ath migrate --json

Migration never runs silently. A verified SQLite backup is created before the
first schema write. Non-interactive commands refuse an outdated database and
point here.
```

## ath repair

```
Usage: ath repair [options] [file]

repair typed-table JSON bytes left by npm 1.0.0 provider imports

Arguments:
  file                                    the database to repair (default: the one in this folder)

Options:
  --file <path>                           repair a database other than the one in this folder
  -y, --yes                               apply the repair after reviewing the preview
  --from-revision                         copy typed-table JSON from the current revision when bytes disagree in meaning
  --confirm-revision-align <database-id>  repeat the database ID exactly when using --from-revision
  --dry-run                               show how many records would change and write nothing
  --json                                  structured preview only
  -h, --help                              display help for command

Examples:

  Preview provider-encoding repair candidates:
    $ ath repair

  Apply key-order-only repair after npm 1.0.0 provider imports:
    $ ath repair -y

  Rebuild typed tables from the current revision when direct SQL changed values:
    $ ath repair -y --from-revision --confirm-revision-align <database-id>

Each confirmed repair creates a new verified SQLite backup. Failed attempts leave
that backup on disk for restore; retry creates another backup.
```

## ath import

```
Usage: ath import [options] <path>

preview and import a package or an Apple Health, WHOOP, Oura, Garmin, or Strava
export

Arguments:
  path              v1 package or supported provider export

Options:
  --mapping <name>  read a JSON file with a mapping file: a name in
                    .agents/mappings or mappings/, or a path
  --file <path>     import into a database other than the one in this folder
  -y, --yes         apply a conflict-free preview
  --json            structured preview; never confirms the write
  -h, --help        display help for command

Examples:

  Preview a complete v1 package:
    $ ath import ~/Backups/athletic-standard-export

  Apply it only after the preview has no conflicts:
    $ ath import ~/Backups/athletic-standard-export --yes

  Preview a provider export:
    $ ath import ~/Downloads/apple_health_export.zip
    $ ath import ~/Downloads/whoop-export
    $ ath import ~/Downloads/oura-export

  Read an Open Wearables JSON file with its mapping file:
    $ ath import ~/Downloads/open-wearables.json --mapping open-wearables
    $ ath import ~/Downloads/open-wearables.json --mapping open-wearables --yes

`--mapping` names a file in .agents/mappings, then one shipped in
mappings/, or takes a path. A mapped field becomes the typed value. Every
other field stays under the name it arrived with. The import lists each
object it left out and why.

The default is always a preview. `--json` is also only a preview and
never confirms a write. Provider rows keep separate Apple Health, WHOOP,
and Oura source routes. Repeating an unchanged export reports matching
records. A corrected provider row creates a retained revision.

For a v1 package, an empty database adopts the package database ID and
exact revision history. A database with the same ID can accept new
records and later revisions. Import never deletes a local record merely
because a package omits it. A different database ID is refused because
it may belong to another athlete. Unknown fields and records that v1 cannot
represent are listed in the preview and block the write. No flag discards them.
Athletic Standard 0.x JSON files are
prerelease formats and are not imported by v1.
```

## ath conflicts

```
Usage: ath conflicts [options] [command]

review and resolve the temporary conflicts from a package import

Options:
  -h, --help                     display help for command

Commands:
  show [options] [record-id]     show complete local and imported values from
                                 the current conflict preview
  resolve [options] <record-id>  choose the local, imported, or a corrected
                                 value for one conflict
  help [command]                 display help for command

Examples:

  Show complete local and imported values for every current conflict:
    $ ath conflicts show

  Keep the local record:
    $ ath conflicts resolve <record-id> --choice local

  Accept the imported record as a new local revision:
    $ ath conflicts resolve <record-id> --choice imported

  Supply a complete corrected data object as a new local revision:
    $ ath conflicts resolve <record-id> --choice corrected \
        --data '{"...":"..."}'

These commands change only a temporary conflict file. They do not change athlete
data. After every conflict has a choice, rerun the exact package import with
--yes. A changed package or database makes every saved choice stale.
```

## ath conflicts show

```
Usage: ath conflicts show [options] [record-id]

show complete local and imported values from the current conflict preview

Arguments:
  record-id      show one conflicting stable record ID

Options:
  --file <path>  read conflicts for a database other than the one in this folder
  --json         structured output
  -h, --help     display help for command
```

## ath conflicts resolve

```
Usage: ath conflicts resolve [options] <record-id>

choose the local, imported, or a corrected value for one conflict

Arguments:
  record-id          conflicting stable record ID

Options:
  --choice <choice>  local, imported, or corrected
  --data <json>      complete corrected data object; required with corrected
  --file <path>      resolve conflicts for a database other than the one in this
                     folder
  --json             structured output
  -h, --help         display help for command
```

## ath export

```
Usage: ath export [options] <directory>

write a complete deterministic Athletic Standard JSON package

Arguments:
  directory                  new directory to create for the package

Options:
  --exported-at <timestamp>  include this exact UTC export time in the manifest
  --share <access file>      write a shared copy with only what this access
                             description allows
  --file <path>              export a database other than the one in this folder
  --json                     structured command result
  -h, --help                 display help for command

Examples:

  Write a complete portable package:
    $ ath export ./athlete-backup

  Return the command result as JSON:
    $ ath export ./athlete-backup --json

SQLite remains the live record. The exported JSON package is a snapshot
and does not stay synchronized. The package includes complete current
records, retained revisions, deletions, dense samples, and permitted
attachments. The manifest is written last.

The export has no time by default, so two exports of the same database
revision are byte-identical. Supply a fixed --exported-at only when a
manifest time is needed.
```

## ath host

```
Usage: ath host [options] [command]

keep a local copy of a record on a host, and work on it offline

Options:
  -h, --help                     display help for command

Commands:
  connect [options] <url>        sign in through the browser and download your
                                 record into a new local database
  sign-in [options]              sign in to the host again through the browser
  sync [options]                 receive the host's changes, then send the
                                 changes made here
  status [options]               show the host, what waits to be sent, and
                                 records waiting for your choice
  resolve [options] <record-id>  choose the version to keep of a record changed
                                 here and on the host
  disconnect [options]           forget the host and its saved sign-in; the
                                 local copy stays as it is
  test-kit [options] <url>       check that a host lets the owner download the
                                 complete record at any time; exits 1 when it
                                 does not
  help [command]                 display help for command

Examples:

  Sign in through the browser and download your record into a new database:
    $ ath host connect https://records.example.org --client-id <app ID>

  Receive the host's changes, then send the changes made here:
    $ ath host sync

  See what waits to be sent, and records waiting for your choice:
    $ ath host status

  A record changed here and on the host waits until you choose. Keep the
  host's version, or keep the host's history with your version on top:
    $ ath host resolve <record-id> --keep host
    $ ath host resolve <record-id> --keep mine

  Check that a host lets you download the complete record at any time:
    $ ath host test-kit https://records.example.org --client-id <app ID>

Every other ath command works on the local copy, offline too. The sign-in is
kept in the computer's password store. For scripts, ATH_HOST_TOKEN can hold an
access token instead.
```

## ath host connect

```
Usage: ath host connect [options] <url>

sign in through the browser and download your record into a new local database

Arguments:
  url               the host's address, such as https://records.example.org

Options:
  --client-id <id>  the app ID the host's sign-in provider gave ath
  --athlete <id>    the record to download, when you own more than one on the
                    host
  --issuer <url>    the sign-in provider, when the host does not name the one to
                    use
  --to <path>       the new database file; athlete.ath.sqlite in this folder
                    unless named
  --json            structured output
  -h, --help        display help for command
```

## ath host sign-in

```
Usage: ath host sign-in [options]

sign in to the host again through the browser

Options:
  --file <path>  a connected database other than the one in this folder
  -h, --help     display help for command
```

## ath host sync

```
Usage: ath host sync [options]

receive the host's changes, then send the changes made here

Options:
  --file <path>  a connected database other than the one in this folder
  --json         structured output
  -h, --help     display help for command
```

## ath host status

```
Usage: ath host status [options]

show the host, what waits to be sent, and records waiting for your choice

Options:
  --file <path>  a connected database other than the one in this folder
  --json         structured output
  -h, --help     display help for command
```

## ath host resolve

```
Usage: ath host resolve [options] <record-id>

choose the version to keep of a record changed here and on the host

Arguments:
  record-id           the record waiting for your choice

Options:
  --keep <host|mine>  host keeps the host's version; mine keeps the host's
                      history with yours on top
  --file <path>       a connected database other than the one in this folder
  --json              structured output
  -h, --help          display help for command
```

## ath host disconnect

```
Usage: ath host disconnect [options]

forget the host and its saved sign-in; the local copy stays as it is

Options:
  --file <path>  a connected database other than the one in this folder
  -y, --yes      disconnect even when records wait for your choice
  --json         structured output
  -h, --help     display help for command
```

## ath host test-kit

```
Usage: ath host test-kit [options] <url>

check that a host lets the owner download the complete record at any time; exits
1 when it does not

Arguments:
  url               the host's address

Options:
  --athlete <id>    the record to check, when you own more than one on the host
  --client-id <id>  the app ID the host's sign-in provider gave ath
  --issuer <url>    the sign-in provider, when the host does not name the one to
                    use
  --write           also write one note and check that the next export holds it;
                    use a test record
  --json            structured report
  -h, --help        display help for command
```

## ath log

```
Usage: ath log [options] [entry...]

write one plain-text record or one validated structured batch

Arguments:
  entry                         the entry, unquoted. Leave it off to paste one,
                                ending with Ctrl-D

Options:
  --benchmark <name>            name the workout yourself, instead of naming it
                                after the day
  --at <timestamp>              exact UTC event time with milliseconds; defaults
                                to now
  --agent <name>                name the agent making a structured write
  --answer <question>=<answer>  answer a follow-up question from the preview;
                                pass once for each (default: [])
  --assume <question>=<answer>  an agent's assumption for an assumable question,
                                only when the athlete chose ask_none (default:
                                [])
  --attachment <path>           attach a PNG, JPEG, WebP, or PDF; pass more than
                                once for several files (default: [])
  --file <path>                 write to a file other than the one in this
                                folder
  -y, --yes                     write it without asking — for scripts, and when
                                you are sure
  --dry-run                     show what would be written, and write nothing
  --json                        structured preview for an agent; never confirms
                                the write
  -h, --help                    display help for command

Examples:

  A note, taken exactly as typed. No quotes needed:
    $ ath log slept badly, about 5 hours

  A manual measurement. Name RMSSD or SDNN rather than saying only HRV:
    $ ath log RMSSD 61 ms

  How something felt, with a rating:
    $ ath log sore quads 4/5

  A benchmark result:
    $ ath log Fran in 4:41 rx

  A photo attached to one athlete report:
    $ ath log Meal photo --attachment ./receipt.png

  A structured record from an agent. Run `ath log`, paste one record
  object or an array, and press Ctrl-D:
    $ ath log
    {"record_type":"goal","data":{"authorship":{...},"title":"Fran under 4:30"}}
    ^D

Plain text creates one record. A structured JSON array creates one
validated batch. The preview shows every stable ID and complete record
before one transaction writes anything. `--json` returns that preview
and never confirms a write. Pass `--yes` only after approval.

--attachment accepts PNG, JPEG, WebP, or PDF files up to 25 MiB. Pass it
more than once for several files. Exactly one athlete report or nutrition
entry in the batch owns them. No file is copied during a JSON preview.
```

## ath link

```
Usage: ath link [options] <result-id> <session-id>

attach a benchmark result to the workout session it happened in

Arguments:
  result-id            stable benchmark-result record ID
  session-id           stable workout-session record ID

Options:
  --revision <number>  current result revision from the preview
  --file <path>        change a database other than the one in this folder
  -y, --yes            write without asking after reviewing the preview
  --dry-run            show what would change and write nothing
  --json               structured preview; never confirms the write
  -h, --help           display help for command

Examples:

  Find the stable IDs and current result revision:
    $ ath records list --type benchmark_result
    $ ath records list --type workout_session

  Preview the link:
    $ ath link <result-id> <session-id> --revision 1 --json

  Write it after review:
    $ ath link <result-id> <session-id> --revision 1 --yes

The benchmark result owns this link. Linking creates a new revision of
that result. A stale --revision is refused rather than overwriting a
correction made after the preview.
```

## ath correct

```
Usage: ath correct [options] <record-id>

replace one record's complete data and retain its prior revision

Arguments:
  record-id            stable record ID

Options:
  --revision <number>  current revision from the preview
  --data <json>        complete replacement for the record's data object
  --agent <name>       name the agent making the correction
  --attachment <path>  attach a PNG, JPEG, WebP, or PDF; pass more than once for
                       several files (default: [])
  --file <path>        change a database other than the one in this folder
  -y, --yes            write without asking after reviewing the preview
  --dry-run            show what would change and write nothing
  --json               structured preview; never confirms the write
  -h, --help           display help for command

Examples:

  Read the current revision and complete data:
    $ ath records show <record-id> --history --json

  Preview a complete replacement:
    $ ath correct <record-id> --revision 2 --data '{"...":"..."}' --json

  Write after review:
    $ ath correct <record-id> --revision 2 --data '{"...":"..."}' --yes

Correction keeps the stable ID and complete earlier revisions. The
expected revision prevents a stale preview from overwriting newer data.
Use --attachment while correcting an athlete report or nutrition entry to
create and link a supported file in the same database revision.
```

## ath delete

```
Usage: ath delete [options] <record-id>

hide one current record while retaining its complete history

Arguments:
  record-id            stable record ID

Options:
  --revision <number>  current revision from the preview
  --file <path>        change a database other than the one in this folder
  -y, --yes            write without asking after reviewing the preview
  --dry-run            show what would change and write nothing
  --json               structured preview; never confirms the write
  -h, --help           display help for command

Examples:

  Preview a normal deletion:
    $ ath delete <record-id> --revision 2 --json

  Hide it from current views after review:
    $ ath delete <record-id> --revision 2 --yes

Normal deletion retains the complete record and revision history. Privacy
erasure is a different command because it removes values and cannot be
undone from the database.
```

## ath erase

```
Usage: ath erase [options] <record-id>

permanently remove one record and every record that depends on it

Arguments:
  record-id                      stable record ID to erase

Options:
  --revision <number>            current revision from the preview
  --reason <code>                one of: athlete_request, legal_requirement,
                                 recorded_in_error, other (default:
                                 "athlete_request")
  --confirm-erasure <record-id>  second confirmation: repeat the record ID
                                 exactly
  --file <path>                  change a database other than the one in this
                                 folder
  -y, --yes                      accept the first confirmation after reviewing
                                 the preview
  --dry-run                      show everything that would be erased and write
                                 nothing
  --json                         structured preview; never confirms the erasure
  -h, --help                     display help for command

Examples:

  Preview the record, every dependent record, and each attachment:
    $ ath erase <record-id> --revision 2 --json

  Permanently erase after reviewing that preview:
    $ ath erase <record-id> --revision 2 --yes \
        --confirm-erasure <record-id>

Erasure removes the current record, its revision history, records that
depend on it, and their attachment files. It leaves only value-free
markers saying which stable IDs were erased.

This cannot be undone from the database. Scripts need both --yes and an
exact --confirm-erasure value. Interactive use asks the same two
questions. `--json` and `--dry-run` never erase anything.
```

## ath check

```
Usage: ath check [options] [file]

make sure the file still obeys every rule of the format

Arguments:
  file               the file to check (default: the one in this folder)

Options:
  --file <path>      check a database other than the one in this folder
  --validate-export  also build and validate a temporary complete JSON package
  --json             structured output, for an agent rather than a person
  -h, --help         display help for command

Examples:

  Check the file in this folder:
    $ ath check

  Check one somewhere else:
    $ ath check ~/training/athlete.ath.sqlite

An error means the database breaks a rule of the format and says which rule.
A warning means something is worth knowing but the database is still valid.
The check covers SQLite integrity, schema versions, foreign keys, domain rules,
record relationships, revision chains, session ordering, and attachments.

Also build and validate a temporary complete JSON package:
    $ ath check --validate-export
```

## ath key

```
Usage: ath key [options] [command]

save or show a gateway key — never stored in the athlete file

Options:
  --json           structured output, for an agent rather than a person
  -h, --help       display help for command

Commands:
  set <gateway>    save a Vercel or OpenRouter key in the OS password store
  clear [gateway]  delete the saved gateway key from the password store

Examples:

  Save a Vercel or OpenRouter key in the computer's password store:
    $ ath key set vercel
    $ ath key set openrouter

  See which gateway is saved, not the key itself:
    $ ath key

  Delete it:
    $ ath key clear

There is no Athletic Standard subscription. A key is only for calling a
model from a bare terminal. Inside a harness you do not need one.

The key never goes in the athlete file. Agents read that file. If the
password store is missing, the command refuses. It will not write a
plaintext file. A key already in AI_GATEWAY_API_KEY or OPENROUTER_API_KEY
still works, for scripts.
```

## ath key set

```
Usage: ath key set [options] <gateway>

save a Vercel or OpenRouter key in the OS password store

Arguments:
  gateway     vercel or openrouter

Options:
  -h, --help  display help for command
```

## ath key clear

```
Usage: ath key clear [options] [gateway]

delete the saved gateway key from the password store

Arguments:
  gateway     vercel or openrouter; leave off to clear both

Options:
  -h, --help  display help for command
```

## ath models

```
Usage: ath models [options]

list live text models that can reason, or save your usual one

Options:
  --default <name>  save this model in athlete.ath.model next to the database,
                    for the next predict
  --gateway <name>  vercel or openrouter, when both keys are available
  --file <path>     the athlete file whose default to save
  --json            structured output, for an agent rather than a person
  -h, --help        display help for command

Examples:

  Every live text model that can reason, including open weights:
    $ ath models

  Save your usual model in athlete.ath.model next to athlete.ath.sqlite:
    $ ath models --default openai/gpt-oss-120b

Needs a gateway key. The list is fetched each time, so a new open-weight
model appears without a new ath. Image, audio, and embedding models are
out. We do not pick a favourite lab for you.
```

## ath predict

```
Usage: ath predict [options] <benchmark>

predict a benchmark — needs a model in a bare terminal; --json is evidence

Arguments:
  benchmark          the benchmark to predict, e.g. `fran`. See them all with
                     `ath stats`

Options:
  --model <name>     the model for this run. See them with `ath models`
  --gateway <name>   vercel or openrouter, when both keys are available
  --as-of <time>     historical day (YYYY-MM-DD) or exact UTC timestamp
  --timezone <name>  IANA timezone when --as-of is a calendar day
  --file <path>      read a file other than the one in this folder
  -y, --yes          write the prediction without asking
  --dry-run          show the prediction, and write nothing
  --json             evidence for a harness, not a prediction
  -h, --help         display help for command

Examples:

  Predict Fran. Needs a gateway key in a bare terminal:
    $ ath models
    $ ath predict fran --model qwen/qwen3-235b-a22b

  Save a usual model, then predict without naming it:
    $ ath models --default openai/gpt-oss-120b
    $ ath predict fran

  Evidence for a harness, not a prediction. No key needed:
    $ ath predict fran --json

A prediction needs a model. In Claude Code, Cursor, or Codex the model
is already there: pull evidence with --json, reason, write with
`ath log`. In a bare terminal this command calls the model you chose,
prints the number, and asks once before writing.

--as-of hides everything after that day and does not write. Replaying
the past is `ath backtest`.
```

## ath backtest

```
Usage: ath backtest [options]

replay history with one or more models — writes a report, not the athlete file

Options:
  -m, --model <name>  a model to run; pass more than once to compare (default:
                      [])
  --all               run every live text model that can reason, after showing
                      the count
  --gateway <name>    vercel or openrouter, when both keys are available
  --file <path>       read a file other than the one in this folder
  -y, --yes           do not ask before a long --all run
  --json              structured output, for an agent rather than a person
  -h, --help          display help for command

Examples:

  Replay history with the models you name:
    $ ath backtest --model qwen/qwen3-235b-a22b --model openai/gpt-oss-120b

  Every live text model that can reason, after showing the count:
    $ ath backtest --all

A prediction needs a model, so a key is required. No key → refuse. In a
harness, daily predictions use the harness model; this command is for
comparing models on a history you already have.

A result is replayed only when an earlier result on the same benchmark
exists. Evidence is as of the day before. The athlete file is not
written. The report's summary is the later share payload.
```

## ath share

```
Usage: ath share [options]

not built yet — names the latest backtest report

Options:
  --file <path>  look next to a file other than the one in this folder
  --json         structured output, for an agent rather than a person
  -h, --help     display help for command

Examples:

  Name the latest backtest report:
    $ ath share

Not built yet. The shareable part of a backtest is the summary in the
report file this names.
```

## ath grade

```
Usage: ath grade [options] <prediction-id>

grade an existing prediction against an existing benchmark result

Arguments:
  prediction-id                    stable prediction record ID

Options:
  --result <record-id>             stable benchmark-result record ID
  --calculation-version <version>  grade calculation version (default:
                                   "prediction-grade-v1")
  --file <path>                    change a database other than the one in this
                                   folder
  -y, --yes                        write without asking after reviewing the
                                   preview
  --dry-run                        show what would be written, and write nothing
  --json                           structured preview; never confirms the write
  -h, --help                       display help for command

Examples:

  Find the prediction and result IDs:
    $ ath records list --type prediction
    $ ath records list --type benchmark_result

  Preview the exact link and grade:
    $ ath grade <prediction-id> --result <result-id> --json

  Write after review:
    $ ath grade <prediction-id> --result <result-id> --yes

`ath grade` never logs a result. It grades two records that already
exist. It creates a stable prediction-result link when needed and saves
the deterministic arithmetic against exact revisions.

A result inside the prediction's stated range is a hit. Anything else is
a miss. A prediction error analysis is a separate authored record written
through structured `ath log`, not through a grade flag.
```

## ath apply

```
Usage: ath apply [options] <calculation>

run one calculation skill file on one record

Arguments:
  calculation           calculation file name, such as heart-rate-zones

Options:
  --record <id>         the one record to use; a threshold method that reads a
                        window of workouts takes none
  --set <name>=<value>  a parameter of a threshold method, such as
                        sport=cycling; pass once for each (default: [])
  --save                preview the calculation_result this result would save
  -y, --yes             with --save: save it
  --file <path>         read a database other than the one in this folder
  --json                structured result
  -h, --help            display help for command

Examples:

  Run the shipped heart-rate zones calculation on one workout:
    $ ath apply heart-rate-zones --record 018f6b2a-6c3a-7c2e-8f1a-6a0d9e2b7c31

  Run the same calculation on a different device's record:
    $ ath apply heart-rate-zones --record 018f6b2a-6c3a-7c2e-8f1a-6a0d9e2b7c32

The calculation file lives in the skill folder. Edit that file to change
the zones. The result names the file, the record, and the fields it read.
```

## ath connect

```
Usage: ath connect [options] [command]

sign in to a provider with your own developer app or key, or list who syncs

Options:
  -h, --help            display help for command

Commands:
  garmin [options]      save your own Garmin Personal API key and check it
  polar [options]       sign in to Polar AccessLink with your own app's client
                        ID and secret
  whoop [options]       sign in to WHOOP with your own app's client ID and
                        secret
  withings [options]    sign in to Withings with your own app; paste back the
                        address the browser lands on
  ultrahuman [options]  sign in to Ultrahuman with your own app's client ID and
                        secret
  google [options]      sign in to the Google Health API with your own Google
                        Cloud project's client
  list [options]        show which providers sync, how, what you need, and if
                        not, why and who decided
  status [options]      show each connection and its scheduled pulls; no secret
                        is printed
  help [command]        display help for command

Examples:

  See which providers sync, how, what you need, and if not, why:
    $ ath connect list

  Save your own Garmin Personal API key:
    $ ath connect garmin

  Sign in to Polar with your own developer app. Register the redirect
  address http://127.0.0.1:48120/callback with the app first:
    $ ath connect polar --client-id <your client ID>

  Withings refuses local addresses. Register an HTTPS address you control,
  then paste back the address the browser lands on:
    $ ath connect withings --client-id <your client ID> --redirect-uri https://example.org/back

  See each connection and its scheduled pulls:
    $ ath connect status

The client secret is asked for without showing it. Logins stay in the
computer's password store, never in the athlete file. Connecting reads
nothing; run ath pull <provider> to read new data.
```

## ath connect garmin

```
Usage: ath connect garmin [options]

save your own Garmin Personal API key and check it

Options:
  --json      structured output
  -h, --help  display help for command
```

## ath connect polar

```
Usage: ath connect polar [options]

sign in to Polar AccessLink with your own app's client ID and secret

Options:
  --client-id <id>      the client ID of your own developer app
  --redirect-uri <url>  the HTTPS address you registered, for a provider that
                        refuses local addresses
  --json                structured output
  -h, --help            display help for command
```

## ath connect whoop

```
Usage: ath connect whoop [options]

sign in to WHOOP with your own app's client ID and secret

Options:
  --client-id <id>      the client ID of your own developer app
  --redirect-uri <url>  the HTTPS address you registered, for a provider that
                        refuses local addresses
  --json                structured output
  -h, --help            display help for command
```

## ath connect withings

```
Usage: ath connect withings [options]

sign in to Withings with your own app; paste back the address the browser lands
on

Options:
  --client-id <id>      the client ID of your own developer app
  --redirect-uri <url>  the HTTPS address you registered, for a provider that
                        refuses local addresses
  --json                structured output
  -h, --help            display help for command
```

## ath connect ultrahuman

```
Usage: ath connect ultrahuman [options]

sign in to Ultrahuman with your own app's client ID and secret

Options:
  --client-id <id>      the client ID of your own developer app
  --redirect-uri <url>  the HTTPS address you registered, for a provider that
                        refuses local addresses
  --json                structured output
  -h, --help            display help for command
```

## ath connect google

```
Usage: ath connect google [options]

sign in to the Google Health API with your own Google Cloud project's client

Options:
  --client-id <id>      the client ID of your own developer app
  --redirect-uri <url>  the HTTPS address you registered, for a provider that
                        refuses local addresses
  --json                structured output
  -h, --help            display help for command
```

## ath connect list

```
Usage: ath connect list [options]

show which providers sync, how, what you need, and if not, why and who decided

Options:
  --json      structured output
  -h, --help  display help for command
```

## ath connect status

```
Usage: ath connect status [options]

show each connection and its scheduled pulls; no secret is printed

Options:
  --json      structured output
  -h, --help  display help for command
```

## ath disconnect

```
Usage: ath disconnect [options] <provider>

cancel a provider login at the provider, then delete it here; your records stay

Arguments:
  provider    garmin, polar, whoop, withings, ultrahuman, or google

Options:
  --json      structured output
  -h, --help  display help for command
```

## ath pull

```
Usage: ath pull [options] [provider]

get new data from a provider you connected; shows a preview, then writes with
--yes

Arguments:
  provider          the provider to read from: garmin, polar, whoop, withings,
                    ultrahuman, or google

Options:
  --all             read from every provider you connected
  --from <day>      the first day to read, such as 2026-01-31; without it, 3
                    days before your newest record from this provider
  --to <day>        the last day to read, such as 2026-01-31; without it, today
  --date <day>      Garmin only: read one day the way version 2.1.0 did, and
                    write it at once, with no preview
  --base-url <url>  with --date: the Garmin address to read from, for a test
                    server
  --file <path>     write into a record other than the one in this folder
  -y, --yes         write what the preview shows
  --json            print the result as JSON, for an agent or a script
  -h, --help        display help for command

Examples:

  See what Polar has that your record does not, then write it:
    $ ath pull polar
    $ ath pull polar --yes

  Read only the days you choose from WHOOP:
    $ ath pull whoop --from 2026-01-01 --to 2026-01-31 --yes

  Read from every provider you connected:
    $ ath pull --all --yes

  Read one day from Garmin the way version 2.1.0 did:
    $ ath key set garmin
    $ ath pull garmin --date 2026-01-02

The first pull reads the last 90 days, or less where the provider keeps
less. Each later pull starts 3 days before your newest record from that
provider. That way a late night, or sleep the provider scores again, still
arrives. A reading that arrives twice is matched with the one you have, not
stored twice. Keys and sign-ins stay in your computer's password store, and
ATH never prints them.
```

## ath sync

```
Usage: ath sync [options] [command]

pull a provider on a schedule with this computer's scheduler; off until you
switch it on

Options:
  -h, --help                display help for command

Commands:
  on [options] <provider>   after you confirm, pull a provider into this
                            database every 6 hours
  off [options] <provider>  remove every scheduled pull of a provider from this
                            computer
  status [options]          list every scheduled pull on this computer, each
                            with its off switch
  help [command]            display help for command

Examples:

  Pull Polar into this folder's database every 6 hours, after you confirm:
    $ ath sync on polar

  See every scheduled pull on this computer, each with its off switch:
    $ ath sync status

  Switch Polar's scheduled pulls off:
    $ ath sync off polar

Scheduled pulls are off until you switch them on, one provider at a time.
Nothing else switches them on: not ath connect, not ath pull, not an import.
They run through this computer's own scheduler (launchd, a systemd user
timer, or Task Scheduler), where you can also see and remove them. They are
refused while a sync service fetches the same provider for this record.
```

## ath sync on

```
Usage: ath sync on [options] <provider>

after you confirm, pull a provider into this database every 6 hours

Arguments:
  provider       garmin, polar, whoop, withings, ultrahuman, or google

Options:
  --file <path>  a database other than the one in this folder
  -y, --yes      switch it on without asking, after reading what it does
  --json         structured output
  -h, --help     display help for command
```

## ath sync off

```
Usage: ath sync off [options] <provider>

remove every scheduled pull of a provider from this computer

Arguments:
  provider    garmin, polar, whoop, withings, ultrahuman, or google

Options:
  --json      structured output
  -h, --help  display help for command
```

## ath sync status

```
Usage: ath sync status [options]

list every scheduled pull on this computer, each with its off switch

Options:
  --json      structured output
  -h, --help  display help for command
```

## ath calculate

```
Usage: ath calculate [options] <operation> <quantity>

run a named calculation without writing athlete data

Arguments:
  operation                    one of: summary, baseline, trend, coverage,
                               compare-sources, correlation, workout-drift,
                               provider-period-summary
  quantity                     measurement quantity, provider metric, or summary
                               type

Options:
  --record-kind <kind>         one of: measurement, provider-score,
                               provider-summary, session-summary (default:
                               "measurement")
  --period-type <type>         provider period type; required for
                               provider-period-summary
  --source <id>                use one source only
  --compare-source <id>        second source for compare-sources or correlation
  --other-quantity <quantity>  second quantity for correlation
  --session <record-id>        workout session for workout-drift
  --from <time>                earliest day (YYYY-MM-DD) or exact UTC timestamp
  --to <time>                  latest day (YYYY-MM-DD) or exact UTC timestamp
  --timezone <name>            IANA timezone for calendar operations
  --group <period>             none, day, week, or month (default: "none")
  --file <path>                read a database other than the one in this folder
  --json                       structured calculation receipt
  -h, --help                   display help for command

Examples:

  A 90-day baseline, kept separate for each source:
    $ ath calculate baseline hrv_rmssd --from 2026-07-01 --to 2026-09-28

  Daily totals in an explicit calendar timezone:
    $ ath calculate summary steps --group day --from 2026-09-01 \
        --to 2026-09-30 --timezone America/Chicago

  Compare two sources without pooling them:
    $ ath calculate compare-sources resting_heart_rate \
        --source <source-id> --compare-source <other-source-id>

  Correlate same-day means:
    $ ath calculate correlation hrv_rmssd --other-quantity resting_heart_rate \
        --source <source-id> --timezone America/Chicago

  Baseline WHOOP recovery scores that have an absolute source time:
    $ ath calculate baseline recovery --record-kind provider-score

  Summarize Oura readiness by Oura's own assigned day:
    $ ath calculate provider-period-summary readiness \
        --record-kind provider-score --period-type oura_day_unspecified

Named operations are summary, baseline, trend, coverage, compare-sources,
correlation, workout-drift, and provider-period-summary. The provider-period
operation requires --period-type and never turns that period into a calendar day.

Record kinds are measurement, provider-score, provider-summary, and
session-summary. Measurement is the default. Naming the kind keeps measurements,
scores, and source-reported totals separate even when their names are similar.

The result names its method, exact record revisions, exclusions, sources, date
range, and timezone or provider period when one was used.

Manual sources never enter these device calculations. Different sources,
RMSSD and SDNN, temperature types, and distance types are never pooled.
```

## ath series

```
Usage: ath series [options] <quantity>

read a sample series back: one row per day, or the raw samples

Arguments:
  quantity           one of: heart_rate, hrv_beats, ecg_beats, hrv_sdnn,
                     respiratory_rate, oxygen_saturation, steps, active_energy,
                     distance_walking_running, distance_cycling,
                     distance_swimming, running_speed, running_power,
                     running_stride_length, running_vertical_oscillation,
                     running_ground_contact_time, physical_effort, basal_energy,
                     exercise_time, flights_climbed, walking_speed,
                     walking_step_length, walking_asymmetry_percentage,
                     time_in_daylight

Options:
  --from <time>      earliest day (YYYY-MM-DD) or exact UTC timestamp
  --to <time>        latest day (YYYY-MM-DD) or exact UTC timestamp
  --source <id>      one source only, for when two measured the same thing —
                     `ath stats` lists the ids
  --timezone <name>  IANA timezone for calendar days; uses the athlete profile
                     when omitted
  --limit <count>    maximum samples to read (default: 10000)
  --raw              every sample, rather than one row per day
  --json             structured output, for an agent rather than a person
  --file <path>      read a file other than the one in this folder
  -h, --help         display help for command

Examples:

  One row per day:
    $ ath series heart_rate

  A window, and one device:
    $ ath series hrv_beats --from 2026-08-01 --to 2026-08-31 --source whoop-1

  Every sample, not a daily summary:
    $ ath series heart_rate --raw --from 2026-08-14 --to 2026-08-14

Calendar days use the timezone saved in the athlete profile. Pass a different
one explicitly when needed:
    $ ath series heart_rate --from 2026-08-14 --to 2026-08-14 --timezone America/Denver

Dense samples live in SQLite. This command reads them without replacing the
provider summaries that may describe the same workout or night. `ath stats`
lists which series exist.
```

## ath recordings

```
Usage: ath recordings [options] [recording]

read a device recording's readings, or one quantity across recordings in a time
range

Arguments:
  recording              a device_recording record ID — `ath records list --type
                         device_recording` lists them

Options:
  --quantity <quantity>  one of: heart_rate, power, cadence, speed, distance,
                         altitude, temperature, position; required without a
                         recording ID
  --from <time>          earliest day (YYYY-MM-DD) or exact UTC timestamp
  --to <time>            latest day (YYYY-MM-DD) or exact UTC timestamp
  --timezone <name>      IANA timezone for calendar days; uses the athlete
                         profile when omitted
  --revision <number>    read an earlier revision of the recording
  --limit <count>        maximum readings to read (default: 100000)
  --json                 structured output, for an agent rather than a person
  --file <path>          read a file other than the one in this folder
  -h, --help             display help for command

Examples:

  Every reading of one recording:
    $ ath recordings rec_01J9Z8Q4R2D5W6X7Y8Z9A0B1C2

  One minute of it:
    $ ath recordings rec_01J9Z8Q4R2D5W6X7Y8Z9A0B1C2 --from 2026-08-14T07:12:00.000Z --to 2026-08-14T07:12:59.999Z

  The readings as they were before a correction:
    $ ath recordings rec_01J9Z8Q4R2D5W6X7Y8Z9A0B1C2 --revision 1

  Power across every recording in a range:
    $ ath recordings --quantity power --from 2026-08-01 --to 2026-08-31

A device recording keeps one quantity from one device, such as heart rate
every second through a ride. Its readings are stored in blocks of a fixed
window, so a range read opens only the blocks that touch the range.
`ath records list --type device_recording` lists the recordings.
```

## ath stats

```
Usage: ath stats [options] [file]

what is in the file: counts, date ranges, sources, and baselines

Arguments:
  file           the file to summarize (default: the one in this folder)

Options:
  --file <path>  summarize a database other than the one in this folder
  --json         structured output, for an agent rather than a person
  -h, --help     display help for command

Examples:

  What is in the file, and where it came from:
    $ ath stats

  As data, for an agent:
    $ ath stats --json

Baselines are listed per source and never averaged across them, because
two devices measuring one thing give two answers. Each carries how many
observations it rests on, over what days, and the rule used.

Each source also lists the devices seen writing under it, with the days
each one covered — which is where a replaced watch becomes visible.

Predictions are counted by who made them, so you can see which agent and
model has actually been right about you.
```

## ath records

```
Usage: ath records [options] [command]

find stable record IDs, inspect one record, and read its revision history

Options:
  -h, --help                  display help for command

Commands:
  list [options]              list current records in stable order
  show [options] <record-id>  show one record, one revision, its history, or its
                              links
  help [command]              display help for command

Examples:

  Find stable IDs for all current records:
    $ ath records list

  List only predictions:
    $ ath records list --type prediction

  Show one record and its complete revision timeline:
    $ ath records show 01890f3e-e7d3-7cc0-88c8-000000000010 --history

  Show the records it links to and the records that link to it:
    $ ath records show 01890f3e-e7d3-7cc0-88c8-000000000010 --links

`ath records list` is for finding stable IDs. `ath records show` reads one
logical record, a named revision, its history, and its links. Use `ath stats`
for the fixed overview and `ath series` for dense samples.
```

## ath records list

```
Usage: ath records list [options]

list current records in stable order

Options:
  --type <record-type>  show one record type
  --include-deleted     include records hidden by a normal deletion
  --limit <count>       maximum records to return (default: 100)
  --file <path>         read a database other than the one in this folder
  --json                structured output, for an agent rather than a person
  -h, --help            display help for command
```

## ath records show

```
Usage: ath records show [options] <record-id>

show one record, one revision, its history, or its links

Arguments:
  record-id            stable UUIDv7 record ID

Options:
  --revision <number>  show this retained revision
  --history            include the revision timeline
  --links              include incoming and outgoing record links
  --file <path>        read a database other than the one in this folder
  --json               structured output, for an agent rather than a person
  -h, --help           display help for command
```

## ath lookup

```
Usage: ath lookup [options] <reference>

look up a reference to a record: available, changed since, deleted, erased, not
found, or another database

Arguments:
  reference      athleticstandard:<database_id>/<record_id>@<revision>, or a
                 record ID in this database, with @<revision> if wanted

Options:
  --json         structured output, for an agent rather than a person
  --file <path>  read a file other than the one in this folder
  -h, --help     display help for command

Examples:

  The reference to a record's current revision, and whether it is available:
    $ ath lookup 01890f3e-e7d3-7cc0-88c8-000000000024

  A reference someone else wrote, such as one in a coach's note:
    $ ath lookup athleticstandard:01890f3e-e7d3-7cc0-88c8-000000000001/01890f3e-e7d3-7cc0-88c8-000000000024@1

A reference names a database, a record, and a revision. The answer is
available, changed since, deleted, erased, not found, or another database.
Nothing checks a reference that crosses databases, so look it up before you
rely on it.
```
