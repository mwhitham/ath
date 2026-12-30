# v3.3.0 decisions

Decisions continue after D369 in [v3.2.1](../v3.2.1/decisions.md). The plan is
[spec.md](spec.md).

## D370. Version 3.3.0 and migration step 11

This release is 3.3.0. Under
[D290](../v3.0.0/decisions.md#d290-version-300-under-a-clearer-version-rule) it is a
minor release: it adds optional profile fields (D371) and one record type (D372), and
removes or refuses nothing. Every 3.2.0 record, package, and database stays valid. The
program, the record, and the database share the version 3.3.0 again, as
[D366](../v3.2.1/decisions.md#d366-a-patch-release-changes-the-software-version-only)
says they do after a minor release.

Migration step 11 sets `athleticstandard_version` to 3.3.0. It adds `nutrition_target`
to `record_types` and creates the `nutrition_targets` table. Since step 8 a new record
type is one row and one table, so no table is rebuilt (D292). A 3.2.x program refuses a
step-11 database and asks for an update. A package that declares a version before 3.3.0
cannot hold a `nutrition_target` record or the new profile fields, because a program of
that version would refuse them.

`ath skill install` replaces a calculation skill only when its file matches a file an
earlier release shipped (D231). The list stopped at 3.0.0, although 3.1.0 and 3.2.0
shipped calculation skills too. This release adds their 62 file hashes, read from the
`v3.1.0` and `v3.2.0` tags. Without them, every unedited 3.2.0 calculation skill would
be kept as if the athlete had edited it, and would never get the 3.3.0 file.

Rejected alternatives:

- 3.2.2. Rejected because D290 keeps a patch for fixes, and this release adds fields
  and a record type.
- No migration step, with the new type added on first write. Rejected because D334 and
  D337 require a new database to reach the program's version through the chain, and a
  direct SQL writer must see the new table in the published steps.

## D371. Equipment, training schedule, and food needs on the athlete profile

`athlete_profile` gains three optional fields. They hold the athlete's own answers,
like `preferences` (D297). An agent saves them only after the athlete confirms them.

- `equipment`: a list of items the athlete has or can use. Each item has a `name`, an
  optional `detail` such as "pairs from 5 to 25 kg", and an optional `place`: `home`,
  `gym`, `work`, or `outdoors`. Each name and place together is listed once.
- `training_schedule`: `days_per_week` (1 to 7), `session_duration_s` (seconds, more
  than 0), `preferred_days` (`monday` to `sunday`, each once), and a `note`. At least
  one of them.
- `nutrition`: `diets`, `food_allergies`, `food_intolerances`, and `foods_avoided`.
  Each is a list of short text, each item listed once. At least one of them.

Every coaching skill asks for equipment and a schedule before it plans (the coaching
skill standard's assessment step). Until now the answers went into coaching notes as
free text. Free text is private (D342), and a program cannot read "four days a week"
from words, so no other app could use the answers. Equipment, the days someone can
train, diets, and food allergies mean the same thing in every sport, so they pass the
record's test for shared fields (D291).

The profile has no `source` field, and neither a coach nor a service can write it
(D255, D344). So the two-tier wall holds: these are athlete reports that cannot claim a
measurement.

A few rules follow from the record's existing rules:

- `place` is a closed list, so no address or gym name is stored. Where someone trains
  is location data (D340).
- The schedule stores a duration in seconds. Every duration in the record uses seconds,
  and an app shows minutes.
- `diets` and the food lists are open text, such as `vegetarian` or `peanuts`. Lists of
  allergens differ between countries, and the athlete's own words are kept.
- The field is `training_schedule`, not `training_setup`, because the host API already
  uses "training setup" for a coach's view of goals and plans
  (`getTrainingSetup`). One name keeps one meaning.

Rejected alternatives:

- Put them in `preferences`. Rejected because equipment and allergies are facts about
  the athlete, not choices about how to be asked.
- A record type for each. Rejected because none of them has its own identity: each
  changes as a whole and rarely, and the profile's revisions keep its history.
- An extension. Rejected because an extension key is unclassified and never shared
  (D340), so no coach or app could read it.
- Free-text coaching notes, as before. Rejected for the reasons above.

## D372. Food targets are their own record, set by the athlete or a coach

A new authored record type, `nutrition_target`, holds one daily amount of one
nutrient: `nutrient_name`, `amount`, `unit`, the `effective_date` it starts, and an
optional `note`. The first three use the words of `nutrition_entry`, so an app compares
what was eaten with the target directly. The author is the athlete or a coach. An
agent or a tool cannot be its author.

A coach may write a target and change or withdraw their own, like the other coach
record types (D255, D347). A new target from a later date is a new record, so the
earlier target stays as it was. A correction saves a new revision, and every earlier
revision is kept. The target in effect on a day is the active one with the latest
`effective_date` on or before that day. When the athlete and a coach both have one
for the same nutrient and day, both stay, each with its author's name.

A target is a value someone chose for the athlete to aim at, like a threshold that a
coach sets for training. The record keeps such a value with its author (D228, D255),
and intensity references already do this for training (D294). The athlete can also
set their own target, and the record says so.

An agent never sets a food target. A coaching skill refers eating concerns to a
qualified clinician, and food targets are where that line is easiest to cross.

Rejected alternatives:

- A list of daily targets on the profile, each marked "set by athlete" or "set by
  coach". Rejected because it would save a coach's advice as the athlete's own words,
  the coach could not change it, and each change would be lost in profile revisions.
- A `goal`. Rejected because a goal is a one-off target, often with a date, and its
  score holds only calories, not grams of protein.
- New quantities on `intensity_reference`. Rejected because those quantities are what
  training intensity is set against, with fixed units. A food amount is a different
  idea.

## D373. Where the new parts are shared

Each new part belongs to an existing category. Levels are the defaults when sharing
with a coach (D339).

| Part | Category | Default |
|---|---|---|
| `equipment`, and the days, duration, and preferred days of `training_schedule` | `profile_basics` | Optional |
| `training_schedule.note` | `personal_notes` | Private |
| `nutrition.diets` and `nutrition.foods_avoided` | `nutrition` | Optional |
| `nutrition.food_allergies` and `nutrition.food_intolerances` | `clinical_records` | Private |
| A `nutrition_target` record | `nutrition` | Optional |

Every part of the profile also needs `profile_basics`, the profile's own category,
because a recipient sees a part only when they see its record (D340).

Food allergies and intolerances are health information. `clinical_records` already
lists allergies, so the same fact keeps the same category wherever it comes from.
Private means the athlete shares it deliberately, with one named person, with an end
date, and never with an app or a service. An athlete who wants an app to plan around a
food also lists it in `foods_avoided`. The app then avoids the food without learning
why.

Equipment and the schedule are the same kind of fact as sport preferences and machine
defaults, which are already `profile_basics`. They reveal nothing medical, and `place`
holds no address.

Equipment names and details, diet names, and food names are short text written for a
known purpose, so they follow their field's category, as titles do (D342). The
schedule's `note` can say anything, so it is personal notes. A target's `note` is the
author's comment on the target, like an intensity reference's `note`, so it stays with
the record.

Rejected alternatives:

- A new Restricted category for food allergies. Rejected because `clinical_records`
  already names allergies, and a second category for the same fact would let one copy
  reach an app that the other cannot.
- Allergies under `nutrition`. Rejected because `nutrition` is Optional, which is too
  open for health information.
- A new Allowed category for equipment and the schedule. Rejected because a recipient
  needs `profile_basics` to see any part of the profile, so a second category would add
  a choice without changing who sees them.

## D374. An app's change keeps the parts it cannot read

When an app changes a record on a host, each part of the record that the app may not
read keeps its current value. A part here is a field, or a field inside an object
field, that the classification table puts in its own category, including free text. If
the app sends a different value for such a part, the change is refused. Coaches and
services are unchanged: a coach writes only the coach record types, and a service
changes only what it added.

An app reads a filtered copy of a record. Before 3.3.0, a change replaced the whole
record, so an app that sent back what it had read erased what it could not see. With
allergies on the profile, an app that changed the athlete's units would have erased
them. The same was true of a workout's name, which an app cannot read.

The parts the read filter takes out one by one are put back one by one. Links to
records the app cannot see stay in their list or field. Supplied fields and summaries
the app cannot read stay beside the ones it sends. Each lap keeps its hidden summaries
in place, so while any lap holds one, the app can change laps but not add or remove
them. A new link must name a record the app can see, and a new supplied field or
summary must be one it can read. A field with any other hidden part, such as a start
time with a named time zone the app cannot see, can be sent back unchanged but not
replaced. The host reads the linked records from the same store as the record it
changes.

Rejected alternatives:

- Refuse every change that leaves out a part the app cannot read. Rejected because the
  app cannot see the part, so it could never change the record.
- Keep the old behavior. Rejected because a change by an app erased private data
  without anyone choosing to.
- Leave links, supplied fields, and summaries to a later rule. Rejected because an
  app's change could still drop a hidden link or reading without anyone choosing to.
- Take a list of changed fields instead of the complete record. Rejected because every
  current client (npm, iPhone, Android) sends the complete record it can see, and a
  new body would need a new host API version (D348).

## D375. One 3.3.0 release holds the profile fields and the MCP connector

The profile fields and food targets (D370–D374) and the MCP connector (D376–D385)
ship together as 3.3.0, with one plan, one migration step, and one decision range.
The maintainer chose this on 26 December 2026.

One release means one upgrade for athletes, and one version that every program, the
record, and the database share (D366). The profile fields wait until the connector is
finished.

Rejected alternatives:

- Release the profile fields first as 3.3.0, and the connector as 3.4.0. Rejected by
  the maintainer, who wanted one release.
- Release the connector first as 3.3.0, and move the profile fields to 3.4.0.
  Rejected for the same reason, and because the profile work would need its numbers
  changed again.

## D376. The connector is part of the native `ath` program

`ath mcp` is a command group of the Rust `ath` program, built with the official Rust
MCP library, `rmcp`. It needs no Node.js, works on every platform `ath` ships for,
updates with `ath --update`, and is in every release download. A connector written in
Node.js on an earlier branch was dropped without reuse. The maintainer chose this on
26 December 2026.

One Rust library and one `ath` program implement the project. A connector in another
language would hold a second copy of the rules for what each command may do, and
would need Node.js on every athlete's computer.

Rejected alternatives:

- Repair the Node.js connector. Rejected because it decided command rules in
  JavaScript, returned only a status for most commands, needed Node.js, and did not
  run on Windows.
- Expose the client protocol's operations as tools. Rejected because it covers about
  21 of the 51 commands below the root, and its results are the 2.1.0 JavaScript
  shapes.

## D377. Every command is a tool that returns its real result

Each command that runs on its own becomes one MCP tool, generated from the command
table: its name, title, inputs, and hints. A test fails when a command has no tool.
Each tool returns the command's real result, as structured JSON and as text. A
command that saves something reports what it saved through a result slot in the
command context, so the terminal output stays as it is. The maintainer asked for
this: "a first class MCP server that a user can use directly from the chat all the
tools available in ath now".

Running the command through the one command-line entry point keeps every check,
refusal, and message the terminal has. A tool list written by hand would drift from
the commands.

Rejected alternatives:

- Return only a status from a tool and show the result on a page. Rejected because
  the chat could not use the answer.
- Change `--json --yes` to print the saved result. Rejected because rule S18 makes
  `--json` a preview that never writes, and scripts rely on it.
- Add tools only for some commands. Rejected because the maintainer asked for every
  command.

## D378. Approvals follow the common connector pattern

- What an app may see is chosen once: when `ath mcp install` runs, and on a hosted
  connector's approval page after sign-in. The choices are full access, read only, or
  chosen data categories.
- An ordinary change is shown in the chat first through the read-only `preview`
  tool. The chat app's own approval prompt then confirms the save. `ath` adds no
  second prompt.
- A change that cannot be undone (`erase`, `migrate`, and `repair` with
  `from_revision`) asks the athlete to type the record ID or database ID in a form
  the chat app shows, as the terminal does. An app that cannot show forms gets the
  terminal command instead.
- A secret or a sign-in goes through a page, never the chat.

The maintainer chose this on 26 December 2026, after comparing GitHub, Supabase,
Cloudflare, Sentry, Linear, Notion, and the approval prompts of Claude, Claude Code,
ChatGPT, Codex, and VS Code. These connectors choose access at sign-in or in
settings, leave ordinary saves to the chat app's prompt, and add their own form only
for what cannot be undone. A person can set a chat app to stop asking, and that is
their choice, as with any connector.

Rejected alternatives:

- Ask for access in a form in the chat. Rejected because connectors do not do this,
  and some chat apps show no forms.
- Show `ath`'s own form before every save as well. Rejected because it asks twice
  for each save.
- Open a browser page for every approval and change. Rejected because it sends the
  athlete out of the chat for each step.

## D379. `ath mcp install` shows a menu of AI apps

`ath mcp install` lists every AI app it can set up, with the ones on the computer
already selected, and the athlete unselects or adds apps. When an agent runs it
without a terminal, the same menu opens as a page in the browser. It registers the
installed `ath` program with each app at the user level. Run through `npx`, it first
installs the same version with `npm install -g`, because npm can clear its cache.
`ath --update` fixes registrations that point to an old path. The maintainer chose
the menu on 26 December 2026.

An athlete can then ask their agent to run
`npx -y athleticstandard@latest mcp install`, and finish the choices in the browser.

Rejected alternatives:

- Register `npx -y athleticstandard@latest` as the command. Rejected because npm can
  clear the cache, `npx` needs Node.js on the app's path, and Windows apps cannot
  start npm's wrapper scripts.
- Set up only the five most used apps. Rejected because athletes use many apps, and
  each one adds little work.
- Set up every app found without asking. Rejected because the athlete should choose.

## D380. The athlete chooses where the record lives for hosted chat

Through a hosted connector, the record stays on the athlete's computer, which keeps a
link open to the host (`ath mcp link`), or a copy lives on the host (`ath host
connect`). The maintainer chose this on 26 December 2026.

A record on the computer keeps the local-first rule, but chat works only while the
computer is on. A copy on the host works at any time, and the host then holds health
data, with the duties in D382.

Rejected alternatives:

- Connector only, with the record always on the computer. Rejected because chat from
  a phone stops whenever the computer is off.
- A host copy always. Rejected because local-first would become the second path.

## D381. The hosted connector is part of `ath-host`, with WorkOS as the documented sign-in

`ath-host` serves MCP at `/mcp`. It reuses the host's sign-in (D260), its directory,
its access filter, and its container. Anyone can run a hosted connector from this
repository. WorkOS AuthKit is the documented and tested sign-in, and the host stays
open to any OpenID provider that supports the same parts. The maintainer chose this
on 26 December 2026.

One program serves both record homes (D380), and an operator runs and secures one
thing.

Rejected alternatives:

- A separate relay program. Rejected because the operator would run two programs with
  two sign-in setups.
- Keep the hosted connector's server in a private repository. Rejected because the
  maintainer wants anyone to be able to run one.
- Keycloak, run by the operator, as the documented sign-in. Rejected because its MCP
  support is experimental and it refuses ChatGPT's client metadata document.
- A sign-in server built into `ath-host`. Rejected because it reverses D260 and puts
  account security code in the project.

## D382. The duties of storing other people's records are `ath-host` features

`ath-host` gives every operator consent records, deletion of a record or an account,
an export of everything held about a person, backups of one athlete, encryption at
rest for libSQL storage, an audit log without values, logs that hold no health
values, limits, a breach report, a disclosure of who handles the data, a clean stop
on SIGTERM, health routes, settings from the environment, and a sign-up setting. The
maintainer chose this on 26 December 2026: "it would be up to the ath-host to support
all that".

The record is health data in law, not a lighter class of fitness data: heart rate,
heart rate variability, sleep, recovery scores, and injury and illness reports are
health data under the GDPR (Article 4(15)), and the FTC Health Breach Notification
Rule and Washington's My Health My Data Act name fitness, sleep, and vital-sign
tracking. Anyone who runs a host for other people takes on duties such as consent,
deletion, and breach notice. Features in the program let every operator meet them.

Rejected alternatives:

- Leave the duties to each operator's own tools. Rejected because most operators
  could not meet them without features in the program.

## D383. Only a hosted connector has accounts

Local use of `ath`, including `ath mcp serve` and every AI app on the athlete's own
computer, needs no account and no network. A hosted connector signs people in,
because a chat app on the web reaches it from the internet. This narrows D75, which
says there is no Athletic Standard account, to local use.

Rejected alternatives:

- Ask for an account for local use too. Rejected because it would break D75's promise
  for no gain.

## D384. Hosted chat cannot name files or enter secrets on a linked computer

Through a hosted connector, a tool cannot name a file on the athlete's linked
computer, and a command that needs a secret or a browser on that computer is not run.
The refusal says to run it on the computer. A photo sent in the chat reaches the
record through the chat app's own file upload. Agents on the athlete's own computer
can still name files, as a terminal user can. The maintainer chose this on
26 December 2026. It keeps D266, which refused to expose operations that take local
paths over the network.

A remote model that could name any file could attach a private file to a record and
read it back. A secret typed on a phone would pass through the host.

Rejected alternatives:

- Allow images, PDFs, and provider exports up to a size limit, shown in the approval
  prompt. Rejected because a file the athlete did not mean to share could reach the
  record if they approve without reading.

## D385. Every release ships `ath-host` and its container image

Each release includes `ath-host` for each platform `ath` ships for, and a container
image with its digest. Release 3.2.1 shipped only `ath`, although every program ships
with every release.

Rejected alternatives:

- Ask operators to build `ath-host` from source. Rejected because a hosted connector
  should run from a released, checked build.

## D386. A secret or a sign-in through the connector uses a page and a link

When the MCP connector runs `key set`, `connect`, or a host sign-in, the command asks
through one hook that the connector fills (spec section 12.6). A secret, or the
address a Withings sign-in ends on, is typed on a page that `ath mcp serve` serves on
`127.0.0.1` for that one step. The chat app is asked to open the page's link, or the
provider's own sign-in page (MCP URL elicitation). The tool returns only the
command's result. On the terminal the hook is empty and nothing changes.

MCP forbids form elicitation for passwords and keys, and a value typed in the chat
reaches the app and its model. Before this, these tools always failed through the
connector.

On MCP 2026-07-28 a server cannot send the app a request, so the tool returns an
"input required" result with the link. The command keeps running in the connector,
kept under a random ID sealed into the request state, and the app's next call finds
it. Each step is used once and ends after 10 minutes. A declined link ends the
command at once, and nothing is saved.

Rejected alternatives:

- Split each command into a step that starts the sign-in and a step that finishes
  it. Rejected because the listener, the state value, and the PKCE check value would
  have to be saved between calls, and every command would change.
- Refuse these tools on MCP 2026-07-28. Rejected because apps move to that version,
  and the athlete would lose the tools there.
- Ask for the secret in an MCP form. Rejected because the specification forbids it.

## D387. An agent's `ath mcp install` prints a page address and ends

With no terminal, `ath mcp install` starts a second `ath` process that serves the
setup page, prints the page's address, and ends at once (spec section 14.2). The page
process serves the page for 10 minutes and makes the change it is sent.

Most agents show a command's output only when the command ends. A command that waited
for the page would never show the athlete the address.

Rejected alternatives:

- Wait for the page in the same process. Rejected because the agent would show the
  address only after the 10 minutes.
- Refuse without a terminal and give the options for `--yes`. Rejected because the
  athlete would have to choose apps and access by typing options to an agent.

## D388. An app's access is saved before its entry is written

`ath mcp install` saves each chosen app's record and access before it writes any
app's entry, and an app whose entry cannot be written keeps the settings it had. An
install that would set up no app changes nothing, installs nothing, and exits 1. An
update changes Athletic Standard's entry in place and keeps the keys the athlete gave
it.

An app with an entry and no settings has full access to the record in its folder
(section 11). Saving the access last meant a failed save, or a stopped page process,
left apps with full access that the athlete never chose.

Rejected alternatives:

- Write the entries, then save the settings, and remove the entries when the save
  fails. Rejected because the removal can fail too, and an app can start the
  connector before it happens.

## D389. How the hosted connector names records, tokens, and links

- A record is named by its database ID, which the computer's record and the host copy
  share. A replaced record file needs a new approval.
- A token for the host's API cannot be used on `/mcp`, and a `/mcp` token cannot be
  used on the host's API.
- Unlinking a computer lasts: the host refuses that computer until the athlete
  chooses "Allow again" on the account page. The computer's hello message cannot tell
  a new `ath mcp link` from a restart.
- MCP has no retry key, so on a host copy, the same save with the same inputs from the
  same app within 10 to 20 minutes counts as one request.
- Saves on a host copy use the library's operations, not the command. With libSQL
  storage the host sees only changes made through its own database connection.
- Withdrawing an approval stops a save that is running on a host copy. An approval is
  refused while a guardian controls the record.

The hosted connector's build (step 7) needed these rules, and the spec did not give
them. Each keeps an app from reaching more than the athlete approved, or keeps a
record from changing twice.

Rejected alternatives:

- Name a record by its file path. Rejected because the computer and the host copy
  keep the record in different places.
- Let an unlinked computer link again on its next start. Rejected because the athlete
  who unlinked it would find it linked again with no action of theirs.

## D390. Encryption at rest comes from the disk and the storage service

`ath-host` does not encrypt each libSQL database with a key of its own, as section
15.4 first planned. Records are encrypted at rest by an encrypted disk, for SQLite
files and the host's local working copies, and by the storage service for libSQL:
Turso's disk encryption, or `sqld`'s server key. The operator duties page says which
to use for each storage backend.

The libSQL client cannot be built with its per-database encryption into `ath-host`,
because it brings a second copy of SQLite whose symbols clash with the one `ath`
uses. Turso fixes that key when a database is made and never changes it, `sqld` has
one key for the whole server, and no option covers the local working copies.

Rejected alternatives:

- Fork the libSQL client to rename its SQLite symbols. Rejected because the host
  would then carry a database engine of its own to keep patched.
- Encrypt each record file inside `ath` before it reaches storage. Rejected because
  storage would then hold opaque files, and libSQL storage exists so the server
  reads the database itself.

## D391. The audit log stays after a deletion

When an athlete deletes a record or the whole account, the host keeps its audit log
entries and a deletion record. Neither holds health data: an entry names the person,
the app, the tool, the time, and the data categories, never a value.

An operator needs the log to say who read which kinds of data in a window, for a
breach notice, even about a record that is gone.

Rejected alternatives:

- Delete the audit entries with the record. Rejected because a breach found after a
  deletion could not then be reported.

## D392. A removed app set up by hand does not fall back to full access

When `ath mcp remove <name>` clears the settings of an app set up by hand, `mcp.json`
keeps the name in a list of removed apps, and `ath mcp serve --app <name>` refuses
to start for it. `ath mcp access <name> --access <level>` sets it up again and takes
it off the list.

`ath` cannot read or change the entry in an app it does not know, so the entry may
still start the connector. An app with no settings has full access (section 11), so
removing the settings would have given the app more than the athlete had chosen.

Rejected alternatives:

- Clear the settings and say the app has full access until the athlete removes its
  entry. Rejected because a remove must never widen what an app can do.

## D393. A change never drops a field the app cannot read

With chosen data, a correction that would remove a field the app cannot read, such as
a retired heart-rate value on an old workout, is refused, with a message to make the
change in the terminal or with full access. This extends D374, which puts back the
parts an app cannot read: a retired field has no current place to be put back into,
so keeping it would mean showing it.

Rejected alternatives:

- Show the retired field in the preview so the save can keep it. Rejected because the
  app would then read a value it may not see.
- Let the correction drop it. Rejected because a change by an app must never erase
  what the athlete recorded and the app could not see.

## D394. On Windows the link runs from a copy marked as a Windows program

The login item on Windows starts `ath-link.exe`, a copy of the installed `ath.exe`
written to `%LOCALAPPDATA%\athleticstandard`, with the subsystem field in its header
set to the Windows (GUI) value, as Microsoft's `editbin /SUBSYSTEM:WINDOWS` sets it.
Windows attaches no console to such a program, so no window opens at login, and
there is no window the athlete could close by mistake. `ath --update` writes the copy
again, and `ath mcp unlink` removes it.

`ath.exe` is a console program, so a login item that starts it opens a console
window that stays open, and closing it stops the link. `conhost.exe --headless`
hides that window only when its own standard handles are a pseudo-console, which a
scheduled task does not have, and Microsoft does not document its command line.

Rejected alternatives:

- Ship a second program, built with the Windows subsystem, beside `ath.exe` in every
  package. Rejected for now because it adds a program to every release and package.
  It becomes the better choice once releases are code-signed, because rewriting a
  header breaks a signature.
- Start the link through `conhost.exe --headless`. Rejected for the reasons above;
  GitHub's Windows run showed it closing the program at once.
- Run the task without the athlete logged on (S4U). Rejected because such a task
  cannot read the athlete's password store.

## D395. Every app gets the same tool list, with the views named in it

The tools that have a view name it in their `_meta` for every app, whether or not the
app says it can show views. An app that shows no views ignores the pointer and reads
the result as text and JSON.

The MCP Apps specification says a server should list tools with views only to an app
that can show them. Section 12.10 keeps one tool list on every connection, so an app
sees the same tools however it connects, and the result never depends on the view.

Rejected alternatives:

- List different tools to apps that show views. Rejected because the tools would
  then differ by app, and a tool's result must not depend on whether it is drawn.

## D396. On Windows the link runs in a visible terminal window

This replaces D394. On Windows the login item starts the installed `ath.exe`
itself, as it does on macOS and Linux. Windows gives a command-line program started
at login a console window, so the link runs in a window titled "Athletic Standard
link". Its first line says that the window keeps chat apps linked to the record, and
that closing it stops the link until the athlete logs in again or runs
`ath mcp link` again.

The link runs the same program, with the same signature once releases are signed,
as every other command, and nothing is written at install or update. The window
also shows the athlete that the link is running. The cost is a window that stays
open while the athlete is logged in, and a link that stops when it is closed.

Closing the window ends the link with exit status 0, so Task Scheduler, which starts
the link again after a failure, does not open the window again. The window's
QuickEdit mode is off: with it on, one click in the window starts a selection, and
the link's next line of output waits until the athlete presses Enter. Because the
link holds `ath.exe` while it runs, and Windows cannot replace a program that is
running, `ath --update` stops the link before the install, and the run after the
install starts it again. If the install fails, the link starts at the next login.
For an install that `ath --update` only explains, such as one made with Cargo or
from a release archive, it tells the athlete to close the window before replacing
`ath.exe`.

Rejected alternatives:

- Keep D394's copy of `ath.exe`, marked as a Windows program, which opens no window.
  Rejected because the copy is a changed program file: once releases are signed, it
  no longer carries the release's signature, and it must be written again at every
  update.
- Ship a second program, built as a Windows program, beside `ath.exe` in every
  package. Rejected because it adds a program to every release and package, for a
  window that the athlete can see and understand.

## D397. A WorkOS host takes the environment's client ID as its API audience

The host API takes a token whose audience is `sign_in.audience` or the host's own
resource, which is `public_url` exactly as `/.well-known/oauth-protected-resource`
publishes it. The host's own pages take the same two audiences. When they sign a
person in, they ask for `public_url` as `resource`, at sign-in and at the token step,
and never for `sign_in.audience`. `/mcp` takes only a token for `<public_url>/mcp`, as
before.

- On a WorkOS host, `sign_in.audience` is the environment's client ID: the Client ID
  of the application marked Default on the WorkOS Applications page. With other
  providers it stays `public_url`, so nothing changes for them.
- On WorkOS, `allowed_clients` lists every app and service that uses the host API.
  The guide says plainly that an empty list lets in every app in the WorkOS
  environment. `service_clients` works as D344 says, because a WorkOS service's token
  carries the environment's client ID as its audience and its own client ID as `sub`.
- The WorkOS guide adds `public_url` and `<public_url>/mcp` as Resource Indicators and
  makes `<public_url>/mcp` the default, even on a host without the connector. A chat
  app that leaves out `resource` then still gets a token for `/mcp`. Without a
  default, WorkOS gives an app that registers itself and names no resource the
  environment's client ID, which the host API takes, so only `allowed_clients` would
  keep it out. With the default, such an app never gets a token for the host API.
- A host with the connector refuses to start when `sign_in.audience` is the `/mcp`
  address, because a chat app's token would then work on the host API.
- `ath-host check-sign-in` gives advice, not a problem, when the issuer is an
  `authkit.app` or `workos.com` address and `sign_in.audience` equals `public_url`.
  The advice says to set the audience to the environment's client ID and to list the
  apps in `allowed_clients`. It does not change the command's exit status.

WorkOS gives every app registered by hand a token whose audience is the environment's
client ID. That covers `ath`, the phone apps, coach apps, the host's own pages, the
app for linked computers, and every machine-to-machine service. WorkOS ignores
`resource` for these apps, and it never uses the default Resource Indicator for them.
Only apps that register themselves, with a client ID metadata document or dynamic
registration, get the resource they ask for. WorkOS's pages say so: the AuthKit MCP
page (https://workos.com/docs/authkit/mcp, sections "Configure MCP Server URL" and
"Set a default Resource Indicator") and the token claims page
(https://workos.com/docs/authkit/connect/token-claims), read on 29 December 2026.

So with `sign_in.audience` set to `public_url`, as the guide said, a WorkOS host
refused every token from an app registered by hand, and every service's token. The
host's own pages also failed to sign anyone in. Every part of this fix is a setting
in the WorkOS dashboard or in the host's configuration, so no operator depends on a
request to WorkOS.

The second audience, `public_url`, is what an app that registers itself gets when it
follows the host's sign-in details. Without it, such an app could not reach the host
API on a WorkOS host. `ath` never reads `sign_in.audience`: it checks that the
published `resource` is the address it was given, and that stays `public_url`.

This replaces the sentence in section 15.2 of the 3.3.0 spec: "So a host must publish
its own `public_url` as its resource, and `sign_in.audience` must be the same
address." The host must still publish `public_url` as its resource.

This changes how D260 is met on WorkOS. The host still checks issuer, signature,
expiry, intended API, and client. But on WorkOS the audience names the WorkOS
environment, not this host alone, so a token for another service in the same
environment has the same audience. `allowed_clients` does that part of the check: it
keeps out the environment's other apps. Other limits still hold when the list is
empty: on a record that has a main app, a new app arrives limited (D343), and a
coach's grant works only through the app it names.

D389 still holds. The environment's client ID and `public_url` both differ from the
`/mcp` address, so a host API token is refused on `/mcp`, and a `/mcp` token is refused
on the host API. The startup check keeps an operator from naming the `/mcp` address as
`sign_in.audience` by mistake.

No one has yet tried these settings with a live WorkOS account. The guide says so.
The tests use an invented provider that gives the environment's client ID to apps
registered by hand, as WorkOS's pages describe.

Rejected alternatives:

- Ask WorkOS support to bind apps registered by hand to a Resource Indicator, and keep
  `sign_in.audience` as `public_url`. Rejected because every operator would depend on
  a request to WorkOS support, which the project will not require. It also breaks
  services: WorkOS says "The M2M audience is not configurable per application", so a
  service's token always carries the environment's client ID. And WorkOS does not
  convert existing authorizations when the binding is turned on, so everyone would
  have to sign in again.
- Keep `sign_in.audience` as `public_url` and change nothing else. Rejected because
  WorkOS cannot give apps registered by hand that audience, so the host refuses all of
  them, its own pages too.
- Take only the environment's client ID on the host API. Rejected because an app that
  registers itself asks for `public_url` and gets it, so it could never reach the host
  API.
- Make `public_url` the default Resource Indicator, as the guide said before. Rejected
  because WorkOS never uses the default for apps registered by hand, so it helps none
  of them. It would also give an app that names no resource a token for the host API,
  and a chat app that leaves out `resource` a token that `/mcp` refuses.
- Set no default Resource Indicator on a host without the connector. Rejected because
  an app that registers itself and names no resource would then get the environment's
  client ID, which the host API takes. Anyone can register such an app while client ID
  metadata documents or dynamic registration are on, so only `allowed_clients` would
  keep it out.
- Have the pages ask for `sign_in.audience` as `resource`, as they did. Rejected
  because on WorkOS that is a client ID, not an address, and WorkOS documents only
  that its sign-in address ignores `resource` for these apps. Its token address might
  refuse a value that is not a Resource Indicator.

## D398. The athlete can approve an app before it first opens the record

A controller can approve an app that the record does not list yet. A controller is
the athlete through a main app, or a guardian while the guardian has control (D346).
`PUT /v1/athletes/{id}/apps/{client_id}/main` marks the app as a main app ahead, and
`PUT /v1/athletes/{id}/apps/{client_id}/access` approves data categories for it
ahead. The host adds the app to the record's list as connected, with the mark or the
categories. `approved_at`, `connected_at`, and `last_used_at` are the time of the
approval. A later approval moves only `approved_at`. Until the app's first own
request, `last_used_at` stays the same as `connected_at`, which moves when the app
is connected again after a disconnection. The app's first own request for the
record then finds the approval in place: a main app gets the whole record, and
another app reads only what the athlete chose. Before this, both routes answered
`404 not_found` for an app the record did not list.

The reason: an athlete who added a second app had to open it first, be refused or
limited, go back to the first app to approve it, and then use the second app again.
The second app's sync failed until then. Now the athlete sets up the second app from
the app they already use, and its first sync works.

The directory records when each app first used the record, in a new column,
`first_used_at`. It stays empty for an app approved ahead until the app's own first
request, which sets it. The app list and the access review show this as `used`, a new
field that is false until then. The directory's step 3 is new in 3.3.0 and not
released, so it adds the column. Step 3 sets it to `connected_at` for every row made
before, because each of those rows was made by the app's own first request.

Only a connected main app that has used the record counts as the owner's way in. The
host refuses to disconnect, or to remove the mark from, the last connected main app
that has used the record. The disconnections in the yearly review follow the same
rule. A new app that signs in becomes a main app when the record has no such app. An
app approved ahead may never sign in, for example when its client ID was mistyped. So
it can never take the place of the app the athlete really uses.

Before the host lists an app ahead, it refuses:

- text that cannot be a client ID: empty, longer than 255 characters, with a control
  character, or with a space at either end. The answer is `404 not_found`.
- a client ID that is not in `sign_in.allowed_clients`, when that list is not empty.
  The host never accepts that app's tokens. The answer is `404 not_found`.
- a client ID in `sign_in.service_clients`, because a service is never an owner
  (D344). The answer is `422 refused`.
- the client ID of the host's own pages, `connector.pages_client_id`, because the
  pages never open a record as an app. The answer is `422 refused`.

`404` is what every app route already answers for an app the host cannot know, as it
does for a malformed athlete ID. `422` is the answer for a client the host knows to
be something other than an app. Each refusal names its reason in the message.

A record lists at most 20 apps that have never used it, connected or disconnected.
One more gets `422 refused`. An approval ahead takes any text a controller types, so
without a limit one controller could fill the directory with apps that never sign
in. A disconnected app that never used the record still counts, or repeated
approvals and disconnections could still fill the directory. The athlete can always
add an app the earlier way: open the record in it first, then approve it.

Making a disconnected app a main app, when it is not one already, gets
`422 refused`: "This app is disconnected from this record. Connect it again first,
then make it a main app". Before this, it got the message for the last main app,
which was wrong in that case. A disconnected app that is already a main app gets
`200` with nothing changed, as before, and its entry shows it as disconnected.

An approval ahead is safe at the same moment as the app's own first request. Both
make the row with `INSERT ... ON CONFLICT DO NOTHING`, and then update it, so in
either order the app ends with the approval and marked as used. The limit check and
the insert are one statement, so two approvals at once cannot pass the limit.

The access log and `ath-host report-access` count reads as before. A main app's reads
are the athlete's own and are not counted, and a main app approved ahead is no
exception.

Chat apps on a hosted connector keep their own approvals, chosen on the host's
approval page after sign-in (D378). These two routes are for apps that use the host
API.

This changes earlier decisions:

- D270 (v2.1.3): "An app joins the list the first time the owner uses it with that
  record." An app now also joins the list when a controller approves it ahead.
- D270's last-app rule: "The host refuses to disconnect a record's last connected
  app, so the owner always keeps a way in." D343 carries it to main apps: "the last
  connected main app cannot be." Both now count only main apps that have used the
  record.
- D343 (v3.2.0): "can remove the mark from any main app except the last." This now
  means: except the last connected main app that has used the record.
- D343 (v3.2.0): "An app the owner signs in with for the first time asks for the
  categories it needs. Until the athlete approves the request from a main app, the
  new app reads nothing except `data_freshness`." This now holds for an app the
  athlete did not approve ahead. An app approved ahead reads what was approved from
  its first request.
- D270 rejected requiring approval before first use. That stays rejected: approval
  ahead is a choice the athlete may make, not a step every app needs.

D348 holds. Every 3.1.0 route and field stays, and fields are only added.
`last_used_at` stays a required time, and `used` is a new optional field. The
iPhone and Android libraries read `last_used_at` as before and ignore `used`; they
gain no new field or call in 3.3.0, because nothing here can build and test them.

Rejected alternatives:

- Leave `last_used_at` empty for an app that has not used the record. Rejected
  because the released iPhone and Android clients read it as a required time, so
  their app list and access review would fail to load (D348). The column is also
  `NOT NULL`, which SQLite can drop only by rebuilding the table.
- Count every connected main app for the last-app rule. Rejected because a main app
  that never signs in, such as a mistyped client ID, would then let the athlete
  remove the mark from, or disconnect, the only app they really use. No route makes
  an app a main app again without a main app, so the athlete would be locked out.
- Keep requiring the app to open the record first. Rejected because the athlete then
  needs three steps across two apps, and the new app's first sync fails until the
  athlete approves it.
- Remove the row of an app approved ahead when it is disconnected, to free a place
  under the limit. Rejected because a disconnected app must get
  `403 app_disconnected` (D270). Without its row, the app would join as a limited
  app on its first request instead.

## D399. Removing any app stops the connector for it

When `ath mcp remove` clears an app's settings, or takes Athletic Standard's entry
out of the app, `mcp.json` keeps the app's name in its list of removed apps. This
now holds for every app: the apps `ath mcp install` knows, and the apps set up by
hand. `ath mcp serve --app <name>` then refuses that name when it starts, and on
every request of a connector that is still running. The refusal names the way back:
`ath mcp install <app>` for an app `ath` knows, and `ath mcp access <name> --access
<level>` for an app set up by hand. An app that had neither Athletic Standard's
entry nor settings is not marked, because the remove changed nothing for it.

`ath mcp install` takes the name off the list only after it has written the app's
entry. A failed install puts the app's earlier settings back, as D388 says, and the
name stays on the list, so the app is still refused. `ath mcp access` takes the name
off when it saves settings for an app set up by hand, as before.

`ath mcp remove --yes` with no app names, and the question it asks at a terminal,
now cover the apps set up by hand too, as its help says ("without it, every app that
has it"). The refusal with no terminal names them as well. Running `ath mcp remove
<name>` again for an app set up by hand, after its settings were cleared, says that
there was nothing to remove and exits 0. Before, it refused with "is not an app ath
can set up".

An app with no settings that was never removed keeps full access, as section 11
says. A client set up by hand therefore still works before it has settings.

The reason: a chat that is open keeps its connector running after the app's entry is
gone. The connector reads `mcp.json` again before each request (section 14.3). With
no settings and no mark, it fell back to full access, on the record in the folder it
started in. A read-only Codex chat could save entries after the athlete removed
Codex. D392 already gives the rule: a remove must never widen what an app may do.

This extends D392 (v3.3.0), which marked only apps set up by hand. It changes spec
section 11, which describes the mark for those apps only, and the comment on
`Settings.removed`. It keeps D388: an app whose entry cannot be written keeps the
settings it had, and now also keeps the mark.

Rejected alternatives:

- Mark only the apps set up by hand, as D392 did, because `ath` takes the entry out
  of the apps it knows. Rejected because a chat that is still open keeps running the
  connector whatever the entry holds, so the entry's removal does not stop it.
- Treat every app with no settings as refused. Rejected because section 11 gives a
  client set up by hand full access before it has settings, and that is documented
  behavior that a remove does not touch.
- Take the mark off in the first settings save of `ath mcp install`, and put it back
  if the entry cannot be written. Rejected because a failed put-back would leave the
  app with neither settings nor mark, which is full access. Taking it off after the
  write needs no put-back.
- Let a running connector end when its settings disappear. Rejected because the app
  would start it again for a new chat from an entry `ath` may not see, and an ended
  process gives the chat no message. A refusal names the way back.

## D400. ath never shows the values in an app's entry

`ath` never prints what an app's entry named `ath` holds beyond what it needs to
name, and Claude Code keeps its entry when a new one cannot be added:

- Another program's entry is shown by its program alone, such as `npx`, never with
  its arguments. This holds at the terminal, on the install page, in the `left`
  outcome and its JSON, and in `ath mcp status --json`. There, such an entry is
  `{ "command": "<program>" }`, with no `args`, and an entry that is not a program,
  such as a web address, is `{ "command": null }`. Athletic Standard's own entry is
  still shown with its arguments, which hold only `mcp serve --app <name>`.
- When Claude Code's own `claude` command fails, the message shows the command as
  `claude mcp add-json -s user ath <entry>`, never the entry's JSON. In what `claude`
  printed, each text value from the entry is shown as `<hidden>`, in its plain form
  and in its JSON form, where quotes and backslashes are escaped. For Athletic
  Standard's entry these are the values under the keys the athlete added, such as
  `env`. For another program's entry they are every value except its `type`. A value
  shorter than 4 characters, such as `1`, stays, because it is no key and taking it
  out would scramble the message. The cleaning is done where `claude` is run, so the
  terminal, the `--json` report, the install page, and the warning from `ath
  --update` all get it.
- `ath` takes Claude Code's old entry out before it adds the new one, because
  `claude mcp add` refuses a name it already has. It first reads the whole old entry,
  whatever program it starts, including another program's entry that the athlete
  agreed to replace. When the add fails, `ath` adds the old entry back with `claude
  mcp add-json`, and says "the new entry could not be added, so the old one was put
  back". When that fails too, the message says the old entry was taken out and could
  not be put back, names `ath mcp install claude-code`, and names the keys the old
  entry had beyond `type`, `command`, and `args`, such as `env`, but not their
  values.
- An update of an entry with keys of the athlete's own, and putting an entry back,
  pass the entry to `claude mcp add-json` as one argument. Its values are on that
  command line while `claude` runs, where other users of the computer can read them.
  Claude Code offers no other official way to add such an entry, and `ath` must not
  write `~/.claude.json` itself, because Claude Code rewrites that file while it runs
  (section 14.1). So this stays, and the spec says so.

The reason: another MCP server's arguments, environment, or headers can hold a key,
such as `--api-key`. An AI agent that runs `ath mcp install` or `ath mcp status`
reads the output, and the report goes back to the chat app. A failed `claude`
command repeated the whole entry in its error, so a key in `env` reached the
terminal and the report. A failed re-add also left Claude Code with no entry, though
D388 and section 14.1 say that an app whose entry cannot be written keeps what it
had.

This extends D388 (v3.3.0): Claude Code's entry, not only the app's settings, is
kept when the new entry cannot be written. It changes spec section 14.1, which says
another program's entry "is shown" and does not say where an entry's values go. It
changes what the step 5 notes in `progress.md` record: "a failed Claude Code re-add
says the old entry was taken out".

Rejected alternatives:

- Put the old entry back only when it holds no keys beyond `type`, `command`, and
  `args`, and otherwise tell the athlete how to add it again. Rejected because it
  leaves Claude Code without a working entry after a failure the athlete did not
  cause, and the add that failed had already put the same values on the command line.
- Clean the text in `install.rs`, where the report is made. Rejected because the
  install page and `ath --update` use the same text and would have been missed.
- Show another program's arguments, with the ones that look like keys masked.
  Rejected because no rule can tell a key from another argument.
- Hide every value, short ones too. Rejected because a value such as `1` also
  appears in the ordinary words of a message, which would become unreadable.
- Write `~/.claude.json` directly, so no value is on a command line. Rejected
  because Claude Code rewrites that file while it runs and could undo the change or
  lose other settings.

## D401. A deletion that stops partway is finished later, and the page says what is left

The host saves a deletion request before it deletes anything the athlete asked to
delete on the account page. A request names the person, the copy's athlete ID or
the record's database ID, and whether the record's chat app approvals, consents, and
computer link go too. An account deletion saves one request for each copy, one for
each record on a linked computer, and one for the account, in one directory
transaction. The requests are in a new table, `deletion_requests`, in the
directory's step 3.

A record is deleted in three steps, in this order:

1. The photos in the bucket, with libSQL storage. The host lists every photo the
   record names, with no limit, and deletes each one. The step is then marked done.
2. The database and the record's files on this machine: the record folder or working
   copy, the copies a restore or a move left beside it, its photo uploads, and its
   staged writes. On a libSQL server the host deletes the database it made. The step
   is then marked done.
3. In one directory transaction: the record's directory rows, its deletion record,
   and the removal of the request.

The host holds the record's lock from the photo list to the end of step 2, so no
write adds a photo in between. A step marked done is skipped on a retry. A part that
is already gone counts as deleted. The deletion record takes the request's ID, so a
retry never writes a second one, and the host writes it only when the record is
deleted. If the photo list cannot be read, the host deletes nothing and stops before
the database. Only the database lists the photos, so the photo step is always done
before the database goes.

When it is certain that the server holds no record, there is no photo list and no
photo, and the deletion goes on. It is certain when Turso's Platform API or the
libSQL admin address answers 404 for the database, or when the database has no
record tables. Creating a record saves the athlete row before it makes the database
and its tables, so a creation that fails partway leaves such a copy. A record
without its tables never took a write, so it names no photo. An answer that is not
certain, such as a server that does not answer, stops the deletion.

While a request names a copy, the copy is gone for every reader and writer: the host
API, coaches, chat apps, and moves answer as if it did not exist. `ath-host restore`
refuses it with a message that says it is being deleted, and `ath-host backup` and
`ath-host migrate` leave it out. A read or a write that waited for the record's lock
while the deletion ran is refused too. So it cannot change a database that the
deletion leaves, such as one the operator made on the libSQL server, and it cannot
add a photo after the photos were deleted. Erasures that wait for that copy are left
for the deletion, which removes the whole record.

When the host starts, it finishes the unfinished erasures before it serves, as D264
requires. Then it serves, and finishes every unfinished deletion in a task of its
own. Serving first is safe, because nobody can read or change a copy while its
deletion is unfinished. A deletion that fails again is written to the log. The
account page lists each unfinished deletion under "Deletions not finished", with a
"Finish deleting" button. Sending the delete form again does the same. Only one
deletion of a person runs at a time. So when the host finishes one and the athlete
sends another, neither decides what to delete from a list that the other made old.

An account deletion goes on past a record that fails, so it deletes all it can. The
account stays until every record is deleted, so the athlete can sign in and finish
it. A copy made while an account deletion is open gets its own request when the
deletion goes on. A copy that is being deleted keeps the database ID that its request
names. So a linked computer with the same database ID is not counted as a second
record: the copy's request deletes the record's approvals and link, and the record
has one deletion record.

The page after a deletion that did not finish lists what was deleted and what is not
finished, and says how to finish. It never says "Nothing was changed". That message
stays only where nothing was saved or deleted, such as when the host cannot save the
request.

Two more fixes come with this. With libSQL storage, a write sends its new photos to
the bucket before it commits. When the commit fails, the host now removes each of
those photos whose record is not on the server. When the host starts, it also clears
the account downloads and merges that the last process left in its staging folder.
Each holds a copy of a whole record.

The reason: the host deleted a record's files before its directory rows, and wrote
nothing down first. A fault between the two left the rows, but the record could no
longer be read, so the account page dropped it and nothing could finish the
deletion. `ath-host restore` could then bring the deleted record back, and
`ath-host backup` stopped at that record for every athlete. A fault on the second of
two records said "Nothing was changed" when the first was already gone. With libSQL
storage, a photo list that could not be read counted as empty, so the database was
deleted and its photos stayed in the bucket with nothing to find them. The list also
stopped at 10,000 photos. A request to a bucket that does not answer waits about a
minute, so deletions that ran before the host serves could keep it down for minutes.

This extends spec section 15.4 (deletion) and D382. It follows D264, which finishes
unfinished erasures when the host starts, and keeps that rule for erasures. It
changes spec section 16: the directory's step 3 also holds deletion requests. Step 3
is new in 3.3.0 and not released, so the table goes in it, as D398 did for its
column. It keeps D391: the audit log stays.

Rejected alternatives:

- Delete the directory rows first, then the files. Rejected because a fault would
  then leave files with no row, which nothing can find or finish.
- Run the whole deletion in one directory transaction. Rejected because the bucket,
  the libSQL server, and the data folder cannot take part in it.
- Stop the host from starting when a deletion fails at start-up, as an unfinished
  erasure does. Rejected because one athlete's bucket fault would then keep the host
  down for everyone, and the athlete can finish the deletion on the account page.
- Finish the deletions before the host serves, as erasures are. Rejected because a
  bucket or a libSQL server that does not answer makes each deletion wait about a
  minute, so the host would not serve for minutes. An erasure must finish first,
  because until it does, the record still shows the erased entry. A copy whose
  deletion is unfinished shows nothing to anyone.
- Note deletions in `erasure_intents`. Rejected because an erasure names one entry
  and is applied again after a restore, while a record deletion has its own steps
  and must stop a restore.
- Add a directory step 4. Rejected because step 3 is not released yet.
- Mark a copy that is being deleted with a new athlete state. Rejected because the
  allowed states are set in the released step 1, and moves depend on them.
- Stop an account deletion at the first record that fails. Rejected because it then
  leaves more undeleted than it has to, while going on deletes all it can and the
  page names what is left.
- Count a photo list that cannot be read as empty. Rejected because the database
  then goes and the photos stay with nothing that names them.
- Count every photo list that cannot be read as unknown, even when the server says
  the database is not there. Rejected because a copy whose creation failed partway
  could then never be deleted, and neither could the account.
- Find a record's photos by listing the bucket. Rejected because an operator's
  bucket key may not be allowed to list: the guide asks only for read, write, and
  delete.
- Check the directory for a deletion request on every read and write. Rejected
  because it adds a directory query to every request. Only a request that passed the
  directory's check before the deletion began can reach the record, and the host
  refuses those once it takes the record's lock.
- After a failed commit, remove every photo the write sent. Rejected because a commit
  whose answer was lost may have saved the record, and removing its photo would break
  it. The host asks the server whether each photo's record is there.

## D402. The account download holds every copy, and the page deletes a copy by its athlete ID

The account page and its download list every athlete row the person owns on the
host, one entry for each athlete ID, in every state: active, moving to another host
(`frozen`), moved away (`retired`), and arriving (`staged`). Two copies with one
database ID are two entries. Chat calls and the approval page still see one record
for each database ID.

The download holds the package of each copy the host can read and pack, in
`records/<athlete id>.zip`. A copy that the host cannot open, cannot pack, or is
deleting is left out. `directory.json` then names it, with its state and one of three
fixed reasons, and `INCOMPLETE.txt` at the top of the zip says that the download is
not complete and lists those copies. `directory.json` has `"complete": false`. The
account page names a copy it cannot read too, and says the download leaves it out.
A reason never repeats the library's error text, because that text names host file
paths.

`directory.json` holds one entry for each copy and for each record only on a linked
computer, every computer link, unlinked ones too, and the host's other rows about the
person under `rows`. These are the apps of each copy, with their main marks, approved
data categories, approvals made ahead, and when each first used the record (D398).
They are also the invitations, guardians, notices, reviews, service records, moves,
erasure notes, remembered answers, chat app requests, grants and reads the person
holds as a coach, deletion records, and unfinished deletions. The hashes of codes,
the page session keys, and form tokens are left out, because they say nothing about
the person and must not be shown again.

When the host cannot list the person's records, the account page says so. Before, it
showed no records at all.

The delete form sends the copy's athlete ID with its database ID. The host deletes a
copy only when the signed-in person owns it. A form with only a database ID still
works when one copy has that ID. When two copies share it, the host deletes neither
and asks the athlete to use each copy's own button.

The chat app approvals, consents, and computer link of a database ID go with the last
copy of that database ID on the host. While another copy that is not being deleted
has it, they stay, because that copy still uses them. A single copy with a linked
computer works as before: deleting the copy also removes the approvals and the link.
The apps of each copy are kept by its athlete ID, so they go with that copy only.
When the host cannot read a copy, it does not know the copy's database ID. Deleting
that copy then leaves the approvals and links of its record, and the page says so:
the account page lists them, and the athlete can remove them there.

The reason: the download used the list that chat calls use. It skipped a copy it
could not open and kept only the first of two copies with one database ID, so the
download could leave records out while it said it held everything. One copy that
failed to pack made the whole download fail. Deleting the account then removed what
the download had left out. The delete form named a record only by its database ID,
so the athlete could not choose between two copies, and deleting one removed the
approvals the other still used.

This extends spec section 15.4 (export and deletion) and D389, which names a record by
its database ID: the account page names a copy by its athlete ID. It follows choice G
of the 3.3.0 fixes: the download includes a package for every copy the host can read,
moved-away and arriving copies too, and lists every athlete row with its state and,
for one it cannot read, a plain reason. It changes the operation text of
`GET /account`, `GET /account/export`, `POST /account/records/delete`, and
`POST /account/delete`, and `DeleteRecordForm` gains `athlete`, with `record` now
optional.

Rejected alternatives:

- Change `known_records()` to return every copy. Rejected because chat calls and the
  approval page rely on one record for each database ID.
- List moved-away and arriving copies in `directory.json` without their packages.
  Rejected because spec section 15.4 promises everything the host holds, and
  deleting the account deletes those copies too.
- Fail the whole download when one copy cannot be read or packed. Rejected because
  the athlete then gets nothing, not even the copies that are fine.
- Give the library's error as the reason. Rejected because it names the host's file
  paths.
- Delete the shared approvals, consents, and computer link with any copy. Rejected
  because the other copy of the same record still uses them.
- Keep the shared rows until the account is deleted. Rejected because deleting the
  last copy of a record must remove its approvals and link, as it did before.
- Put page sessions and code hashes in the download. Rejected because they are keys,
  not data about the person, and showing them again only adds risk.
