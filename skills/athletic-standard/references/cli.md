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
- [ath init](#ath-init) — create your record, the file `athlete.ath.sqlite`, in this folder, with well-known benchmark workouts such as Fran already defined
- [ath skill](#ath-skill) — show where the agent skills are installed here, and whether each copy is up to date; a skill is a folder of instructions an AI agent reads
- [ath skill install](#ath-skill-install) — copy the skills into `.agents/skills`, and into each AI agent's folder here, such as `.claude`
- [ath key](#ath-key) — save or show your keys: an AI gateway key to call a model, or your Garmin Personal API key; keys stay in your password store, never in your record
- [ath key set](#ath-key-set) — save a key in your computer's password store: a Vercel or OpenRouter gateway key, or your Garmin Personal API key
- [ath key clear](#ath-key-clear) — delete a saved AI gateway key from your computer's password store
- [ath models](#ath-models) — list the AI models your gateway offers that can reason through a prediction, or save the one `ath predict` uses
- [ath mcp](#ath-mcp) — use your record from an AI app, such as Claude Code, Codex, Claude, or ChatGPT, through MCP, the Model Context Protocol that AI apps use to call other programs
- [ath mcp install](#ath-mcp-install) — set up the connector in AI apps on this computer, such as Claude Code, and choose their access and record
- [ath mcp status](#ath-mcp-status) — show which AI apps have the connector, the record and access each uses, and any link to a hosted connector
- [ath mcp access](#ath-mcp-access) — show or change what your AI apps may see and do: full access, read only, or only the kinds of data you choose
- [ath mcp remove](#ath-mcp-remove) — take the connector out of AI apps; your record stays as it is
- [ath mcp serve](#ath-mcp-serve) — run the connector for one AI app; the app starts it and talks to it, so you do not run it yourself
- [ath mcp link](#ath-mcp-link) — link this computer to a hosted connector, so Claude, or ChatGPT on the web, can use your record while this computer is on; a login item starts the link each time you log in
- [ath mcp unlink](#ath-mcp-unlink) — end this computer's link to a hosted connector, and remove its sign-in and its login item; your record stays as it is
- [ath import](#ath-import) — add data from an Apple Health, WHOOP, Oura, Garmin, or Strava export, or restore a package from `ath export`; shows a preview, then writes with `--yes`
- [ath connect](#ath-connect) — connect to a provider, such as Polar or WHOOP, with your own developer app or key, so `ath pull` can read your data; or list the providers
- [ath connect garmin](#ath-connect-garmin) — save your own Garmin Personal API key, after checking that it works
- [ath connect polar](#ath-connect-polar) — sign in to Polar AccessLink, Polar's data service, with your own app's client ID and secret
- [ath connect whoop](#ath-connect-whoop) — sign in to WHOOP with your own app's client ID and secret
- [ath connect withings](#ath-connect-withings) — sign in to Withings with your own app's client ID and secret, then paste back the address the browser ends on
- [ath connect ultrahuman](#ath-connect-ultrahuman) — sign in to Ultrahuman with your own app's client ID and secret
- [ath connect google](#ath-connect-google) — sign in to the Google Health API with the client ID and secret of your own Google Cloud project
- [ath connect list](#ath-connect-list) — show each provider: whether `ath` can read from it, how, and what you need; and if not, why, and whose decision it was
- [ath connect status](#ath-connect-status) — show each provider you connected and its scheduled pulls; it never prints a key or a secret
- [ath disconnect](#ath-disconnect) — cancel your login at a provider, delete it from this computer, and stop its scheduled pulls; the data you already pulled stays
- [ath pull](#ath-pull) — get new data from a provider you connected; shows a preview, then writes with `--yes`
- [ath sync](#ath-sync) — pull new data from a provider every 6 hours, through this computer's scheduler; it stays off until you switch it on
- [ath sync on](#ath-sync-on) — after you confirm, pull new data from a provider into this record every 6 hours
- [ath sync off](#ath-sync-off) — remove every scheduled pull of a provider from this computer
- [ath sync status](#ath-sync-status) — list every scheduled pull on this computer, with the command that switches each one off
- [ath log](#ath-log) — add a workout result, a reading, or a note to your record, in your own words or as JSON from an agent
- [ath link](#ath-link) — connect a benchmark result, such as your Fran time, to the workout session it happened in
- [ath stats](#ath-stats) — show what your record holds: how many records of each type, the days they cover, where they came from, and your baselines
- [ath series](#ath-series) — show the readings a device takes many times a day, such as heart rate: one row per day, or every reading with `--raw`
- [ath recordings](#ath-recordings) — show the readings of a device recording, such as heart rate every second of a ride, or one kind of reading across recordings
- [ath records](#ath-records) — list your records and their IDs, or show one record and every earlier version of it
- [ath records list](#ath-records-list) — list the current records with their IDs, in the order they were saved
- [ath records show](#ath-records-show) — show one record, an earlier version of it, its history, or the records it links to
- [ath lookup](#ath-lookup) — check where a reference to a record leads: available, changed since, deleted, erased, not found, or another database
- [ath check](#ath-check) — check that your record still follows every rule of the Athletic Standard format
- [ath apply](#ath-apply) — run one calculation skill, such as `heart-rate-zones`, on your data; a calculation skill is an installed file that describes one calculation
- [ath calculate](#ath-calculate) — run a built-in calculation on your readings, such as a baseline or a trend; it changes nothing in your record
- [ath predict](#ath-predict) — predict your next result on a benchmark, a named workout such as Fran; `--json` prints the evidence for your AI agent instead
- [ath grade](#ath-grade) — score a saved prediction against a benchmark result you logged; a result inside the predicted range is a hit
- [ath backtest](#ath-backtest) — test AI models on your past results, each predicting results you already have; writes a report file and leaves your record as it is
- [ath share](#ath-share) — not built yet; for now, it shows where your newest backtest report is
- [ath correct](#ath-correct) — change what one record says by replacing all of its data; the earlier version stays in the record's history
- [ath delete](#ath-delete) — hide one record from your current data; `ath` keeps the record and its whole history
- [ath erase](#ath-erase) — remove one record, its history, and every record that depends on it, for good; this cannot be undone
- [ath conflicts](#ath-conflicts) — resolve the conflicts that importing a package found: records that differ between your record and the package in a way `ath` cannot decide alone
- [ath conflicts show](#ath-conflicts-show) — show both versions of each conflicting record: yours, and the package's
- [ath conflicts resolve](#ath-conflicts-resolve) — choose which version to keep for one conflict: yours, the package's, or one you correct
- [ath export](#ath-export) — back up your whole record as a package, a new folder of JSON files that other programs can read; `--share` writes a smaller copy for one person
- [ath host](#ath-host) — keep a copy of your record from a host, work on it offline, and sync the changes; a host is a server that shares a record with a coach or an app
- [ath host connect](#ath-host-connect) — sign in to a host in your browser, and download your record from it into a new file here
- [ath host sign-in](#ath-host-sign-in) — sign in to the host again in your browser, when your saved sign-in has ended or is not on this computer
- [ath host sync](#ath-host-sync) — get the changes from the host, then send the changes you made here
- [ath host status](#ath-host-status) — show the host, the changes waiting to be sent, and the records waiting for you to choose a version
- [ath host resolve](#ath-host-resolve) — choose which version to keep of a record that changed both here and on the host
- [ath host disconnect](#ath-host-disconnect) — forget the host and your saved sign-in; the copy on this computer stays as it is
- [ath host test-kit](#ath-host-test-kit) — check that a host lets you download your complete record at any time; ends with exit status 1 when it does not
- [ath migrate](#ath-migrate) — update a record made by an older `ath` to the layout this version uses; shows a preview, then makes a checked backup before it changes anything
- [ath repair](#ath-repair) — check that what commands read matches each record's saved version, and rebuild it where it does not, such as after some npm 1.0.0 imports

## ath

```
Usage: ath [options] [command]

Athletic Standard keeps your training and recovery data in one file on your
computer, in an open format you and your AI agent can read. It keeps what a
device measured apart from what you report yourself.

Options:
  -V, --version                               print the version number of ath
  --update                                    install the newest ath with the tool you installed it with, such as npm, then update the agent skills in this folder
  -h, --help                                  show this help

Set up:
  init [options]                              create your record, the file athlete.ath.sqlite, in this folder, with well-known benchmark workouts such as Fran already defined
  skill [options]                             show where the agent skills are installed here, and whether each copy is up to date; a skill is a folder of instructions an AI agent reads
  key [options]                               save or show your keys: an AI gateway key to call a model, or your Garmin Personal API key; keys stay in your password store, never in your record
  models [options]                            list the AI models your gateway offers that can reason through a prediction, or save the one ath predict uses
  mcp                                         use your record from an AI app, such as Claude Code, Codex, Claude, or ChatGPT, through MCP, the Model Context Protocol that AI apps use to call other programs

Add your data:
  import [options] <path>                     add data from an Apple Health, WHOOP, Oura, Garmin, or Strava export, or restore a package from ath export; shows a preview, then writes with --yes
  connect                                     connect to a provider, such as Polar or WHOOP, with your own developer app or key, so ath pull can read your data; or list the providers
  disconnect [options] <provider>             cancel your login at a provider, delete it from this computer, and stop its scheduled pulls; the data you already pulled stays
  pull [options] [provider]                   get new data from a provider you connected; shows a preview, then writes with --yes
  sync                                        pull new data from a provider every 6 hours, through this computer's scheduler; it stays off until you switch it on
  log [options] [entry...]                    add a workout result, a reading, or a note to your record, in your own words or as JSON from an agent
  link [options] <result-id> <session-id>     connect a benchmark result, such as your Fran time, to the workout session it happened in

Look at your data:
  stats [options] [file]                      show what your record holds: how many records of each type, the days they cover, where they came from, and your baselines
  series [options] <quantity>                 show the readings a device takes many times a day, such as heart rate: one row per day, or every reading with --raw
  recordings [options] [recording]            show the readings of a device recording, such as heart rate every second of a ride, or one kind of reading across recordings
  records                                     list your records and their IDs, or show one record and every earlier version of it
  lookup [options] <reference>                check where a reference to a record leads: available, changed since, deleted, erased, not found, or another database
  check [options] [file]                      check that your record still follows every rule of the Athletic Standard format

Calculate and predict:
  apply [options] <calculation>               run one calculation skill, such as heart-rate-zones, on your data; a calculation skill is an installed file that describes one calculation
  calculate [options] <operation> <quantity>  run a built-in calculation on your readings, such as a baseline or a trend; it changes nothing in your record
  predict [options] <benchmark>               predict your next result on a benchmark, a named workout such as Fran; --json prints the evidence for your AI agent instead
  grade [options] <prediction-id>             score a saved prediction against a benchmark result you logged; a result inside the predicted range is a hit
  backtest [options]                          test AI models on your past results, each predicting results you already have; writes a report file and leaves your record as it is
  share [options]                             not built yet; for now, it shows where your newest backtest report is

Fix your data:
  correct [options] <record-id>               change what one record says by replacing all of its data; the earlier version stays in the record's history
  delete [options] <record-id>                hide one record from your current data; ath keeps the record and its whole history
  erase [options] <record-id>                 remove one record, its history, and every record that depends on it, for good; this cannot be undone
  conflicts                                   resolve the conflicts that importing a package found: records that differ between your record and the package in a way ath cannot decide alone

Share and back up:
  export [options] <directory>                back up your whole record as a package, a new folder of JSON files that other programs can read; --share writes a smaller copy for one person
  host                                        keep a copy of your record from a host, work on it offline, and sync the changes; a host is a server that shares a record with a coach or an app
  migrate [options] [file]                    update a record made by an older ath to the layout this version uses; shows a preview, then makes a checked backup before it changes anything
  repair [options] [file]                     check that what commands read matches each record's saved version, and rebuild it where it does not, such as after some npm 1.0.0 imports
```

## ath init

```
Usage: ath init [options]

create your record, the file athlete.ath.sqlite, in this folder, with well-known
benchmark workouts such as Fran already defined

Options:
  --name <name>        your name, so the record says whose it is
  --birth-year <year>  your birth year, which some calculations need, such as
                       maximum heart rate by age
  --sex <sex>          your sex, male or female, which some calculations also
                       need
  --units <units>      the units for showing values, metric or imperial; your
                       record always stores them in metric units (default:
                       "metric")
  --timezone <name>    your usual time zone, such as America/Chicago, which
                       decides where each day starts and ends
  --file <path>        create the record at this path instead (default:
                       "athlete.ath.sqlite")
  -y, --yes            skip the questions, and use the options you gave and the
                       defaults
  --empty              create an empty record, with no profile and no
                       benchmarks, to restore a package from ath export into
  --no-skill           do not install the agent skill, even when an AI agent's
                       folder is here
  --json               print the result as JSON, for an agent or a script
  -h, --help           show this help

Examples:

  Answer four questions, then create your record:
    $ ath init

  Skip the questions:
    $ ath init -y --name "Sam Reyes" --birth-year 1991 --sex female

  Create an empty record, then restore a package that `ath export` wrote:
    $ ath init -y --empty
    $ ath import ./saved-package
    $ ath import ./saved-package --yes

ath creates your record here, in a file called athlete.ath.sqlite. It comes
with well-known benchmark workouts, such as Fran, already defined. Nothing
leaves your computer.

ath also installs the agent skill: files that teach an AI agent how to read
and write your record. Pass --no-skill to skip this.

ath writes the skill to .agents/skills, which Claude Code, Cursor, Codex, and
Gemini CLI read. It also writes it into any of .claude, .cursor, .codex,
.gemini, or .github that is already here.
```

## ath skill

```
Usage: ath skill [options] [command]

show where the agent skills are installed here, and whether each copy is up to
date; a skill is a folder of instructions an AI agent reads

Options:
  --json                       print the result as JSON, for an agent or a
                               script
  -h, --help                   show this help

Commands:
  install [options] [name...]  copy the skills into .agents/skills, and into
                               each AI agent's folder here, such as .claude

Examples:

  See where the skills are installed:
    $ ath skill

  Update ath. This replaces an older tool skill, and updates a calculation
  skill you never edited:
    $ ath --update

  Add skill files that are missing here, replace an older tool skill, and
  update a calculation skill you never edited:
    $ ath skill install

  Install a coaching skill, which ath installs only when you name it:
    $ ath skill install hyrox

A skill is a folder an AI agent reads. The tool skill teaches the agent the
record and the commands. Each calculation skill runs one calculation.

A coaching skill plans and reviews training for one sport, such as HYROX, a
fitness race of running and workout stations. ath installs it only when you
name it.

ath init writes the tool and calculation skills to .agents/skills, and into
any AI agent's folder already here. ath replaces an older copy of the tool
skill or a coaching skill, so the agent does not keep reading old
instructions.

ath updates a calculation skill you never edited to the method that comes
with ath. It keeps one you edited, and ath skill marks it edited.

ath copies mapping files into .agents/mappings when a copy is missing. It
never replaces a mapping file that is already installed.
```

## ath skill install

```
Usage: ath skill install [options] [name...]

copy the skills into .agents/skills, and into each AI agent's folder here, such
as .claude

Arguments:
  name        install only the skills you name, such as the coaching skill
              crossfit or hyrox

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath key

```
Usage: ath key [options] [command]

save or show your keys: an AI gateway key to call a model, or your Garmin
Personal API key; keys stay in your password store, never in your record

Options:
  --json           print the result as JSON, for an agent or a script
  -h, --help       show this help

Commands:
  set <gateway>    save a key in your computer's password store: a Vercel or
                   OpenRouter gateway key, or your Garmin Personal API key
  clear [gateway]  delete a saved AI gateway key from your computer's password
                   store

Examples:

  Save a Vercel or OpenRouter key in your computer's password store:
    $ ath key set vercel
    $ ath key set openrouter

  Save your Garmin Personal API key, for `ath pull garmin --date`:
    $ ath key set garmin

  See which AI gateway has a saved key, without showing the key:
    $ ath key

  Delete the saved gateway keys:
    $ ath key clear

An AI gateway, such as Vercel AI Gateway or OpenRouter, runs AI models for
you with one key. ath needs a gateway key only to call a model from a plain
terminal, for `ath models`, `ath predict`, and `ath backtest`. Inside an AI
agent you do not need one.

The key comes from your own account with the gateway. Athletic Standard
itself needs no account.

A key never goes in your record, because AI agents read your record. If your
computer has no password store, the command stops. It never writes a key to
a plain file.

A key in AI_GATEWAY_API_KEY or OPENROUTER_API_KEY still works, for scripts.
To delete a saved Garmin key, run `ath disconnect garmin`.
```

## ath key set

```
Usage: ath key set [options] <gateway>

save a key in your computer's password store: a Vercel or OpenRouter gateway
key, or your Garmin Personal API key

Arguments:
  gateway     vercel or openrouter for an AI gateway key, or garmin for your
              Garmin Personal API key

Options:
  -h, --help  show this help
```

## ath key clear

```
Usage: ath key clear [options] [gateway]

delete a saved AI gateway key from your computer's password store

Arguments:
  gateway     vercel or openrouter; without it, both are deleted

Options:
  -h, --help  show this help
```

## ath models

```
Usage: ath models [options]

list the AI models your gateway offers that can reason through a prediction, or
save the one ath predict uses

Options:
  --default <name>  save this model as your usual one, in the file
                    athlete.ath.model next to your record
  --gateway <name>  the AI gateway to ask, vercel or openrouter, when you saved
                    keys for both
  --file <path>     the record file whose usual model to save, when it is not
                    the one in this folder
  --json            print the result as JSON, for an agent or a script
  -h, --help        show this help

Examples:

  List every model your gateway offers that can reason, including
  open-weight models, which anyone can download and run:
    $ ath models

  Save your usual model in athlete.ath.model, next to athlete.ath.sqlite:
    $ ath models --default openai/gpt-oss-120b

This needs a gateway key, which `ath key` saves. ath fetches the list each
time, so a new model shows up without a new version of ath.

Models for images, audio, and embeddings are left out. Athletic Standard
does not favor any AI company's models.
```

## ath mcp

```
Usage: ath mcp [options] [command]

use your record from an AI app, such as Claude Code, Codex, Claude, or ChatGPT,
through MCP, the Model Context Protocol that AI apps use to call other programs

Options:
  -h, --help                  show this help

Commands:
  install [options] [app...]  set up the connector in AI apps on this computer,
                              such as Claude Code, and choose their access and
                              record
  status [options]            show which AI apps have the connector, the record
                              and access each uses, and any link to a hosted
                              connector
  access [options] [app]      show or change what your AI apps may see and do:
                              full access, read only, or only the kinds of data
                              you choose
  remove [options] [app...]   take the connector out of AI apps; your record
                              stays as it is
  serve [options]             run the connector for one AI app; the app starts
                              it and talks to it, so you do not run it yourself
  link [options] <address>    link this computer to a hosted connector, so
                              Claude, or ChatGPT on the web, can use your record
                              while this computer is on; a login item starts the
                              link each time you log in
  unlink [options]            end this computer's link to a hosted connector,
                              and remove its sign-in and its login item; your
                              record stays as it is
  help [command]              show the help for a command

Examples:

  Set up the connector in the AI apps on this computer, and choose what they
  may see and which record they use:
    $ ath mcp install

  Set up Codex alone, read only, with the record in this folder, and ask
  nothing:
    $ ath mcp install codex --access read-only --yes

  See which apps have the connector:
    $ ath mcp status

  Let every app read only your workouts:
    $ ath mcp access --access choose --share completed_workouts

  Let Claude or ChatGPT use the record in this folder through a hosted
  connector, while this computer is on:
    $ ath mcp link https://records.example.org/mcp

  End that link:
    $ ath mcp unlink

The connector lets an AI app use every ath command from a chat, and gives the
app each command's real result. An app you set up starts ath mcp serve itself.

When an AI agent runs ath mcp install, there is no terminal to ask you in. So
ath opens a page on this computer that asks instead, and prints its address.

With an app on this computer, nothing leaves your computer except what the app
sends to its own AI model. With ath mcp link, the host sends each chat call to
this computer and passes its result back to the chat app.
```

## ath mcp install

```
Usage: ath mcp install [options] [app...]

set up the connector in AI apps on this computer, such as Claude Code, and
choose their access and record

Arguments:
  app                 set up only the apps you name: claude-code, codex,
                      claude-desktop, cursor, vscode, gemini, antigravity,
                      devin, or grok

Options:
  --file <path>       the record the apps use; without it, you choose, or with
                      --yes the one in this folder
  --access <level>    full, read-only, or choose; without it, you are asked
  --share <category>  a kind of data the apps may read, such as
                      completed_workouts, with --access choose (default: [])
  --changes           with --access choose, let the apps also add, change, and
                      delete records of those kinds
  -y, --yes           ask nothing: set up the apps you name, or every app found
                      here, with --access and the record
  --json              print the result as JSON, for an agent or a script
  -h, --help          show this help
```

## ath mcp status

```
Usage: ath mcp status [options]

show which AI apps have the connector, the record and access each uses, and any
link to a hosted connector

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath mcp access

```
Usage: ath mcp access [options] [app]

show or change what your AI apps may see and do: full access, read only, or only
the kinds of data you choose

Arguments:
  app                 change one app, such as codex; without it, every app you
                      set up. A new name sets up an app you added by hand

Options:
  --access <level>    full, read-only, or choose; without it, you are asked at a
                      terminal
  --file <path>       for an app you added by hand, the record it uses; without
                      it, the record in this folder
  --share <category>  a kind of data the apps may read, such as
                      completed_workouts, with --access choose (default: [])
  --changes           with --access choose, let the apps also add, change, and
                      delete records of those kinds
  --json              print every app's settings as JSON, for an agent or a
                      script
  -h, --help          show this help
```

## ath mcp remove

```
Usage: ath mcp remove [options] [app...]

take the connector out of AI apps; your record stays as it is

Arguments:
  app         take it out of only the apps you name; without it, every app that
              has it

Options:
  -y, --yes   do not ask before taking it out of every app that has it
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath mcp serve

```
Usage: ath mcp serve [options]

run the connector for one AI app; the app starts it and talks to it, so you do
not run it yourself

Options:
  --app <name>   the AI app that started the connector, such as codex; each
                 entry it saves names this app as the agent that wrote it
  --file <path>  the record the app uses; without it, the one in the folder the
                 app started in
  -h, --help     show this help
```

## ath mcp link

```
Usage: ath mcp link [options] <address>

link this computer to a hosted connector, so Claude, or ChatGPT on the web, can
use your record while this computer is on; a login item starts the link each
time you log in

Arguments:
  address        the hosted connector's address, such as
                 https://records.example.org/mcp, or the host's own address

Options:
  --file <path>  the record chat apps use; without it, the one in this folder
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help
```

## ath mcp unlink

```
Usage: ath mcp unlink [options]

end this computer's link to a hosted connector, and remove its sign-in and its
login item; your record stays as it is

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath import

```
Usage: ath import [options] <path>

add data from an Apple Health, WHOOP, Oura, Garmin, or Strava export, or restore
a package from ath export; shows a preview, then writes with --yes

Arguments:
  path              the export file or folder from a provider, or a package
                    folder that ath export wrote

Options:
  --mapping <name>  read a JSON file from another app through a mapping file,
                    which says which field is which: a name such as
                    open-wearables, or a path
  --file <path>     write into a record file other than the one in this folder
  -y, --yes         write what the preview shows, when it has no conflicts
  --json            print the preview as JSON, for an agent or a script; it
                    never writes
  -h, --help        show this help

Examples:

  Preview an export from a provider:
    $ ath import ~/Downloads/apple_health_export.zip
    $ ath import ~/Downloads/whoop-export
    $ ath import ~/Downloads/oura-export

  Write it after you check the preview:
    $ ath import ~/Downloads/apple_health_export.zip --yes

  Read an Open Wearables JSON file through its mapping file:
    $ ath import ~/Downloads/open-wearables.json --mapping open-wearables
    $ ath import ~/Downloads/open-wearables.json --mapping open-wearables --yes

  Preview a package that `ath export` wrote:
    $ ath import ~/Backups/athlete-backup

  Restore it, only when the preview shows no conflicts:
    $ ath import ~/Backups/athlete-backup --yes

Every import starts with a preview and writes nothing. Run the same command
with --yes to write. `--json` prints the preview only, and never writes.

Readings from Apple Health, WHOOP, and Oura each keep their own source, the
device or app they came from. Import an unchanged export again, and its
records show as matching. A row the provider has changed since is saved as a
new revision, a new version of its record.

A mapping file says which field in another app's JSON file is which field in
your record. --mapping looks for one by name in .agents/mappings, then among
the ones that come with ath, in mappings/. It also takes a path.

A mapped field gets its Athletic Standard name. Every other field keeps the
name it arrived with. The import lists each object it left out, and why.

A package is the folder `ath export` writes: your whole record as JSON
files. An empty record, made with `ath init --empty`, takes the package's
database ID and its exact history. A record with the same database ID can
take new records and later revisions from it.

An import never deletes a record only because the package leaves it out. A
package with a different database ID is refused, because it may belong to
another athlete.

The preview lists any field or record this version of Athletic Standard
cannot hold. They stop the write, and no option drops them.

This command imports packages from version 2.0.0 or later. Files from
earlier versions, such as 0.x JSON files, are refused.
```

## ath connect

```
Usage: ath connect [options] [command]

connect to a provider, such as Polar or WHOOP, with your own developer app or
key, so ath pull can read your data; or list the providers

Options:
  -h, --help            show this help

Commands:
  garmin [options]      save your own Garmin Personal API key, after checking
                        that it works
  polar [options]       sign in to Polar AccessLink, Polar's data service, with
                        your own app's client ID and secret
  whoop [options]       sign in to WHOOP with your own app's client ID and
                        secret
  withings [options]    sign in to Withings with your own app's client ID and
                        secret, then paste back the address the browser ends on
  ultrahuman [options]  sign in to Ultrahuman with your own app's client ID and
                        secret
  google [options]      sign in to the Google Health API with the client ID and
                        secret of your own Google Cloud project
  list [options]        show each provider: whether ath can read from it, how,
                        and what you need; and if not, why, and whose decision
                        it was
  status [options]      show each provider you connected and its scheduled
                        pulls; it never prints a key or a secret
  help [command]        show the help for a command

Examples:

  See which providers ath can read from, how, and what you need for each:
    $ ath connect list

  Save your own Garmin Personal API key:
    $ ath connect garmin

  Sign in to Polar with your own developer app. First register
  http://127.0.0.1:48120/callback with the app as its redirect address, the
  address Polar sends your browser back to:
    $ ath connect polar --client-id <your client ID>

  Withings does not accept an address on this computer. Register an HTTPS
  address you control, then paste back the address the browser ends on:
    $ ath connect withings --client-id <your client ID> --redirect-uri https://example.org/back

  See each provider you connected, and its scheduled pulls:
    $ ath connect status

A provider is a company whose device or app measured your data. A developer
app is one you register on the provider's website. It gives you a client ID
and a client secret.

ath asks for the secret without showing it on the screen. Sign-ins stay in
your computer's password store, never in your record. Connecting reads no
data: run `ath pull <provider>` to read it.
```

## ath connect garmin

```
Usage: ath connect garmin [options]

save your own Garmin Personal API key, after checking that it works

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath connect polar

```
Usage: ath connect polar [options]

sign in to Polar AccessLink, Polar's data service, with your own app's client ID
and secret

Options:
  --client-id <id>      the client ID of the developer app you registered with
                        the provider
  --redirect-uri <url>  the HTTPS address you registered with your app, for a
                        provider that does not accept an address on this
                        computer
  --json                print the result as JSON, for an agent or a script
  -h, --help            show this help
```

## ath connect whoop

```
Usage: ath connect whoop [options]

sign in to WHOOP with your own app's client ID and secret

Options:
  --client-id <id>      the client ID of the developer app you registered with
                        the provider
  --redirect-uri <url>  the HTTPS address you registered with your app, for a
                        provider that does not accept an address on this
                        computer
  --json                print the result as JSON, for an agent or a script
  -h, --help            show this help
```

## ath connect withings

```
Usage: ath connect withings [options]

sign in to Withings with your own app's client ID and secret, then paste back
the address the browser ends on

Options:
  --client-id <id>      the client ID of the developer app you registered with
                        the provider
  --redirect-uri <url>  the HTTPS address you registered with your app, for a
                        provider that does not accept an address on this
                        computer
  --json                print the result as JSON, for an agent or a script
  -h, --help            show this help
```

## ath connect ultrahuman

```
Usage: ath connect ultrahuman [options]

sign in to Ultrahuman with your own app's client ID and secret

Options:
  --client-id <id>      the client ID of the developer app you registered with
                        the provider
  --redirect-uri <url>  the HTTPS address you registered with your app, for a
                        provider that does not accept an address on this
                        computer
  --json                print the result as JSON, for an agent or a script
  -h, --help            show this help
```

## ath connect google

```
Usage: ath connect google [options]

sign in to the Google Health API with the client ID and secret of your own
Google Cloud project

Options:
  --client-id <id>      the client ID of the developer app you registered with
                        the provider
  --redirect-uri <url>  the HTTPS address you registered with your app, for a
                        provider that does not accept an address on this
                        computer
  --json                print the result as JSON, for an agent or a script
  -h, --help            show this help
```

## ath connect list

```
Usage: ath connect list [options]

show each provider: whether ath can read from it, how, and what you need; and if
not, why, and whose decision it was

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath connect status

```
Usage: ath connect status [options]

show each provider you connected and its scheduled pulls; it never prints a key
or a secret

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath disconnect

```
Usage: ath disconnect [options] <provider>

cancel your login at a provider, delete it from this computer, and stop its
scheduled pulls; the data you already pulled stays

Arguments:
  provider    the provider to disconnect: garmin, polar, whoop, withings,
              ultrahuman, or google

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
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
  -h, --help        show this help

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
ath never prints them.
```

## ath sync

```
Usage: ath sync [options] [command]

pull new data from a provider every 6 hours, through this computer's scheduler;
it stays off until you switch it on

Options:
  -h, --help                show this help

Commands:
  on [options] <provider>   after you confirm, pull new data from a provider
                            into this record every 6 hours
  off [options] <provider>  remove every scheduled pull of a provider from this
                            computer
  status [options]          list every scheduled pull on this computer, with the
                            command that switches each one off
  help [command]            show the help for a command

Examples:

  Pull from Polar into this folder's record every 6 hours, after you confirm:
    $ ath sync on polar

  See every scheduled pull on this computer, and how to switch each one off:
    $ ath sync status

  Switch Polar's scheduled pulls off:
    $ ath sync off polar

Scheduled pulls stay off until you switch them on, one provider at a time.
Nothing else switches them on: not ath connect, not ath pull, and not an
import.

They run through this computer's own scheduler: launchd on a Mac, a systemd
user timer on Linux, or Task Scheduler on Windows. You can see and remove
them there too.

They are refused while a sync service already reads the same provider for
this record.
```

## ath sync on

```
Usage: ath sync on [options] <provider>

after you confirm, pull new data from a provider into this record every 6 hours

Arguments:
  provider       the provider to pull from: garmin, polar, whoop, withings,
                 ultrahuman, or google

Options:
  --file <path>  pull into a record file other than the one in this folder
  -y, --yes      switch it on without asking, once you have read what it does
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help
```

## ath sync off

```
Usage: ath sync off [options] <provider>

remove every scheduled pull of a provider from this computer

Arguments:
  provider    the provider to stop: garmin, polar, whoop, withings, ultrahuman,
              or google

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath sync status

```
Usage: ath sync status [options]

list every scheduled pull on this computer, with the command that switches each
one off

Options:
  --json      print the result as JSON, for an agent or a script
  -h, --help  show this help
```

## ath log

```
Usage: ath log [options] [entry...]

add a workout result, a reading, or a note to your record, in your own words or
as JSON from an agent

Arguments:
  entry                         what to write, in your own words, with no quotes
                                needed; leave it off to paste it instead, then
                                press Ctrl-D

Options:
  --benchmark <name>            the name of the workout for a result you type,
                                instead of a name made from the day
  --at <timestamp>              when it happened, as an exact UTC time with
                                milliseconds, such as 2026-12-08T18:30:00.000Z;
                                without it, now
  --agent <name>                the name of the AI agent writing the record
  --answer <question>=<answer>  answer a follow-up question the preview asks;
                                give it once for each answer (default: [])
  --assume <question>=<answer>  an agent's best guess for a question it may
                                answer for you; allowed only when your athlete
                                profile's follow_up_questions preference is
                                ask_none, which means ask no follow-up questions
                                (default: [])
  --attachment <path>           attach a picture or a document: a PNG, JPEG,
                                WebP, or PDF file; give it once for each file
                                (default: [])
  --file <path>                 write into a record file other than the one in
                                this folder
  -y, --yes                     write it without asking, for scripts or when you
                                are sure
  --dry-run                     show what would be written, and write nothing
  --json                        print the preview as JSON, for an agent or a
                                script; it never writes
  -h, --help                    show this help

Examples:

  A note, saved exactly as you type it. No quotes needed:
    $ ath log slept badly, about 5 hours

  A reading you took yourself. Say RMSSD or SDNN, two common measures of heart
  rate variability, rather than only HRV:
    $ ath log RMSSD 61 ms

  How something felt, with a rating:
    $ ath log sore quads 4/5

  A benchmark result. Fran is a CrossFit workout, and Rx means you did it as
  prescribed:
    $ ath log Fran in 4:41 rx

  A photo attached to a note:
    $ ath log Meal photo --attachment ./receipt.png

  A record as JSON, from an agent. Run `ath log`, paste one record or a list
  of records, then press Ctrl-D:
    $ ath log
    {"record_type":"goal","data":{"authorship":{...},"title":"Fran under 4:30"}}
    ^D

Plain text makes one record. A JSON list makes a batch of records that are
checked together.

The preview shows each record in full, with its ID, before anything is
written. Then they are all written together, or none are.

`--json` prints that preview and never writes. Pass --yes only after the
athlete agrees.

Some entries raise follow-up questions, such as whether a lift was one full
repetition. In a terminal, ath asks each one, and Enter skips it. An agent
gives the answers with --answer.

--attachment takes PNG, JPEG, WebP, or PDF files up to 25 MiB. Give it once
for each file. The files belong to the one athlete report or nutrition entry
in the batch, and a JSON preview copies none of them.
```

## ath link

```
Usage: ath link [options] <result-id> <session-id>

connect a benchmark result, such as your Fran time, to the workout session it
happened in

Arguments:
  result-id            the ID of the benchmark result
  session-id           the ID of the workout session

Options:
  --revision <number>  the result's current revision, its version number, as ath
                       records list shows it
  --agent <name>       the name of the AI agent making the link
  --file <path>        change a record file other than the one in this folder
  -y, --yes            write it without asking, after you read the preview
  --dry-run            show what would change, and change nothing
  --json               print the preview as JSON, for an agent or a script; it
                       never writes
  -h, --help           show this help

Examples:

  Find the IDs, and the result's current revision:
    $ ath records list --type benchmark_result
    $ ath records list --type workout_session

  Preview the link:
    $ ath link <result-id> <session-id> --revision 1 --json

  Write it after you check the preview:
    $ ath link <result-id> <session-id> --revision 1 --yes

A benchmark result is your score on a named workout, such as Fran. A workout
session is the whole workout it was part of.

The link belongs to the result, so linking saves a new revision of the
result: a new version, numbered one higher. If the result changed after your
preview, its revision no longer matches. Then ath refuses the link rather
than overwrite that change.
```

## ath stats

```
Usage: ath stats [options] [file]

show what your record holds: how many records of each type, the days they cover,
where they came from, and your baselines

Arguments:
  file           the record file to summarize; without it, the one in this
                 folder

Options:
  --file <path>  summarize a record file other than the one in this folder
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help

Examples:

  See what is in your record, and where it came from:
    $ ath stats

  The same, as JSON for an agent:
    $ ath stats --json

A baseline is your usual value for a reading, such as resting heart rate.
Baselines are listed for each source, the device or app the readings came
from. They are never averaged together, because two devices measuring the
same thing give two answers.

Each baseline says how many readings it rests on, which days they cover, and
the rule it used.

Each source also lists the devices that wrote under it, and the days each
one covered. That is where a watch you replaced shows up.

Predictions are counted by who made them, so you can see which agent and
model has been right about you.
```

## ath series

```
Usage: ath series [options] <quantity>

show the readings a device takes many times a day, such as heart rate: one row
per day, or every reading with --raw

Arguments:
  quantity           the kind of reading, one of: heart_rate, hrv_beats,
                     ecg_beats, hrv_sdnn, respiratory_rate, oxygen_saturation,
                     steps, active_energy, distance_walking_running,
                     distance_cycling, distance_swimming, running_speed,
                     running_power, running_stride_length,
                     running_vertical_oscillation, running_ground_contact_time,
                     physical_effort, basal_energy, exercise_time,
                     flights_climbed, walking_speed, walking_step_length,
                     walking_asymmetry_percentage, time_in_daylight

Options:
  --from <time>      the first day to read, such as 2026-01-31, or an exact UTC
                     time
  --to <time>        the last day to read, such as 2026-01-31, or an exact UTC
                     time
  --source <id>      readings from one source only, the device or app they came
                     from, when two measured the same thing; ath stats lists the
                     IDs
  --timezone <name>  the time zone that decides where each day starts, such as
                     America/Chicago; without it, the one in your athlete
                     profile
  --limit <count>    the most readings to read (default: 10000)
  --raw              show every reading, not one row per day
  --json             print the result as JSON, for an agent or a script
  --file <path>      use a record file other than the one in this folder
  -h, --help         show this help

Examples:

  One row per day:
    $ ath series heart_rate

  One month, from one device (ath stats lists each source's ID):
    $ ath series hrv_beats --from 2026-08-01 --to 2026-08-31 --source <source-id>

  Every reading, not a daily summary:
    $ ath series heart_rate --raw --from 2026-08-14 --to 2026-08-14

  Days in a time zone other than the one in your athlete profile:
    $ ath series heart_rate --from 2026-08-14 --to 2026-08-14 --timezone America/Denver

A series is a run of frequent readings from a device, such as heart rate
through the day. A source is the device or app the readings came from.

This command reads a series. A provider's own summary of the same workout or
night stays as it is. `ath stats` lists the series your record has.
```

## ath recordings

```
Usage: ath recordings [options] [recording]

show the readings of a device recording, such as heart rate every second of a
ride, or one kind of reading across recordings

Arguments:
  recording              the ID of a device recording; ath records list --type
                         device_recording lists them

Options:
  --quantity <quantity>  the kind of reading to read across recordings:
                         heart_rate, power, cadence, speed, distance, altitude,
                         temperature, or position; needed without a recording ID
  --from <time>          the first day to read, such as 2026-01-31, or an exact
                         UTC time
  --to <time>            the last day to read, such as 2026-01-31, or an exact
                         UTC time
  --timezone <name>      the time zone that decides where each day starts, such
                         as America/Chicago; without it, the one in your athlete
                         profile
  --revision <number>    read an earlier version of the recording, by its
                         revision number
  --limit <count>        the most readings to read (default: 100000)
  --json                 print the result as JSON, for an agent or a script
  --file <path>          use a record file other than the one in this folder
  -h, --help             show this help

Examples:

  Every reading in one recording:
    $ ath recordings rec_01J9Z8Q4R2D5W6X7Y8Z9A0B1C2

  One minute of it:
    $ ath recordings rec_01J9Z8Q4R2D5W6X7Y8Z9A0B1C2 --from 2026-08-14T07:12:00.000Z --to 2026-08-14T07:12:59.999Z

  The readings as they were before a correction:
    $ ath recordings rec_01J9Z8Q4R2D5W6X7Y8Z9A0B1C2 --revision 1

  Power across every recording in one month:
    $ ath recordings --quantity power --from 2026-08-01 --to 2026-08-31

A device recording holds one kind of reading from one device, such as heart
rate every second through a ride. Your record stores its readings in blocks
that each cover a fixed length of time, so reading a range opens only the
blocks in that range. `ath records list --type device_recording` lists your
recordings.
```

## ath records

```
Usage: ath records [options] [command]

list your records and their IDs, or show one record and every earlier version of
it

Options:
  -h, --help                  show this help

Commands:
  list [options]              list the current records with their IDs, in the
                              order they were saved
  show [options] <record-id>  show one record, an earlier version of it, its
                              history, or the records it links to
  help [command]              show the help for a command

Examples:

  List all current records, with their IDs:
    $ ath records list

  List only predictions:
    $ ath records list --type prediction

  Show one record and every version of it:
    $ ath records show 01890f3e-e7d3-7cc0-88c8-000000000010 --history

  Show the records it links to, and the records that link to it:
    $ ath records show 01890f3e-e7d3-7cc0-88c8-000000000010 --links

Each record has an ID that never changes. Use `ath records list` to find it.

`ath records show` reads one record, one of its earlier versions, its
history, or its links. A revision is one saved version of a record.

For an overview of your whole record, use `ath stats`. For frequent readings
such as heart rate, use `ath series`.
```

## ath records list

```
Usage: ath records list [options]

list the current records with their IDs, in the order they were saved

Options:
  --type <record-type>  show only one record type, such as workout_session
  --include-deleted     also show records hidden with ath delete
  --limit <count>       the most records to show (default: 100)
  --newest              list the most recently saved records first, by when each
                        was added, not when it happened
  --file <path>         use a record file other than the one in this folder
  --json                print the result as JSON, for an agent or a script
  -h, --help            show this help
```

## ath records show

```
Usage: ath records show [options] <record-id>

show one record, an earlier version of it, its history, or the records it links
to

Arguments:
  record-id            the ID of the record, from ath records list

Options:
  --revision <number>  show this earlier version, by its revision number
  --history            also list every version of the record
  --links              also list the records it links to, and the records that
                       link to it
  --file <path>        use a record file other than the one in this folder
  --json               print the result as JSON, for an agent or a script
  -h, --help           show this help
```

## ath lookup

```
Usage: ath lookup [options] <reference>

check where a reference to a record leads: available, changed since, deleted,
erased, not found, or another database

Arguments:
  reference      a reference such as
                 athleticstandard:<database_id>/<record_id>@<revision>, or the
                 ID of a record in this file, with @<revision> if you want one

Options:
  --json         print the result as JSON, for an agent or a script
  --file <path>  use a record file other than the one in this folder
  -h, --help     show this help

Examples:

  The reference to a record's current revision, and whether it is available:
    $ ath lookup 01890f3e-e7d3-7cc0-88c8-000000000024

  A reference someone else wrote, such as one in a coach's note:
    $ ath lookup athleticstandard:01890f3e-e7d3-7cc0-88c8-000000000001/01890f3e-e7d3-7cc0-88c8-000000000024@1

A reference points to one saved version, or revision, of one record. It
names the database the record lives in by its ID.

The answer is available, changed since, deleted, erased, not found, or
another database. Nothing checks a reference to another database for you,
so look it up before you rely on it.
```

## ath check

```
Usage: ath check [options] [file]

check that your record still follows every rule of the Athletic Standard format

Arguments:
  file               the record file to check; without it, the one in this
                     folder

Options:
  --file <path>      check a record file other than the one in this folder
  --validate-export  also write a complete package to a temporary folder, check
                     it, then delete it
  --json             print the result as JSON, for an agent or a script
  -h, --help         show this help

Examples:

  Check the record in this folder:
    $ ath check

  Check a record somewhere else:
    $ ath check ~/training/athlete.ath.sqlite

  Also write a complete package to a temporary folder, and check it too:
    $ ath check --validate-export

An error means your record breaks a rule of the format, and it names the
rule. A warning points out something worth knowing, but the record is still
valid.

The check covers the database file itself, its version, and the links
between tables and between records. It also checks the rules of each record
type, the history of each record, the order of sessions, and attached files.
```

## ath apply

```
Usage: ath apply [options] <calculation>

run one calculation skill, such as heart-rate-zones, on your data; a calculation
skill is an installed file that describes one calculation

Arguments:
  calculation           the name of the calculation skill, such as
                        heart-rate-zones

Options:
  --record <id>         the ID of the one record to calculate from; a threshold
                        calculation, such as critical-power, reads many workouts
                        and takes none
  --set <name>=<value>  a setting for a threshold calculation, such as
                        sport=cycling; give it once for each setting (default:
                        [])
  --save                show the result record this would save; add --yes to
                        save it
  -y, --yes             with --save: save the result in your record
  --file <path>         use a record file other than the one in this folder
  --json                print the result as JSON, for an agent or a script
  -h, --help            show this help

Examples:

  Work out heart rate zones from one workout:
    $ ath apply heart-rate-zones --record 018f6b2a-6c3a-7c2e-8f1a-6a0d9e2b7c31

  Run the same calculation on a workout from a different device:
    $ ath apply heart-rate-zones --record 018f6b2a-6c3a-7c2e-8f1a-6a0d9e2b7c32

A calculation skill is a file in your agent skills folder that describes one
calculation. To change the zones, edit that file. The result names the file,
the record, and the fields it read.
```

## ath calculate

```
Usage: ath calculate [options] <operation> <quantity>

run a built-in calculation on your readings, such as a baseline or a trend; it
changes nothing in your record

Arguments:
  operation                    the calculation to run: summary, baseline, trend,
                               coverage, compare-sources, correlation,
                               workout-drift, or provider-period-summary
  quantity                     what to calculate on: a measured quantity such as
                               hrv_rmssd, a provider score such as recovery, or
                               a summary type

Options:
  --record-kind <kind>         the kind of data to read: measurement,
                               provider-score, provider-summary, or
                               session-summary (default: "measurement")
  --period-type <type>         the provider's own period, such as
                               oura_day_unspecified; needed for
                               provider-period-summary
  --source <id>                use one source only: the device or app the
                               readings came from; ath stats lists the source
                               IDs
  --compare-source <id>        the second source, for compare-sources or
                               correlation
  --other-quantity <quantity>  the second quantity, for correlation
  --session <record-id>        the ID of the workout session, for workout-drift
  --from <time>                the first day to read, such as 2026-01-31, or an
                               exact UTC time
  --to <time>                  the last day to read, such as 2026-01-31, or an
                               exact UTC time
  --timezone <name>            the time zone that decides where each day starts,
                               such as America/Chicago; without it, the one in
                               your athlete profile
  --group <period>             how to group the results: none, day, week, or
                               month (default: "none")
  --file <path>                use a record file other than the one in this
                               folder
  --json                       print the result as JSON, with every record it
                               read, for an agent or a script
  -h, --help                   show this help

Examples:

  A 90-day baseline of heart rate variability measured as RMSSD, kept
  apart for each source:
    $ ath calculate baseline hrv_rmssd --from 2026-07-01 --to 2026-09-28

  Daily step totals, with each day set by a time zone you name:
    $ ath calculate summary steps --group day --from 2026-09-01 \
        --to 2026-09-30 --timezone America/Chicago

  Compare two sources without mixing their readings:
    $ ath calculate compare-sources resting_heart_rate \
        --source <source-id> --compare-source <other-source-id>

  See whether two readings rise and fall together, from each day's average:
    $ ath calculate correlation hrv_rmssd --other-quantity resting_heart_rate \
        --source <source-id> --timezone America/Chicago

  A baseline of the WHOOP recovery scores that have an exact time:
    $ ath calculate baseline recovery --record-kind provider-score

  Summarize Oura readiness by the day Oura gave each score:
    $ ath calculate provider-period-summary readiness \
        --record-kind provider-score --period-type oura_day_unspecified

The calculations are summary, baseline, trend, coverage, compare-sources,
correlation, workout-drift, and provider-period-summary. A baseline is your
usual value over a stretch of days.

provider-period-summary needs --period-type. It never turns the provider's
period into a calendar day.

The kinds of data are measurement, provider-score, provider-summary, and
session-summary. Measurement is the default. A provider score is a number a
provider works out, such as WHOOP recovery.

Naming the kind keeps measurements, scores, and a provider's own totals
apart, even when their names are alike.

A time can be a day, such as 2026-09-01, or an exact UTC time, such as
2026-09-01T06:00:00.000Z. A source is the device or app a reading came from.

The result names its method and the exact revision of each record it read.
A revision is one saved version of a record. The result also names what it
left out, the sources, the dates, and the time zone or provider period.

These calculations never use readings you entered by hand. They never mix two
sources, or RMSSD with SDNN, two different measures of heart rate
variability. They never mix two kinds of temperature or two kinds of distance.
```

## ath predict

```
Usage: ath predict [options] <benchmark>

predict your next result on a benchmark, a named workout such as Fran; --json
prints the evidence for your AI agent instead

Arguments:
  benchmark          the benchmark to predict, such as fran; ath stats lists
                     them all

Options:
  --model <name>     the AI model to use this time; ath models lists them
  --gateway <name>   the AI gateway to use, vercel or openrouter, when you saved
                     keys for both
  --as-of <time>     predict as of an earlier day, such as 2026-01-31, or an
                     exact UTC time; ath hides everything after it
  --timezone <name>  the time zone for an --as-of day, such as America/Chicago
  --file <path>      use a record file other than the one in this folder
  --agent <name>     the name of the AI agent asking for the prediction; without
                     it, ath-terminal
  -y, --yes          save the prediction without asking
  --dry-run          show the prediction, and save nothing
  --json             print the evidence as JSON for your AI agent to predict
                     from; no model or key is needed
  -h, --help         show this help

Examples:

  Predict your next Fran. In a plain terminal, this needs a gateway key:
    $ ath models
    $ ath predict fran --model qwen/qwen3-235b-a22b

  Save a usual model, then predict without naming it:
    $ ath models --default openai/gpt-oss-120b
    $ ath predict fran

  Print the evidence for an AI agent, with no prediction. No key needed:
    $ ath predict fran --json

A prediction needs an AI model. In Claude Code, Cursor, or Codex, the model
is already there. The agent reads the evidence with --json, reasons about
it, and saves its prediction with `ath log`.

In a plain terminal, this command calls the model you chose, prints the
predicted result, and asks once before it saves it.

--as-of hides everything after that day, and saves nothing. To test
predictions on your past results, use `ath backtest`.
```

## ath grade

```
Usage: ath grade [options] <prediction-id>

score a saved prediction against a benchmark result you logged; a result inside
the predicted range is a hit

Arguments:
  prediction-id                    the ID of the prediction

Options:
  --result <record-id>             the ID of the benchmark result to grade it
                                   against
  --calculation-version <version>  the version of the grading method (default:
                                   "prediction-grade-v1")
  --file <path>                    write into a record file other than the one
                                   in this folder
  -y, --yes                        save the grade without asking, after you read
                                   the preview
  --dry-run                        show what would be written, and write nothing
  --json                           print the preview as JSON, for an agent or a
                                   script; it never writes
  -h, --help                       show this help

Examples:

  Find the IDs of the prediction and the result:
    $ ath records list --type prediction
    $ ath records list --type benchmark_result

  Preview the grade, and the link it makes:
    $ ath grade <prediction-id> --result <result-id> --json

  Save it after you check the preview:
    $ ath grade <prediction-id> --result <result-id> --yes

`ath grade` never logs a result. It grades two records you already have.

It links the prediction to the result when they are not linked yet. Then it
saves the arithmetic, tied to the exact revision of each record.

A result inside the range the prediction gave is a hit. Anything else is a
miss. To explain why a prediction missed, write a separate record as JSON
with `ath log`, not with a grade option.
```

## ath backtest

```
Usage: ath backtest [options]

test AI models on your past results, each predicting results you already have;
writes a report file and leaves your record as it is

Options:
  -m, --model <name>  an AI model to test; give it more than once to compare
                      models (default: [])
  --all               test every model that ath models lists, after showing how
                      many there are
  --gateway <name>    the AI gateway to use, vercel or openrouter, when you
                      saved keys for both
  --file <path>       use a record file other than the one in this folder
  -y, --yes           do not ask before a long run with --all
  --json              print the result as JSON, for an agent or a script
  -h, --help          show this help

Examples:

  Test the models you name on your past results:
    $ ath backtest --model qwen/qwen3-235b-a22b --model openai/gpt-oss-120b

  Test every model that `ath models` lists, after showing how many there are:
    $ ath backtest --all

A backtest calls AI models, so it needs a gateway key, and without one it
stops. Inside an AI agent, your day-to-day predictions use the agent's model.
This command is for comparing models on results you already have.

A result is tested only when you have an earlier result on the same
benchmark. Each model sees only what your record held the day before that
result.

The report is a new file next to your record, and your record does not
change. The summary in the report is the part `ath share` will share once it
is built.
```

## ath share

```
Usage: ath share [options]

not built yet; for now, it shows where your newest backtest report is

Options:
  --file <path>  look beside a record file other than the one in this folder
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help

Examples:

  Name your latest backtest report:
    $ ath share

ath share is not built yet. The part of a backtest you will be able to share
is the summary in the report file it names.
```

## ath correct

```
Usage: ath correct [options] <record-id>

change what one record says by replacing all of its data; the earlier version
stays in the record's history

Arguments:
  record-id            the ID of the record to correct

Options:
  --revision <number>  the record's current revision, its version number, as ath
                       records list shows it
  --data <json>        all of the record's new data, as JSON; a field you leave
                       out is not in the new version
  --agent <name>       the name of the AI agent making the correction
  --attachment <path>  attach a picture or a document: a PNG, JPEG, WebP, or PDF
                       file; give it once for each file (default: [])
  --file <path>        change a record file other than the one in this folder
  -y, --yes            write it without asking, after you read the preview
  --dry-run            show what would change, and change nothing
  --json               print the preview as JSON, for an agent or a script; it
                       never writes
  -h, --help           show this help

Examples:

  Read the record's current revision and all of its data:
    $ ath records show <record-id> --history --json

  Preview the new version:
    $ ath correct <record-id> --revision 2 --data '{"...":"..."}' --json

  Write it after you check the preview:
    $ ath correct <record-id> --revision 2 --data '{"...":"..."}' --yes

A correction keeps the record's ID, and every earlier version stays in its
history. Each saved version has a number, its revision. You give the current
revision, so that an old preview cannot overwrite a change made since.

When you correct an athlete report or a nutrition entry, --attachment adds a
file to it in the same change.
```

## ath delete

```
Usage: ath delete [options] <record-id>

hide one record from your current data; ath keeps the record and its whole
history

Arguments:
  record-id            the ID of the record to hide

Options:
  --revision <number>  the record's current revision, its version number, as ath
                       records list shows it
  --agent <name>       the name of the AI agent hiding the record
  --file <path>        change a record file other than the one in this folder
  -y, --yes            hide it without asking, after you read the preview
  --dry-run            show what would change, and change nothing
  --json               print the preview as JSON, for an agent or a script; it
                       never writes
  -h, --help           show this help

Examples:

  Preview the deletion:
    $ ath delete <record-id> --revision 2 --json

  Hide the record from your current data, after you check the preview:
    $ ath delete <record-id> --revision 2 --yes

A deleted record keeps all of its data and its history, and
`ath records list --include-deleted` still shows it. To remove a record's
values for good, use `ath erase`. It is a separate command because it cannot
be undone.
```

## ath erase

```
Usage: ath erase [options] <record-id>

remove one record, its history, and every record that depends on it, for good;
this cannot be undone

Arguments:
  record-id                      the ID of the record to erase

Options:
  --revision <number>            the record's current revision, its version
                                 number, as ath records list shows it
  --reason <code>                why you erase it: athlete_request,
                                 legal_requirement, recorded_in_error, or other
                                 (default: "athlete_request")
  --confirm-erasure <record-id>  the second confirmation: the record ID again,
                                 typed exactly
  --expect-erasure <code>        the code of the list of records and files the
                                 person agreed to erase, which the MCP connector
                                 passes; nothing is erased when that list has
                                 changed
  --file <path>                  change a record file other than the one in this
                                 folder
  -y, --yes                      give the first confirmation, after you read the
                                 preview
  --dry-run                      show everything that would be erased, and erase
                                 nothing
  --json                         print the preview as JSON, for an agent or a
                                 script; it never erases
  -h, --help                     show this help

Examples:

  Preview the record, every record that depends on it, and each attached file:
    $ ath erase <record-id> --revision 2 --json

  Erase them for good, after you check that preview:
    $ ath erase <record-id> --revision 2 --yes \
        --confirm-erasure <record-id>

Erasing removes the record, its history, the records that depend on it, and
their attached files. All that is left is a marker that holds no values and
says which record IDs were erased.

This cannot be undone: nothing in your record can bring the data back.

A script must give both --yes and --confirm-erasure with the exact record ID.
In a terminal, ath asks the same two questions. `--json` and `--dry-run`
never erase anything.
```

## ath conflicts

```
Usage: ath conflicts [options] [command]

resolve the conflicts that importing a package found: records that differ
between your record and the package in a way ath cannot decide alone

Options:
  -h, --help                     show this help

Commands:
  show [options] [record-id]     show both versions of each conflicting record:
                                 yours, and the package's
  resolve [options] <record-id>  choose which version to keep for one conflict:
                                 yours, the package's, or one you correct
  help [command]                 show the help for a command

Examples:

  Show both versions of every conflicting record, yours and the package's:
    $ ath conflicts show

  Keep your version:
    $ ath conflicts resolve <record-id> --choice local

  Take the package's version, saved as a new version of your record:
    $ ath conflicts resolve <record-id> --choice imported

  Write a corrected version yourself, as JSON, saved as a new version:
    $ ath conflicts resolve <record-id> --choice corrected \
        --data '{"...":"..."}'

A package is the folder `ath export` writes. A conflict comes up when you
import a package into the record it came from. It means one record differs
between the two in a way ath cannot decide alone.

These commands change only a temporary file of your choices, never your
training data. When every conflict has a choice, run the same `ath import`
again with --yes. If the package or your record changes in the meantime,
every saved choice is out of date.
```

## ath conflicts show

```
Usage: ath conflicts show [options] [record-id]

show both versions of each conflicting record: yours, and the package's

Arguments:
  record-id      the ID of one conflicting record to show

Options:
  --file <path>  read the conflicts of a record file other than the one in this
                 folder
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help
```

## ath conflicts resolve

```
Usage: ath conflicts resolve [options] <record-id>

choose which version to keep for one conflict: yours, the package's, or one you
correct

Arguments:
  record-id          the ID of the conflicting record

Options:
  --choice <choice>  local keeps yours, imported takes the package's, and
                     corrected uses --data
  --data <json>      all of the corrected record's data, as JSON; needed with
                     --choice corrected
  --file <path>      settle the conflicts of a record file other than the one in
                     this folder
  --json             print the result as JSON, for an agent or a script
  -h, --help         show this help
```

## ath export

```
Usage: ath export [options] <directory>

back up your whole record as a package, a new folder of JSON files that other
programs can read; --share writes a smaller copy for one person

Arguments:
  directory                  the new folder to create for the package; it must
                             not exist yet

Options:
  --exported-at <timestamp>  write this exact UTC time into the package as the
                             time of the export
  --share <access file>      write a shared copy that holds only what this
                             access file allows, for a coach or an app
  --file <path>              export a record file other than the one in this
                             folder
  --json                     print the result as JSON, for an agent or a script
  -h, --help                 show this help

Examples:

  Write a complete package of your record into a new folder:
    $ ath export ./athlete-backup

  Print the result as JSON:
    $ ath export ./athlete-backup --json

  Write a copy for a coach that holds only what an access file allows:
    $ ath export ./for-my-coach --share coach-access.json

Your record stays the live copy. The package is a snapshot: it does not
change when your record changes. It holds every current record, every
earlier version, deletions, frequent device readings, and attached files.

The manifest, the list of files in the package, is written last.

By default the package holds no export time, so two exports of the same
database revision are the same, byte for byte. Give a fixed --exported-at
only when you need a time in the manifest.

With --share, ath writes shared-copy.json into the new folder instead. It
holds only the current records the access file allows. A shared copy cannot
be imported as a record.
```

## ath host

```
Usage: ath host [options] [command]

keep a copy of your record from a host, work on it offline, and sync the
changes; a host is a server that shares a record with a coach or an app

Options:
  -h, --help                     show this help

Commands:
  connect [options] <url>        sign in to a host in your browser, and download
                                 your record from it into a new file here
  sign-in [options]              sign in to the host again in your browser, when
                                 your saved sign-in has ended or is not on this
                                 computer
  sync [options]                 get the changes from the host, then send the
                                 changes you made here
  status [options]               show the host, the changes waiting to be sent,
                                 and the records waiting for you to choose a
                                 version
  resolve [options] <record-id>  choose which version to keep of a record that
                                 changed both here and on the host
  disconnect [options]           forget the host and your saved sign-in; the
                                 copy on this computer stays as it is
  test-kit [options] <url>       check that a host lets you download your
                                 complete record at any time; ends with exit
                                 status 1 when it does not
  help [command]                 show the help for a command

Examples:

  Sign in in your browser, and download your record into a new file here:
    $ ath host connect https://records.example.org --client-id <app ID>

  Get the host's changes, then send the changes you made here:
    $ ath host sync

  See what is waiting to be sent, and records waiting for your choice:
    $ ath host status

  A record that changed both here and on the host waits until you choose.
  Keep the host's version, or keep the host's history with your version on
  top:
    $ ath host resolve <record-id> --keep host
    $ ath host resolve <record-id> --keep mine

  Check that a host lets you download your complete record at any time:
    $ ath host test-kit https://records.example.org --client-id <app ID>

A host is a server that keeps a copy of your record, so you can share it
with a coach or an app. Every other ath command works on the copy on your
computer, even offline.

Your sign-in stays in your computer's password store. A script can put an
access token in ATH_HOST_TOKEN instead.
```

## ath host connect

```
Usage: ath host connect [options] <url>

sign in to a host in your browser, and download your record from it into a new
file here

Arguments:
  url               the host's address, such as https://records.example.org

Options:
  --client-id <id>  the app ID that the host's sign-in provider gave ath
  --athlete <id>    which record to download, when you have more than one on the
                    host
  --issuer <url>    the address of the sign-in provider, when the host does not
                    name one
  --to <path>       the file to create; without it, athlete.ath.sqlite in this
                    folder
  --json            print the result as JSON, for an agent or a script
  -h, --help        show this help
```

## ath host sign-in

```
Usage: ath host sign-in [options]

sign in to the host again in your browser, when your saved sign-in has ended or
is not on this computer

Options:
  --file <path>  a record file connected to a host, other than the one in this
                 folder
  -h, --help     show this help
```

## ath host sync

```
Usage: ath host sync [options]

get the changes from the host, then send the changes you made here

Options:
  --file <path>  a record file connected to a host, other than the one in this
                 folder
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help
```

## ath host status

```
Usage: ath host status [options]

show the host, the changes waiting to be sent, and the records waiting for you
to choose a version

Options:
  --file <path>  a record file connected to a host, other than the one in this
                 folder
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help
```

## ath host resolve

```
Usage: ath host resolve [options] <record-id>

choose which version to keep of a record that changed both here and on the host

Arguments:
  record-id           the ID of the record waiting for your choice

Options:
  --keep <host|mine>  host keeps the host's version; mine keeps the host's
                      history and adds your version on top
  --file <path>       a record file connected to a host, other than the one in
                      this folder
  --json              print the result as JSON, for an agent or a script
  -h, --help          show this help
```

## ath host disconnect

```
Usage: ath host disconnect [options]

forget the host and your saved sign-in; the copy on this computer stays as it is

Options:
  --file <path>  a record file connected to a host, other than the one in this
                 folder
  -y, --yes      disconnect even when records are waiting for your choice
  --json         print the result as JSON, for an agent or a script
  -h, --help     show this help
```

## ath host test-kit

```
Usage: ath host test-kit [options] <url>

check that a host lets you download your complete record at any time; ends with
exit status 1 when it does not

Arguments:
  url               the host's address

Options:
  --athlete <id>    which record to check, when you have more than one on the
                    host
  --client-id <id>  the app ID that the host's sign-in provider gave ath
  --issuer <url>    the address of the sign-in provider, when the host does not
                    name one
  --write           also write one note, and check that the next download holds
                    it; use a test record for this
  --json            print the report as JSON, for an agent or a script
  -h, --help        show this help
```

## ath migrate

```
Usage: ath migrate [options] [file]

update a record made by an older ath to the layout this version uses; shows a
preview, then makes a checked backup before it changes anything

Arguments:
  file                               the record file to update; without it, the
                                     one in this folder

Options:
  --file <path>                      update a record file other than the one in
                                     this folder
  --confirm-migration <database-id>  the record's database ID from the preview,
                                     typed exactly, to confirm from a script
  -y, --yes                          make the update the preview shows, after
                                     you read it
  --dry-run                          show the preview, and change nothing
  --json                             print the preview as JSON, for an agent or
                                     a script; it never updates the record
  -h, --help                         show this help

Examples:

  Preview the update:
    $ ath migrate

  Make the update after you check the preview:
    $ ath migrate -y --confirm-migration <database-id>

  Print the preview as JSON, for an agent:
    $ ath migrate --json

A newer ath can store your record in a newer layout. `ath migrate` moves a
record made by an older ath to that layout. Before its first change, it
makes a backup of the database and checks the backup.

The update never runs on its own. In a terminal, another command that finds
an older record offers to update it first. When it cannot ask you, it stops
and points you here.
```

## ath repair

```
Usage: ath repair [options] [file]

check that what commands read matches each record's saved version, and rebuild
it where it does not, such as after some npm 1.0.0 imports

Arguments:
  file                                    the record file to repair; without it, the one in this folder

Options:
  --file <path>                           repair a record file other than the one in this folder
  -y, --yes                               make the repair, after you read the preview
  --from-revision                         also rebuild the part that commands read where its values differ from the saved version, such as after a direct edit to the database file
  --confirm-revision-align <database-id>  the record's database ID from the preview, typed exactly, to confirm --from-revision
  --expect-revision-align <code>          the code of the list of records the person agreed to rebuild, which the MCP connector passes; nothing is repaired when that list has changed
  --dry-run                               show how many records would change, and change nothing
  --json                                  print the preview as JSON, for an agent or a script; it never repairs
  -h, --help                              show this help

Examples:

  Preview what a repair would fix:
    $ ath repair

  Fix copies that differ only in the order of their fields, as provider
  imports in npm 1.0.0 left them:
    $ ath repair -y

  Rebuild copies whose values differ, such as after a direct database edit:
    $ ath repair -y --from-revision --confirm-revision-align <database-id>

The database keeps each record twice: its saved version, and a copy in
tables that commands read. `ath repair` rebuilds the copy from the saved
version, and never changes the saved version.

Each confirmed repair first makes a backup of the database and checks it. If
a repair fails, the backup stays on disk, so you can restore from it. Trying
again makes another backup.
```
