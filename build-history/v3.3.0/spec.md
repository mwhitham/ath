# Athletic Standard 3.3.0 — profile fields, food targets, and an MCP connector built into `ath`

Status: **in progress; not released.** The profile fields are built. The connector is
built. The decisions are D370–D428 in [decisions.md](decisions.md). Progress is in
[progress.md](progress.md).

Version 3.3.0 does two things in one release (D375):

- Part A lets any coaching app read what equipment an athlete has, when they can
  train, and what they eat or avoid, and adds daily food targets.
- Part B lets an AI agent use every `ath` command from a chat, on the athlete's own
  computer or through a hosted connector that `ath-host` serves.

It follows 3.2.1, which changed no record.

# Part A. Profile fields and food targets

## 1. Why

Every coaching skill asks the athlete about equipment and a training schedule before
it plans. The coaching skill standard lists "goals, experience, current training,
equipment, schedule, limits" as the first step. Until now the record had no place for
the answers. The CrossFit and HYROX skills saved them as free text in coaching notes.
Free text is private (D342), and no program can read "four days a week" from words,
so another app could not use them. Food needs had no place at all, apart from logged
meals.

## 2. What 3.3.0 is

- The athlete profile gains three optional fields, the athlete's own statements
  (D371):
  - `equipment`: what the athlete has or can use, each with a name, an optional
    detail, and an optional place (`home`, `gym`, `work`, or `outdoors`);
  - `training_schedule`: days a week, how long a session can last in seconds,
    preferred days, and a note;
  - `nutrition`: diets, food allergies, food intolerances, and foods avoided.
- A new authored record, `nutrition_target`, holds one daily amount of one nutrient
  from a date. The athlete or a coach sets it, and a coach can change their own
  (D372).
- Each new part has a data category (D373). Food allergies and intolerances are
  `clinical_records`, which is Private.
- When an app changes a record on a host, the parts it cannot read keep their values
  (D374). An app's add, change, or deletion also needs the category of each part it
  writes, at that part's level, and each lap keeps its own hidden summaries when the
  app moves it (D405, D409).
- Migration step 11 records the version, adds the record type, and adds its table
  (D370).
- `ath skill install` updates unedited 3.1.0 and 3.2.0 calculation skills (D370).

## 3. What 3.3.0 is not

- It does not change meal logging. `nutrition_entry` and
  `nutrition_model_interpretation` stay as they are.
- It does not change who may write the profile. The athlete writes it, or an app or
  agent acting for the athlete after the athlete confirms. A coach or a service cannot.
- Part A adds no command. The profile and targets are written with `ath log` and
  `ath correct`, like other records. Part B adds the `ath mcp` commands.
- It removes and refuses nothing. Every 3.2.0 record, package, and database stays
  valid.

## 4. Version and database

Version 3.3.0 is minor (D290): it adds fields, a record type, a table, commands, and
host routes, and removes or refuses nothing. The program, the record, and the
database are 3.3.0 (D366, D370).

Migration step 11 (`spec/sql/migrations/011-version-3-3-0.sql`) inserts
`nutrition_target` into `record_types`, creates the `nutrition_targets` table with
an index on nutrient and date, and records the version. No existing table, column, or
row changes. A 3.2.x program refuses a step-11 database and asks for an update.

A package that declares a version before 3.3.0 cannot hold a `nutrition_target` or
the three new profile fields.

## 5. Shapes

The field reference is [SPEC.md](../../SPEC.md), sections 6.1 and 6.30. An example
profile:

```json
{
  "record_type": "athlete_profile",
  "data": {
    "display_units": "metric",
    "equipment": [
      { "name": "barbell and plates", "detail": "plates to 140 kg", "place": "gym" },
      { "name": "dumbbells", "detail": "pairs from 5 to 25 kg", "place": "home" }
    ],
    "training_schedule": {
      "days_per_week": 4,
      "session_duration_s": 3600,
      "preferred_days": ["monday", "wednesday", "friday", "saturday"],
      "note": "Mornings before work"
    },
    "nutrition": {
      "diets": ["vegetarian"],
      "food_allergies": ["peanuts"],
      "food_intolerances": ["lactose"],
      "foods_avoided": ["peanuts", "mushrooms"]
    }
  }
}
```

An example food target, set by a coach through a host:

```json
{
  "record_type": "nutrition_target",
  "data": {
    "authorship": {
      "author": { "author_type": "coach", "coach": "Example Coach", "coach_id": "6f1c2e4a-3b5d-4c7e-9f80-1a2b3c4d5e6f" },
      "authored_at": "2027-01-04T08:00:00.000Z",
      "evidence": [],
      "content_version": 1,
      "status": "active"
    },
    "nutrient_name": "protein",
    "amount": 140,
    "unit": "g",
    "effective_date": "2027-01-04"
  }
}
```

## 6. Who sees what

| Part | Category | Default for a coach |
|---|---|---|
| `equipment`, and the days, duration, and preferred days of `training_schedule` | `profile_basics` | Optional |
| `training_schedule.note` | `personal_notes` | Private |
| `nutrition.diets` and `nutrition.foods_avoided` | `nutrition` | Optional |
| `nutrition.food_allergies` and `nutrition.food_intolerances` | `clinical_records` | Private |
| A `nutrition_target` record | `nutrition` | Optional |

Every part of the profile also needs `profile_basics`. The generated pages in
`docs/reference/format/data-categories/` list each part.

## 7. Skills and docs

- The tool skill says how to ask for and save the new fields and targets. Allergies
  stay private. An agent never sets a food target.
- The CrossFit and HYROX skills read the profile before they ask, ask only for what is
  missing, and save the answers to the profile after the athlete confirms.
- The coaching skill standard's assessment step reads the profile first.
- The docs site has an upgrade guide for 3.3.0, a release notes entry, and pages for
  the new record type.

## 8. Verification

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.
- `(cd packages/npm && npm ci && npm run typecheck && npm test)`.
- `mobile/scripts/test-apple.sh --mac-only`: a profile with every new field and a
  food target are saved, read back as typed values, and turned into JSON and back.
- The Kotlin test does the same on Android and runs in the `mobile-android` job.

# Part B. The MCP connector

## 9. Why

An AI agent that runs in a terminal can already call `ath`. A person who chats with
an AI app cannot: the app has no terminal, and it cannot read the record. The Model
Context Protocol (MCP) is how AI apps call outside programs. A program that speaks it
offers named tools, and the app lets its model call them.

Part B makes every `ath` command a tool, with its real result returned to the chat
(D377). It runs inside the `ath` program itself (D376), so there is still one
implementation, and it works wherever `ath` runs.

## 10. What the connector is

- `ath mcp serve` is the connector for an AI app on the athlete's own computer, such
  as Claude Code, Codex, Claude Desktop, Cursor, or VS Code. The app starts it and
  talks to it over standard input and output. It needs no account or network.
- `ath mcp install` sets the connector up in the athlete's AI apps, and asks what
  the apps may see (D378, D379). `ath mcp status`, `ath mcp access`, and
  `ath mcp remove` show, change, and remove that setup.
- `ath-host` gains a hosted connector at `/mcp`, for Claude on the web, on the
  desktop, and on a phone, and for ChatGPT on the web (D381). As read on 27 December
  2026, OpenAI's help pages offer a custom connector only to ChatGPT Business,
  Enterprise, and Edu workspaces, on the web, and not in the phone apps. The athlete
  signs in, and chooses where the record lives (D380):
  - on their computer, which keeps one connection open to the host with
    `ath mcp link`, so chat works while the computer is on;
  - or a copy on the host, kept in step with `ath host connect`, so chat works at
    any time.
- `ath-host` takes on the duties of storing other people's records as features any
  operator gets (D382).

## 11. Commands

`ath mcp` is a command group in the "Set up" help group.

| Command | What it does |
|---|---|
| `ath mcp serve [--app <name>] [--file <path>]` | Run the connector for one AI app. The app starts it; a person does not. |
| `ath mcp install [app...] [--file <path>] [--access <level>] [--share <category>]... [--changes] [-y, --yes] [--json]` | Set up the connector in AI apps, and choose what they may see. |
| `ath mcp status [--json]` | List the apps that have the connector, its version, the record, the access, and any hosted link. |
| `ath mcp access [app] [--access <level>] [--share <category>]... [--changes] [--json]` | Show or change what one app, or every app, may see. |
| `ath mcp remove [app...] [-y, --yes] [--json]` | Take the connector out of AI apps. |
| `ath mcp link <address> [--file <path>] [--json]` | Link this computer to a hosted connector, and keep the link running. |
| `ath mcp unlink [--json]` | End the link and remove its sign-in and its login item. |

`--access` is `full`, `read-only`, or `choose`. `--share` names a data category, and
is used with `choose`. `--changes` lets the apps also add, change, and delete records
of the shared kinds. A deleted record keeps every version of it; erasing a record for
good stays an owner action (13.1). An app set up by hand, with no settings, has full
access, as the terminal does. `ath mcp access <name> --access <level> [--file <path>]`
gives such an app settings of its own: a name of up to 40 lower-case letters, digits,
hyphens, or underscores that is not one of the apps in 14.1, and the record in this
folder or the one `--file` names. `--file` with the name of such an app that has
settings changes its record. `ath mcp remove <name>` clears them, and the athlete
takes the entry out of that app. `ath mcp remove` marks every app whose settings it
clears or whose entry it takes out, both such apps and the apps in 14.1. The
connector then refuses that name when it starts and on each request of a connector
that still runs, because with no settings it would have full access (D392, D399).
`ath mcp install` takes the mark off once it has written the app's entry, and
`ath mcp access` once it saves the settings. `ath mcp status` lists such apps with
their record and access. Every `ath mcp` command that changes `mcp.json` does it
under a lock on the file as it is then, so two commands that each wait on a
question or a sign-in never undo each other's change.

The settings live in one file outside the record, owned by the athlete and readable
by no one else: `mcp.json` in the Athletic Standard settings folder. It also holds the
computer's hosted link, if any; the running link writes its state to
`mcp-link-state.json` beside it, so it never rewrites `mcp.json` while an install
writes it. The folder is `~/Library/Application Support/athleticstandard` on macOS,
`$XDG_CONFIG_HOME/athleticstandard` or `~/.config/athleticstandard` on Linux, and
`%APPDATA%\athleticstandard` on Windows. `mcp.json` holds, for each app, the record
path and its access. A record never holds which apps may read it, because a copy of the record
must not carry another computer's permissions.

## 12. Tools

### 12.1 One tool for each command

Every command in the command table that runs on its own becomes one tool. That is 52
today. The `ath mcp` commands are not tools: a connector does not start another
connector. The one tool with no command is `preview` (12.4). A test fails when a
command has no tool, or any other tool names no command.

- **Name:** the command's path joined by underscores, such as `log`,
  `records_list`, and `connect_whoop`. The root command's `--update` is `update`.
  Names use only lowercase letters, digits, and underscores, and stay under 55
  characters, which every app accepts.
- **Title:** a short plain-English title, such as "Log a workout or report", from the
  tool table in `src/mcp/catalog.rs`. That table adds what an AI app needs to each
  command in the command table, and a test fails when the two differ.
- **Description:** the command's description from the table, which is already
  plain English (D368), and what the tool returns.
- **Hints:** `readOnlyHint`, `destructiveHint`, `idempotentHint`, and
  `openWorldHint`, set explicitly on every tool from the tool table.
  A read sets `readOnlyHint: true`. `delete`, `key_clear`, `disconnect`, `sync_off`,
  `host_disconnect`, `erase`, `migrate`, and `repair` set `destructiveHint: true`.
  Commands that call a provider, a model, or a host set `openWorldHint: true`.

### 12.2 Inputs

Each argument and option becomes one input, with the same name in snake case. The
type comes from the table: text, a whole number of at least 1, true or false, or a
list for repeated options and the last argument when it takes several words. The
tool table adds what the help text only describes today: the allowed values,
taken from the model's own lists (record types, quantities, calculations, providers,
gateways, erasure reasons); whether a value is a day, a UTC time, JSON, a
`name=value` pair, or a path; and which inputs go together, which the tool's
description states.

The connector supplies some inputs itself, and no tool offers them:

- `--file`: the record set at install. An agent cannot point a tool at another file.
- `--json`, `--yes`, and `--dry-run`: the connector chooses them (12.4).
- The typed confirmations `--confirm-erasure`, `--confirm-migration`, and
  `--confirm-revision-align`: only the athlete supplies them (12.5).
- `--expect-erasure` and `--expect-revision-align`: the code of the list the athlete
  confirmed in the form, which the connector passes with the typed ID (12.5).

The connector runs the command in the same process through the one command-line entry
point, with standard input, output, and error held in memory, so every check and
refusal the terminal has applies unchanged. Nothing reaches the real standard output
except MCP messages.

### 12.3 Results

Every tool returns the command's real result:

- `structuredContent`: the result as one JSON object. A list is wrapped, such as
  `{ "records": [...] }`.
- `content`: one short summary line, then the same JSON as text. Claude Code and
  Codex read the structured result, and Claude chat reads the text, so both carry the
  whole result. The summary line of a save says what the result says happened:
  "Nothing was saved" when `write_confirmed` or `sync_on` is false, "Nothing
  changed" when `already_on` is true, and "Done" otherwise (D406).

A command that saves something reports what it saved: the record IDs, revisions, and
the saved records. The command line prints these as text today. Each command also
hands the same result to the connector through a new result slot in the command
context, so the terminal output stays as it is (D377). `ath import --yes` writes
nothing when a package holds a field or a record this version cannot read. It then
reports its preview, which says `write_confirmed: false`, so the summary line says
"Nothing was saved" (D415).

A refusal returns `isError: true` with the command's own message, such as `ath:
--revision is required`. An unknown tool name or a malformed call is a protocol
error. Large lists stop at the command's own `--limit`, and the tools that can return
many items say so in their description and ask Claude Code to keep up to 500,000
characters (`_meta["anthropic/maxResultSizeChars"]`). `ath records list` takes no
offset. Its result ends with `more`, which is true when more records match past the
limit. `--newest`, the `newest` input, lists the most recently saved records first.
The order is by when each record was added, not when it happened, so after an import
of older data the most recently saved workout may not be the latest one. The
`records_list` description tells an app to ask again with a larger `limit` while
`more` is true, and to compare `start_at`, before it names the latest workout. With
chosen data, the connector reads the list again with the command's checked inputs and
keeps only the records the app may see. A hidden record takes no room in the list and
is never counted in `more` (D417).

### 12.4 Saving a change

A tool that saves something runs in two steps, as the command line does:

1. The read-only `preview` tool takes the name of a saving tool and its inputs, and
   returns exactly what that tool would save, without saving anything. It asks any
   follow-up questions `ath log` has, such as which benchmark a score belongs to.
   The agent shows the preview to the athlete in the chat.
2. The saving tool saves. The chat app asks the athlete first with its own approval
   prompt, such as "Allow once" or "Always allow" (D378). `ath` adds no second
   prompt for an ordinary change.

Each saving tool checks that what it saves matches the record as previewed. A tool
that takes a revision refuses a stale one. For `log`, `grade`, and `apply`, the
connector keeps each preview it showed for an hour; a save of the same call, with its
inputs in any order, plans again and is refused when the new plan differs, apart from
new record IDs and the time the plan takes from the clock (D409, D415). A save with
no preview shown in that process is not checked. The host's copy, which saves with its own code,
makes the same check. The hosted connector also remembers which record answered
each preview. So the save of a call whose preview it still remembers never reaches
another record. A `log`, `grade`, or `apply` save of that call is compared with the
plan shown, whichever home of the record it reaches (section 15.3, D404).

### 12.5 A change that cannot be undone

`erase`, `migrate`, and `repair` with `from_revision` cannot be undone. On the
terminal they ask the person to type the record ID or the database ID. Through the
connector, `ath` asks the same in a form the chat app shows (MCP elicitation): "Type
the record ID 0193… to erase this record and every record that depends on it
permanently: 9 records and no files. This cannot be undone." The form for `repair`
says how many records it rebuilds. The change runs only when the athlete accepts
and the typed ID matches. Declining, cancelling, or a wrong ID changes nothing. An
app that cannot show forms gets a refusal that gives the exact terminal command
instead. No terminal reaches a copy on a host, so for `erase` on a copy that refusal
names what works there (section 15.3, D427). The connector builds the command from
the command's words: the inputs, `--file` with the record's path when the record is
on the athlete's computer, and the ID. Without
that path, as through a hosted connector, the refusal also says to run the command in
the folder that holds the record, and to add `--file` with the file's path when the
record's file is not named `athlete.ath.sqlite` (D425). Each word is quoted
for the athlete's shell, so the command runs as printed (D418).

The typed ID holds only for the list the form named (D403). For `erase` the list is
each record with its revision and each attached file. For `repair` it is each record
it rebuilds from its saved version. The connector passes the list's code to the
command, as `--expect-erasure` or `--expect-revision-align`, and the command refuses
when its own list differs, in the step that makes the change. When the list changed
after the athlete saw the form, nothing changes, and the app calls the tool again so
the athlete sees a new form. A change elsewhere in the record, such as a wearable
sync, leaves the answer in force.

### 12.6 Secrets and sign-in

A secret never passes through the chat: the API key for `key set`, a provider app's
client secret, a Garmin personal key, the address a Withings sign-in ends on, or a
sign-in to a provider or a host. The command asks through one hook
(`Services.person`) that the connector fills, and that the terminal leaves empty:

- **A secret, or a pasted address**, is typed on a page that `ath mcp serve` serves
  on `127.0.0.1` for this one step (section 14.2 describes the page's checks). The
  chat app is asked to open the page's link (MCP URL elicitation). The tool returns
  only the command's result, never the value.
- **A provider's or a host's sign-in page** is the link the app is asked to open. The
  command's own loopback listener takes the browser's answer, as on the terminal. A
  declined link ends the wait at once, and nothing is saved.

On MCP 2025-11-25 the connector asks the app with `elicitation/create` while the
tool call waits. On MCP 2026-07-28 a server cannot ask the app anything, so the tool
returns an "input required" result with the link, sealed to the call's inputs. The
command keeps running in the connector, kept under a random ID inside the sealed
state, and the app's next call with the athlete's answer finds it. Each step is used
once and ends after 10 minutes. An app that cannot open links gets a refusal that
gives the terminal command.

A linked computer refuses these tools even when its host sends one (D384).

### 12.7 Files and photos

An agent on the athlete's computer can name a file on it for `import`, `export`,
`log` and `correct` attachments, and `host connect --to`, as a terminal user can.
Every path must be a full path, because the connector runs beside the record, not in
the folder the app works in. Every path is shown in the chat app's approval prompt.

Through a hosted connector, a tool cannot name a file on the linked computer, and a
command that needs a secret or a browser on that computer is not run (D384). The
refusal says to run it on the computer. A photo the athlete sends in the chat
reaches `log` through the chat app's own file upload, and the host passes its bytes
to the computer. The host fetches only the addresses the chat app gives for uploaded
files.

- Through a hosted connector, `log` and `correct` take a `photos` input: the file
  objects ChatGPT passes for files the athlete uploaded (`download_url`, `file_id`,
  and maybe `mime_type` and `file_name`). The tools list it in
  `_meta["openai/fileParams"]`. Claude passes files only to connectors listed in its
  directory, through its file extension (`io.modelcontextprotocol/files`), so a
  private host gets none from Claude.
- The host downloads each file from its `download_url`, which must use HTTPS, and
  never from any other input. It looks up the address itself and connects only to
  the public addresses it checked, after every redirect, with at most 3 redirects and
  60 seconds for each download. It stops reading past 25 MiB for the call, takes
  only PNG, JPEG, WebP, and PDF, and never logs an address or a file. Each file is
  named by its `file_name`, or else its `file_id`.
- For a linked computer, the host passes the bytes in the call's `files`, at most 10
  files and 25 MiB together, so a call fits one message on the link. The chat app's
  addresses never reach the computer. For the copy on the host, the host attaches the
  files in its own save, under their real names, with a receipt that includes each
  file's fingerprint, so different photos with the same words are not taken for a
  repeat.
- The computer checks each file's first bytes (PNG, JPEG, WebP, or PDF), writes it
  to a private folder for that one call, attaches it as `ath log --attachment` does,
  keeping its name, and removes the folder when the call ends. The summary names the
  file, not where it was written. Chosen data needs `attachments_and_files` for a file
  to be added, by `log` or by `correct`: each attachment is a record of its own,
  whatever the record it is attached to. A long name is cut to 200 bytes, keeping
  its extension.
- On a hosted connector, `preview` has its own `photos` input, listed in its
  `openai/fileParams`, and the host downloads those files for the previewed `log` or
  `correct`, so the preview shows the attachment the save adds. A `photos` key inside
  `preview`'s `inputs` is refused.
- A call on the athlete's own computer names full paths instead, and carries no
  files.

### 12.8 Who wrote it

A record saved through the connector names the AI app as its agent: the app's name
from the install, and its version when it is a version number (`RecordActor::Agent`).
This covers a link and a deletion too: `ath link` and `ath delete` take the app's name
through `--agent`, as `ath log` and `ath correct` do (D416).
A coaching note or another authored record also names the model, which the tool asks
for.

### 12.9 Views

The tools that list workouts and readings point to two views that AI apps able to
show them draw beside the answer. MCP Apps (`io.modelcontextprotocol/ui`,
specification 2026-01-26) is the standard for these views.

- `records_list` points to the workout list, `ui://ath/workouts.html`. `series` and
  `recordings` point to the readings chart, `ui://ath/readings.html`. Each tool names
  its view in `_meta.ui.resourceUri`, and in the older `_meta["ui/resourceUri"]`
  beside it. ChatGPT reads `_meta.ui.resourceUri`, so `openai/outputTemplate` is not
  written.
- Each view is a resource of type `text/html;profile=mcp-app`. `ath mcp serve` and
  `/mcp` both offer resources, name the extension in their capabilities, and serve
  the same pages. The tool list is the same for every app (D395).
- The views are built into `ath`, hold all their code inline, and call nothing
  outside. Their resources list no outside origins, so the app keeps its strictest
  content security policy. A view draws only the result the app hands it, so an app
  with chosen data sees no more in a view than in the result. The readings chart
  draws no positions, and says so.
- Every tool still returns its whole result as text and JSON, because most apps show
  no views; Claude Code shows none.
- The workout list never says "No workouts" by itself. A result does not say which
  type the app asked for, so a result without a workout says "No workouts in this
  answer". When `more` is true, the view adds "The record holds more records than
  this answer shows." (D417, D422).

### 12.10 Protocol

The connector uses the official Rust MCP library (`rmcp`) and speaks MCP 2026-07-28
and every earlier version the library knows, because Claude Code and Claude chat use
2026-07-28 while Codex and VS Code still start with an earlier one. It answers
`server/discover` at once and does no network work before its first reply. The tool
list is the same on every connection.

## 13. Access

### 13.1 Levels

- **Full access:** every tool, with the whole record, as on the terminal.
- **Read only:** every tool that only reads, with the whole record. No tool that
  saves is listed.
- **Choose what to share:** the athlete ticks data categories (the same categories a
  coach or app is given, D340). Reads are filtered by the same access filter the host
  uses. A total, a series, a recording, or a calculation runs only when every input's
  category is shared. The athlete can also allow changes in those categories. Owner
  actions are not listed: keys, provider connections, pulls, schedules, host
  commands, a complete export, imports, erasure, migration, repair, skills, models,
  and updates.

A refusal of an owner action says the action is for the record's owner and names the
access that lists it: full access for an action that changes something, such as
erasure, and full access or read only for one that only reads, such as `check`. It
then says how to change the app's access. Naming only full access for a read would
point the athlete to more access than the tool needs. Through a hosted connector, a
tool that no access can use where the record is gets the refusal that is true there
first: a tool that needs a secret or a sign-in, and a tool that does not run on a
copy on the host (D428). Naming an access for such a tool would send
the athlete to approve the app again for nothing.

With chosen data:

- A series, a time range of recordings, and a calculation are checked from their
  inputs before the command runs, so a refusal says nothing about what the record
  holds. A position needs `location`; any other recorded quantity needs
  `workout_streams` and the category it has outside a workout, such as
  `continuous_heart` for heart rate. A calculation runs only when every category its
  quantities can have is shared, and a shortened receipt that cannot be checked in
  full is refused.
- A record the app may not see gets the command's own answer for a missing record,
  word for word: the connector swaps its ID for one no record has, runs the command,
  and puts the ID back. Deleted and erased records count as unseen.
- A failed call returns only the command's message, never the record it read.
- Reading by calendar day uses the athlete's saved time zone, which is location
  data, so without `location` the app must give `timezone` or exact UTC times.
- A correction's `data` must be a whole record object. A correction that would remove
  a retired field the app cannot read is refused (D393).
- An app writes each part of a record only with the operation on that part's
  category, at that part's level, such as `add` on `location` at the detail level for
  a workout's route (D405, D409). An add links only to records the app can see. A
  change or a deletion names only a record the app can see; any other gets the
  answer a missing record gets. A deletion takes every part of the record, so the
  app must read each part that has its own category and hold `delete` on it; free
  text and links go with the record. A change keeps each part the app cannot read.
  Each lap's hidden summaries stay on that lap, matched by its times, by a label no
  other lap has, or by its start or end time alone. A lap with a hidden summary that
  cannot be matched to exactly one lap is refused with the reason. A misspelled field
  name, or a value of the wrong kind, is refused as invalid data before any part is
  put back.
- On a host, an app writes only on days its data window holds, so it can read the
  record back (D415). An add needs the record's day inside the window of `add` on
  the record's category and on each part's category. A derived record, such as a
  saved calculation, also needs its day inside the window of each input's category,
  because the read filter checks those categories on that day (D341). A change that
  moves a record needs the new day inside the window of `change` on the record's
  category and on each part it changes. Each stored part must read the same on the
  new day as on the old one: a part the app reads stays readable, and a part hidden
  from it stays hidden. A change that adds an input to a derived record needs that
  input's category on the record's day. A refused write changes nothing and gets
  `403 permission_denied` with the reason.

### 13.2 Where the athlete chooses

- **On the computer:** `ath mcp install` asks once, and `ath mcp access` changes it
  (D378). The choice is kept until the athlete changes it.
- **Through a hosted connector:** after the athlete signs in, the first call from a
  new chat app returns a link to the host's approval page. The athlete signs in there
  too, sees the app's name, and chooses the same three levels. The host keeps the
  choice for that app and record until the athlete changes or ends it there.

## 14. Install

### 14.1 The menu

`ath mcp install` lists every AI app it can set up, with the ones found on this
computer already selected. The athlete can unselect any, or select others (D379).
An app counts as found when its own command is on `PATH` or its settings folder
exists.

| App | Name for `ath mcp install` | Where `ath` adds the connector |
|---|---|---|
| Claude Code | `claude-code` | `claude mcp add -s user ath -- <ath> mcp serve --app claude-code`; Claude Code's own command, because Claude Code rewrites `~/.claude.json` while it runs |
| Codex | `codex` | `[mcp_servers.ath]` in `$CODEX_HOME/config.toml` (`~/.codex/config.toml`), with `tool_timeout_sec = 600`, because Codex gives a tool 60 seconds by default |
| Claude Desktop | `claude-desktop` | `mcpServers.ath` in `claude_desktop_config.json` in Claude's settings folder |
| Cursor | `cursor` | `mcpServers.ath`, with `"type": "stdio"`, in `~/.cursor/mcp.json` |
| VS Code with Copilot | `vscode` | `mcpServers.ath`, with `"type": "stdio"` and `"tools": ["*"]`, in `$COPILOT_HOME/mcp-config.json` (`~/.copilot/mcp-config.json`) |
| Gemini CLI | `gemini` | `mcpServers.ath` in `~/.gemini/settings.json` |
| Antigravity CLI | `antigravity` | `mcpServers.ath` in `~/.gemini/config/mcp_config.json` |
| Devin | `devin` | `mcpServers.ath` in `~/.config/devin/mcp_config.json` (`%APPDATA%\devin\mcp_config.json` on Windows) |
| Grok Build | `grok` | `[mcp_servers.ath]` in `~/.grok/config.toml` |

`<ath>` is the absolute path of the installed `ath` program, and every entry runs
`<ath> mcp serve --app <name>`. The record and the access are in the settings file
(section 11), so changing them never changes an app's entry. An entry is added at
the user level only, never in a project file, because a project file would hold this
computer's paths and could be shared.

A file is read, changed with every other entry and setting kept, and replaced in one
step with the same permissions. The new text goes to a file only its owner can read
until it takes the old one's place. A settings file that is a link, as dotfile
managers make, is followed, so the file it points to changes and the link stays. JSON
keeps its key order and TOML keeps its comments; an inline `mcp_servers = { ... }`
table becomes a table of its own, with the other servers kept. A file that is not
plain JSON or valid TOML, such as JSON with comments, is left alone, and the app is
reported as not set up.

Each app's record and access are saved before any entry is written, because an app
with an entry and no settings has full access (section 11). An app whose entry cannot
be written keeps the settings it had. Claude Code's old entry is taken out before the
new one is added, because `claude mcp add` refuses a name it already has. When the add
fails, `ath` adds the old entry back with `claude mcp add-json`, whatever program it
starts, and says so (D400).

An entry named `ath` that starts another program is shown by its program alone,
because its arguments can hold a key, and replaced only when the athlete agrees: at
the terminal, or by ticking it on the page. With `--yes` it is left alone and
reported. An entry that starts any `ath` program's connector, or this
program's, is Athletic Standard's. An install updates it in place: it sets the command
and the arguments, and keeps every other key the athlete gave it, such as `env`, a
longer `tool_timeout_sec`, or a shorter `tools` list. For Claude Code, an entry with
such keys goes through `claude mcp add-json`, with the entry as one argument. Its
values are on that command line while `claude` runs, where other users of the
computer can read them, because Claude Code offers no other official way to add
them. No message, page, or report shows them: a failure shows the entry as
`<entry>`, and each value of 4 or more characters from it as `<hidden>` in what
`claude` printed. When no chosen app can be set up, the command changes nothing,
installs nothing, and exits 1.

Then it asks what the apps may see (13.1), and which record they use: the record in
this folder, a path, or a new record that it creates with `ath init`. A record that
exists is opened to read first, so a file that is not a record is refused. With `--yes`,
it sets up the apps named, or every app found, with `--access`, which it needs, and
`--file` or the record in this folder. It never creates a record with `--yes`.

`ath mcp status` reads each app's file itself, because `claude mcp list` and
`claude mcp get` start every server to check it. It reports each app as set up (with
the `ath` version its program reports), set up with a missing program, holding
another program's entry, removed by hand, found but not set up, or not found. A
command named without a folder, such as `ath`, is looked up on `PATH`, as the app does.
`ath mcp remove` takes out only Athletic Standard's entries, and the apps' settings.
Without app names it covers every app that has the connector or settings, apps set up
by hand included, and asks first, or needs `--yes` when there is no terminal.
`ath mcp status --json` gives another program's entry as its `command` alone, with no
`args`.

### 14.2 When an agent runs it

An athlete can ask an AI agent to run `npx -y athleticstandard@latest mcp install`.
The agent has no terminal to show the menu in, and most agents show a command's
output only when it ends. So `ath` starts a second `ath` process for a page with the
same menu and questions, prints the page's address, and ends at once. The agent
passes the address on. Then `ath` opens the browser through a file only the athlete
can read, which sends the browser on to the page, so the address is never on a
command line other users of the computer can read. Nothing waits for the browser.

The page listens on `127.0.0.1` for 10 minutes, at an address with a random path,
and takes one submission. A request must name that host and port, and must arrive
within 10 seconds, so a slow one cannot hold the page. A submission must carry the
page's `Origin` and a random value written into the form, and one that arrives after
the 10 minutes is refused. The page is not cached and cannot be framed. On Windows the
page process gets none of the first process's handles, so a pipe an agent reads ends
when the first process does. After the submission, the page shows what was set up,
and `ath mcp status` shows it too. With `--yes`, it asks nothing, for scripts.

`ATH_NO_BROWSER`, when set, stops every `ath` command from opening a browser; the
address is printed instead.

### 14.3 A program that stays where it is

The registered command must keep working, so `ath` registers the installed program,
never a temporary copy:

- Run through `npx`, `pnpm dlx`, or `bunx`, the program sits in a cache that can be
  cleared. So `mcp install` first installs the same version for the user with
  `npm install -g athleticstandard@<version>` (or `pnpm add -g`, or `bun add -g`),
  after the athlete agrees, and registers the program it put in the global package
  folder. If that install fails, no app is changed.
- A global npm, pnpm, or bun install registers the program under the package path the
  npm launcher reports, which keeps the link pnpm and bun leave, so an update does not
  move it. A release archive or `cargo install` registers its own program. A copy in a
  project or a source folder is registered with a note that the apps start it from
  there.
- `ath --update` points every app whose entry starts a missing `ath` program at the
  installed program, for example after a change of Node.js version moved the global
  package folder. It does so even when the update itself cannot run, such as without
  the npm registry.
- `ath mcp status` reports a registration whose program is missing.

`ath mcp serve` ends as soon as its standard input closes: every page or sign-in
link it was waiting on is declined, and a command still running cannot keep the
process for more than 2 seconds. It reads its app's settings again before each
request, so an `ath mcp access` change reaches an app that keeps the connector
running, such as Claude Desktop, from its next request, and it tells the app when
its tool list changed. On Windows, `ath --update`
asks the athlete to close their AI apps first, because a running program cannot be
replaced, and waits at a terminal until they press Enter. The npm launcher installs
the update only after `ath` ends.

## 15. The hosted connector in `ath-host`

### 15.1 The address and sign-in

`ath-host` serves MCP at `<public address>/mcp`, through the same operation table as
every other route, so its description is generated (D271). Sign-in follows the MCP
rules and the provider-neutral sign-in of D260:

- `/.well-known/oauth-protected-resource/mcp` names `<public address>/mcp` as the
  resource and the sign-in provider as the only authorization server.
- A call without a valid sign-in gets 401 with a pointer to that page.
- The host checks the token's signature, issuer, expiry, and that its audience is the
  `/mcp` address. The person is the issuer and subject, as for every host route.
- Chat apps register themselves with the sign-in provider (client ID metadata
  documents, or dynamic registration), so the host accepts any client ID on `/mcp`
  and asks the athlete to approve each new app (13.2).
- The token is never passed on to the athlete's computer or to anyone else.

WorkOS AuthKit is the documented sign-in. Another OpenID provider works when it
supports the same parts. `ath-host check-sign-in` reads the provider's published
settings and says in plain English what Claude or ChatGPT would refuse: the
sign-in and token addresses, which must be whole `https` addresses, PKCE with S256,
the issuer in sign-in replies, client ID metadata documents, dynamic registration,
and the `/mcp` resource. With no problem, it says that the settings look right and
that a real sign-in from a chat app is the final test.

### 15.2 The record on the athlete's computer

`ath mcp link <address>` signs the computer in through the browser, with the host's
public client for computers, and keeps its sign-in in the system password store. It
adds a login item (a launchd agent, a systemd user service, or a Task Scheduler task)
that starts `ath mcp link --run` when the athlete logs in, and starts it again after
it fails. That process keeps one WebSocket open to the host.

- The address is the host's own address or its `/mcp` address. `ath mcp link` reads
  `/v1/capabilities` for the link address and the computer client ID, and refuses a
  link address on another host name. Plain `ws://` and `http://` are allowed only to
  exactly `127.0.0.1`, `localhost`, or `[::1]`.
- Every sign-in to a host (`ath mcp link`, `ath host connect`, `ath host sign-in`,
  `ath host test-kit`, and renewals) refuses protected-resource metadata whose
  `resource` is not the address it was read from, ignoring a trailing slash and the
  case of the scheme and host name (RFC 9728 section 3.3). So a host must publish
  its own `public_url` as its resource. The host API takes a token whose audience
  is `sign_in.audience` or that `public_url`. With most providers
  `sign_in.audience` is `public_url`. With WorkOS it is the environment's client
  ID, which WorkOS gives every app registered by hand (D397).
- It first checks that the computer has a password store it can use, and stops with
  nothing changed when it has none. It signs in, then opens the link once to check
  that the host accepts it. Only then does it save the sign-in, the settings, and the
  login item. If the check fails before its hello is sent, or the host refuses it,
  nothing changes. If the host does not answer the hello, or the connection ends
  after it, the host may already count this computer as linked, so the command says
  so and asks the athlete to run `ath mcp link` again (D425). Run again for
  the same host, it reuses the saved sign-in. When it
  links the same record on the same host again with the saved sign-in, it saves the
  check's new link identity in the earlier link as soon as the host welcomes the
  check, so the earlier link still links if a later step fails (D407).
- A computer has one link; linking to another host replaces it. Run from `npx`, it
  installs `ath` for the user first, as `ath mcp install` does (14.3).
- Each `ath mcp link` makes a new link identity for the computer, a random ID saved
  with the link settings, and sends it in the hello (D407). The computer that last
  ran `ath mcp link` for a record keeps the link: the check's hello says
  `new_link`, and the host closes another computer's live link of the record with
  4003. A hello from `ath mcp link --run` links only while the host's row names that
  computer, so an old computer that wakes is refused with 4003 and never takes the
  link back. A hello without an identity links only while no computer with one
  holds the record.
- `ath mcp unlink` sends `goodbye` in place of `hello`, with the identity. The host
  links nothing for it and never ends another computer's link. It forgets the link
  only when the row names that computer and is not unlinked, and closes with 4006
  and a reason that says what it did. A running link that closes with 4006 after
  `ath mcp unlink` is forgotten the same way. A forgotten link does not block a
  later `ath mcp link`. After a saved 4003, `ath mcp unlink` does not reach the
  host, because another computer holds the link.
- The `--run` process stays stopped when the host ends the link on purpose (close
  codes 4000 to 4003; 4005 when the person links as many computers as the host
  allows; and 4006 when the host forgot the link for a goodbye from another
  computer with the same link settings), when the sign-in is refused, or when the
  athlete runs `ath mcp unlink`. The host refuses a `--run` hello with code 4003
  when another computer ran `ath mcp link` for the record after this one, and with
  code 4002 when it holds no link of the record for this computer, as after that
  other computer's `ath mcp unlink` (D407). After any other close it links again,
  waiting 2 seconds and doubling each time up to 5 minutes; close codes 1001 and
  4004 start again from 2 seconds. It links again at once after the computer wakes.
  It answers the host's pings while a call runs, runs each call on its own thread,
  and waits up to 60 seconds for running calls before it stops.
- `ath --update` points the login item at the installed program when the old one is
  gone, and starts the link again when it runs an older version or is not running.
  On Windows it stops the link's task before the update. An "update needed" stop
  (4000) is cleared by the update.
- A stop the athlete must act on is saved with the host's close code and lasts
  across logins until `ath mcp link` runs again, so two computers with copies of one
  record do not take the link from each other at each login.
- The computer applies the chat app's approval as the host sends it; it keeps no
  limit of its own. Before each call it reads the record's database ID again: a
  replaced record file refuses the call and links again under its new ID.
- On Windows the login item starts the installed `ath.exe`, which runs in a terminal
  window titled "Athletic Standard link" (D396, which replaces D394). The window's
  first line says that closing it stops the link until the next login or the next
  `ath mcp link`, and closing it ends the link with status 0, so Task Scheduler does
  not start it again. QuickEdit is off in the window, so a click cannot pause the
  link. `ath --update` stops the link before the install, because Windows cannot
  replace a program that is running, and the run after the install starts it
  again, even when the skills could not be refreshed. For a Cargo or release-archive
  install it tells the athlete to close the window first. Programs the link starts, such as PowerShell for the password
  store, start with no window of their own. On a stop
  from the system (SIGTERM, SIGINT, SIGHUP, or a console event on Windows), the link
  takes no new calls, finishes running calls for up to 15 seconds, and closes with
  1001, or with 4006 after `ath mcp unlink`. At start it removes `ath-received-*`
  folders of this user that nobody changed for 15 minutes.
- `ath mcp unlink` tells the host itself, with the saved sign-in, before deleting it,
  prints what the host did, and reports when the host could not be reached. A host
  that refuses the goodbye with 4001 has the computer unlinked already. It checks
  that the password store removed the sign-in, and exits 1 with the item's name when
  it did not.
- A rate-limit or server error from the sign-in provider (408, 425, 429, or 5xx)
  means try later, after any `Retry-After`, never that the sign-in was refused.
- `ath mcp link` and `ath mcp unlink` are not tools, so no chat can start a sign-in or
  add a login item (D384).

The host sends each tool call over that connection, and the computer runs it with the
same tool code as `ath mcp serve`, with the access the athlete chose for that chat
app. The host keeps a short queue for each computer, so calls the app makes at the
same time wait their turn. When the computer is off or asleep, the tool returns a
plain message that the computer is offline. A call is never queued for later.

- Only the host's computer client links: `/v1/links` refuses a token issued to any
  other app, and refuses every link when the host names no computer client.
- The host pings every link every 30 seconds, and the computer answers while a call
  runs too. A link that missed a ping gets no new call. A link silent for three pings
  is closed with code 4004, and the calls waiting on it end at once with a message
  that the computer went offline.
- A call waits at most a minute for its turn, then is refused as busy with nothing
  sent. A call that runs out of its 10 minutes for an answer keeps the computer's turn
  until its late answer arrives or the link ends.
- A message on the link may be up to 48 MiB. The host reads up to 64 MiB, and an
  answer over 48 MiB is refused for that call only, with a message to ask for less;
  the link stays. An answer leaves out the command's printed text when it carries the
  parsed result.
- The host allows for a connection as slow as 256 KiB a second: sending a call gets
  30 seconds and time for its size, and while a call waits, the link may be silent
  long enough for a 48 MiB answer, about 5 minutes, because the computer's answers to
  pings queue behind a large answer.
- Once a call gets its turn, the host checks again that the approval stands with the
  same access, so a withdrawn app's waiting calls send nothing.
- When the approved record is not linked but another record of the same person can
  answer, for example after the record file was replaced, the call gives the approval
  link for that record instead of saying the computer is offline.
- A call of `erase`, or of `repair` with `from_revision`, carries the code of the list
  the athlete confirmed beside the typed ID (12.5). The computer passes it to the
  command. It refuses such a call that brings the ID without the code, and changes
  nothing.

### 15.3 A copy on the host

When the athlete keeps a copy on the host, the host runs the tools on that copy with
the same command code, through the host's own write path, so retries do not write
twice and the athlete's computer receives the changes on its next `ath host sync`.
Commands that need the athlete's computer are refused with a plain message: provider
connections, pulls, schedules, keys, skills, models, imports from files, exports to a
folder, and updates. `migrate` and `repair` are refused on the copy too, and each
refusal says what is true for a copy and the route that works (D424). The host opens
a copy only at its own SQL step, and the operator updates every copy with `ath-host
migrate`. The host has no repair, and a repair on a computer saves no revision for
`ath host sync` to send. `grade` runs on the copy.

`erase` runs on the copy for a chat app the athlete approved with full access, with
the record ID the athlete typed in the form (D427). Its preview runs
`ath erase --json` on the copy, so the form names the same list and counts as on a
computer. Its save goes through the host's own erasure, which the host API's erasure
uses too. That erasure refuses when the list is not the one the athlete confirmed, and
when the record is not active, such as one frozen for a move while the form waited. It
notes an erasure intent in the directory for each record on the list, with the revision
the athlete confirmed and the stored name of each file. It erases them in one write
under the access epoch, removes each listed file by its stored name, from the bucket
too, and then completes each note. A host that starts finishes an erasure that
stopped, and `ath-host restore` erases each record again after it restores an older
backup (D264). An erasure that erased nothing takes back its notes at once. When the
host cannot tell whether the write erased the records, it reads the record and takes
back the note of each record still there. When it cannot read the record either, the
notes stay. A later start, retry, or restore then erases a noted record only when it,
and every record that depends on it now, are on the confirmed list at the confirmed
revisions, or at an older revision after a restore (D428). So a record that changed,
or that a new record depends on, stays, and so does each noted record it depends on.
When the records are gone, the answer is the result `ath erase` reports, even when a
file is not removed yet. The summary then says so, and the note of that file stays
until a host that starts removes it. A repeat of the same call returns that result
from a receipt the directory keeps, and a computer kept in step gets the erasure on
its next `ath host sync`. An app that cannot show forms is told what works, because no
terminal reaches the copy: a chat app that can show forms and that the athlete
approved with full access, a main app through the host API, or `ath erase` on a
computer kept in step, then `ath host sync`. A result on a copy never shows the host's
own folder (D428).

MCP has no retry key, so the same save with the same inputs from the same app within
10 to 20 minutes counts as one request (D389). The repeat says so: its summary gives
the time of the first save, says that nothing new was saved and how to save it again,
and says when the record that save made was deleted since. Its result shows each
record as that save wrote it, with that save's database revision, and says whether
the record is deleted now. When a record the result shows has changed since, the
summary says so, and `repeat.changed_since` lists it with its current revision. A
record erased since is left out, and the summary says so without naming it. With
chosen data, a repeat leaves out each record the app may not see as it is now, and
names it nowhere, as a read would (section 13.1). That covers a record deleted since,
and one that a later change moved into a category the app does not share. Its result
carries `repeat.first_saved_at` and `repeat.changed_since`.

Each call picks its record again: the newest approval whose record can answer, with a
connected computer before the copy. So the host remembers, for an hour, which record
answered each call of the `preview` tool (D404). It finds a preview by the person,
the app, the saving tool, and the tool's inputs in any order, with photos by their
names and bytes. It keeps digests made with a key that is new each time the host
starts, not the inputs or the plan, and at most 100 previews for each person. The
memory is never written to disk.

- A save of a remembered call that would reach a record with another database ID
  saves nothing, and asks the app to preview again. The preview a form makes before
  an erase, a migration, or a repair is refused in the same way, before the form.
- A home is the copy on the host, or one link of a computer. A computer whose
  `ath mcp link` starts again answers on a new link, and so does another computer
  with a copy of the same record. When a `log`, `grade`, or `apply` save and its
  preview reach different homes of the same record, the save is compared with the
  plan the athlete saw. A computer is first asked for a preview of the same call. A different plan
  saves nothing, and the refusal asks for a new preview.
- A `log` or `grade` save that stays on the copy is compared with the host's memory
  as well, because the memory in the host's own process holds every person's
  previews. After the save succeeds, the copy forgets its preview too.
- A save that succeeds forgets its preview. A save with no preview remembered, as
  after an hour or a restart of the host, takes the record that answers now, as in
  section 12.4.

### 15.4 Duties of an operator, as features

Anyone who runs a hosted connector for other people holds health data: the record's
heart rate, heart rate variability, sleep, recovery scores, and injury and illness
reports are health data under the GDPR, the FTC Health Breach Notification Rule, and
Washington's My Health My Data Act. So `ath-host` gives every operator these
features (D382):

- **Consent:** before the first call, a page names the data, the purpose, who
  receives it (the chat app's company), and how to withdraw. The host keeps the
  version and time of each consent.
- **Deletion:** the athlete deletes one copy of a record, a record on a linked
  computer, or the whole account, from the host's account page, after ticking that
  it cannot be undone. That removes the record's storage, its photo uploads and
  staged writes, its directory rows, retired and replaced copies, approvals, and
  consents, and its backups when they expire under the retention setting. Its
  computer link stays, marked unlinked, so a computer that was asleep is refused with
  4001 when it wakes, until the athlete chooses "Allow again" (D408). Deleting the
  account removes every link. A chat app, an app of the host API, or a computer
  that still holds a sign-in cannot make the person again. Chat apps and host API
  apps get `403 permission_denied`, and a computer's hello is refused with 4002,
  until the person signs in on the host's own pages, such as the account page
  (D414). Then the person runs `ath mcp link` on each computer. Each copy on the
  host is deleted by its athlete ID.
  While another copy of the same record stays, the approvals, consents, and
  computer link stay for it
  (D402). On a libSQL server it deletes every one of the record's files in the
  bucket, and then the database the host made; a database the operator made by hand
  stays, and the page says so. The host saves each deletion before it starts and
  marks each step. When the approvals, consents, and computer link go with it, the
  host first unlinks the computer and withdraws the approvals and consents, so a
  deletion that stops partway leaves nothing that a chat app can reach through the
  host (D421). An account deletion, and a host that starts, do this for every record
  before any part of any record is deleted. If it fails for one record, the host
  still deletes the others, and deletes nothing more of that one
  (D424). A deletion that stops partway is finished after the host
  starts, while it serves, or when the athlete finishes it on the account page or
  sends the delete form again. Until then
  nobody can read or change that copy, `ath-host backup` and `ath-host migrate`
  leave it out and print `skipped` for it, and the page names what was deleted and
  what is left (D401, D410). A deletion record with no health data is kept for each
  copy and for the account, and `ath-host restore` cannot bring back a deleted
  record, or one whose deletion has not finished. The audit log and the access log's
  read counts stay, because they hold no values (D391, D413). A coach who deletes
  their account loses their name and account row, and their reads stay under their
  principal ID.
- **Erasure:** an erasure removes a record, every record that depends on it, their
  history, and their files for good (D107). A main app erases through the host API. A
  chat app the athlete approved with full access erases on a copy, after the athlete
  types the record ID in the app's form. Both note an erasure intent for each record
  before they erase, so a restore from an older backup erases those records again. An
  erasure that `ath host sync` brings is noted in the same way. Each note names the
  stored name of an attached file, so the host removes the file by that name, from the
  bucket too. An erasure that erased nothing takes back its notes. When the host cannot
  tell whether an erasure erased the records, and cannot read the record, the notes
  stay. The host then erases only what the athlete confirmed, as section 15.3 says.
  With libSQL storage, a host that starts leaves an erasure less than 30 minutes old to
  the host process that may still be making it (D264, D427, D428).
- **Export:** the athlete downloads everything the host holds about them, from
  `/account/export`: a zip with the package of each copy of their records on the
  host, in any state, and `directory.json`, the host's rows about them, with the
  kept read counts of the records they deleted (D413). A copy the host cannot read
  or pack is named in `directory.json` with a plain reason, and `INCOMPLETE.txt`
  says the download is not complete (D402).
- **Backups:** of one athlete at a time (`ath-host backup --athlete`), kept for
  `backup_retention_days`, 30 by default. The newest backup of each record on the
  host stays past that, so a record whose backup fails keeps its last good backup
  until a backup works or the record is deleted. The newest good copy of the
  directory, `host-<time>.sqlite`, stays past that too: a SQLite database that passes
  SQLite's quick check and has the directory's tables. A newer copy that is not good
  is named, and the command exits with status 1 (D421, D423). One failed
  backup, or one folder the cleanup cannot clean, does not stop the others (D410). A
  backup leaves no copy of a record in its data folder, and one backup at a time uses
  a data folder (D411). A host that starts while a backup runs, or that cannot take
  the backup's lock, leaves that backup's trial restores (D421, D423).
  With libSQL storage, a failed backup's audit entry names every category once the
  host asked the server for the record's rows (D423).
- **Encryption at rest:** an encrypted disk for SQLite files and the host's working
  copies, and the storage service's own encryption for libSQL: Turso's disk
  encryption, or `sqld`'s server key (D390). A key for each database is not built.
- **Audit log:** what each chat app read and changed, and every operator command,
  with times and categories, never values. A call's categories are those of the
  records in its result, so a summary such as `stats` logs none.
- **Logs:** no request body, tool input or result, token, record ID, file path, or
  signed storage address. A test runs the synthetic fixtures and checks that no value
  from them appears in the logs.
- **Limits:** requests and bytes per person (600 a minute, 512 MiB) and per address
  (1,200 a minute, 1 GiB), computer links per person (5, and one more is closed with
  code 4005), and request body sizes. Each is a setting. A request past a limit gets
  429 with `Retry-After`. Behind a proxy, `address_from_forwarded_for` takes the
  address from `X-Forwarded-For`.
- **Breach report:** `ath-host report-access --from <time> --to <time>` lists which
  athletes and which categories were read in a window, for a breach notice. It
  lists reads of deleted records too, with the owner `deleted`, and names a coach
  whose account was deleted as `person:<id> (account deleted)` (D413).
- **Disclosure:** the operator's name, contact, and every service that handles the
  data, shown on the consent page.
- **Running:** a clean stop on SIGTERM as well as Ctrl-C; `/v1/health` and
  `/v1/ready`, which checks the directory, a write in the folder that holds the
  records or, with libSQL, the working copies, and the signing keys, but not each
  record's database or the bucket; settings from environment variables as well as
  the file, and from `/config/ath-host.json` when neither names them (D412); and a
  sign-up setting (open, or invitation only). On an invitation-only host the
  connector serves only a person the host knows: one who owns a record there, used an
  invitation, or already has a linked computer that is not unlinked, or an approved
  chat app. Anyone else is refused on `/mcp`, `/v1/links`, and the approval page with
  the host API's own message. A person whose only computer links are unlinked still
  reaches `/v1/links`, where a goodbye is answered and a hello hears why it stays
  unlinked (D408).

### 15.5 Pages

The host's first web pages are small and served by the host itself: the approval and
consent page, the account page (linked computers, approved chat apps, consent,
export, deletion). A computer signs in with the provider directly, in the browser,
as `ath host connect` does, so the host serves no page for it. The pages sign the
athlete in with the same provider and hold a short session in a secure cookie. They run no outside
script.

- They send `Referrer-Policy: same-origin`, so a browser sends the page's `Origin`
  with each form. `Origin: null` is treated as a missing header, because the form
  token and the SameSite cookie guard every form; a form from another site is refused.
- The approval page and the consent name the chat app as the sign-in provider knows
  it: the domain of a client ID that is a web address, or else the client ID. The name
  the app gives itself is shown only as "It calls itself …". The consent wording's
  version is stored with each consent.
- An approval link stays valid until one of that app's links is used, for at most a
  day. Each person's app keeps its 10 newest links.

### 15.6 Releases and running a copy

Every release ships `ath-host` for each platform `ath` ships for, and a container
image with its digest (D385). On a stop, the host takes no new connections, lets
running chat calls finish for up to 20 seconds, then ends chat event streams, closes
computer links, and waits up to 5 seconds for them, within a 30-second stop. The
repository has:

- a Docker Compose example for any virtual machine, with automatic HTTPS, a volume,
  health checks, and a clean stop;
- a guide to a one-click Railway template for one person hosting their own record.
  Railway's data processing agreement lists special-category data as none, so the
  guide says it suits personal use, not a service for other people;
- a guide to WorkOS AuthKit for a hosted connector;
- a page on an operator's duties, and which feature meets each one. It is not legal
  advice.

## 16. Version and host API

The new host routes and bodies are in `schema/3.3.0/host-api.json`. The released
`schema/3.2.0/host-api.json` stays as 3.2.1 shipped it. `/v1/capabilities` names the
connector, the computer links, and the account routes, so a client can check what a
host supports. The JavaScript, iPhone, and Android host clients read the connector,
and the app list's `used` field, as optional fields (D419).
The host's directory database gains step 3: computer links, each
naming the computer that holds it by its link identity and saying why it is
unlinked (D407, D408), chat app approvals and consents, the audit log, deletion
records, and deletion requests,
which keep each unfinished deletion from the account page (D401). Step 3 also
records when each app first used its record, so an app the athlete approves before
its first use counts as unused until then (D398). Each erasure note gains the
erasure it belongs to, the revision the athlete confirmed, the stored name of a file,
and when the host saw the record gone (D428).

## 17. Docs

- **For athletes:** "Connect an AI app" has a tab for each app: an agent on your
  computer (`npx -y athleticstandard@latest mcp install`), and Claude or ChatGPT
  through a hosted connector (the app's own "add a connector" steps, then
  `ath mcp link` or `ath host connect`). It says plainly when the computer must be
  on. The privacy pages say what passes through a hosted connector, and that only a
  hosted connector has accounts (D383).
- **For developers:** MCP setup, running a hosted connector (Docker, Railway, WorkOS,
  operator duties), and a tools reference generated from the command table with
  `ATH_WRITE_GENERATED=1 cargo test --test generated`.
- The install pages go live with the 3.3.0 release, so no page shows a command that
  does not work yet.
- No page shows tool counts, pull requests, commits, or test output.

## 18. Verification

- Every tool and `preview` is called through rmcp's own client, on a copy of the
  demo record: over standard input on MCP 2025-11-25 and 2026-07-28
  (`tests/mcp_tools.rs`), and over HTTPS with `ath-host` behind TLS and a test
  certificate, with the record on a linked computer and with a copy on the host
  (`host/tests/mcp_https.rs`). A tool that needs a provider, a sign-in, a key, or the
  athlete's computer shows its refusal or its page step, with invented values and
  nothing sent beyond 127.0.0.1. Each test checks what was stored, not only that the
  call returned.
- The access levels, the typed confirmation, the link to a secret page, a retry after
  a lost reply, a second athlete, a replaced record file, a computer going offline,
  a preview whose save would reach another record or another home of the same
  record, an old computer that unlinks or wakes after a new one linked the same
  record, and a computer that wakes after its record or its account was deleted
  each have a test.
- `ath mcp install`, `status`, `access`, and `remove` run against each app in a
  temporary home folder, through the packed npm package installed globally into a
  temporary prefix, with npm 11.21.3 and npm 12.2.3, the newest of each on 27
  December 2026, on Node.js 24 (`packages/npm/scripts/mcp-install-smoke.mjs`, the
  `npm-mcp-install` jobs in `ci.yml` and `validate.yml`).
- The hosted connector runs with the host test kit's sign-in service, including
  client registration, 401 answers, approval, both record homes, and the log check.
- All of it runs on Linux, macOS, and Windows on every pull request and in the
  release check, with the repository checks in `AGENTS.md`.
- The maintainer checks the real apps by hand (section 20). `progress.md` records
  each check with where it ran and its result.

## 19. Build order

1. The command table's new fields, and the tool list generated from them.
2. `ath mcp serve`: reads, results, errors, and the protocol.
3. Saving: the result slot in every saving command, `preview`, and the typed
   confirmation.
4. Access levels and the settings file.
5. Secret and sign-in pages, and files and photos.
6. `ath mcp install`, `status`, `access`, `remove`, the browser menu, and updates.
7. The hosted connector: sign-in, approval, pages, and the host copy.
8. Computer links: `ath mcp link`, the login item, and the relay.
9. The operator features, releases, the container image, and the recipes.
10. Docs, the generated tools reference, and the release.

## 20. Maintainer checks

These need real accounts or devices, so the maintainer runs them:

- Claude Code, Codex, Claude Desktop, Cursor, and VS Code on this Mac, each with a
  real chat: a question, a logged workout from a photo, and a correction.
- Windows and Linux: install and one chat in one app each.
- A WorkOS test environment and a temporary public address: Claude on the web,
  desktop, and phone, and ChatGPT on the web in a Business workspace, with both
  record homes.
- One provider sign-in from the chat with the athlete's own app.
