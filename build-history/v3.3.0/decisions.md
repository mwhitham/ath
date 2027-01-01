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

## D403. A confirmed erasure or repair holds only for the list the athlete saw

The connector's form for `erase` says how many records and files go. The form for
`repair` with `from_revision` says how many records it rebuilds. The ID the athlete
types then holds for that list only. For `erase` the list is each record with its
current revision, and each attached file by its attachment record. For `repair` it is
each record it rebuilds from its saved version. The list's code is a SHA-256 of
those entries in sorted order. The database revision is not part of it, and the code
holds no health value.

The connector reads the list from the preview it runs before the form. On MCP
2026-07-28 the code is sealed in the request state beside the ID, so an app cannot
change it. The second call makes its own preview and compares the two lists. On MCP
2025-11-25 the form is open while the call waits, so after the answer the connector
makes the preview again and compares. When the lists differ, nothing is changed. The
refusal says that the list changed, names the count the form showed and the count
now, and asks the app to call the tool again, which shows the athlete a new form.

The connector then passes the code to the command, as `--expect-erasure <code>` or
`--expect-revision-align <code>`, beside the typed ID. No tool offers either option
as an input, as no tool offers the typed ID. The command makes its own list and
refuses when the code differs. `ath erase` erases only when the database revision
is still the one its list was made at, inside the erase transaction (D107). `ath
repair` reads the database revision before it makes its list, rebuilds only that
list, and repairs only at that revision. So the comparison and the change are one
step. A refused repair makes no backup. A script can pass the same options.

The code travels to a linked computer in the tool call, in its own field,
`confirmed_list`, which older calls leave out. A computer that gets a call of
`erase`, or of `repair` with `from_revision`, with a typed ID and no code refuses it
and changes nothing. `ath mcp link` first ships in 3.3.0 with this rule, so every
computer that can link knows the field.

The reason: the athlete approves what the form shows. Before, the form named only
the record ID, and the command made a new list when it ran. A result linked to the
workout while the form was open was erased too: the athlete answered for 9 records,
and 10 were erased. `repair --from-revision` had the same gap: the athlete confirmed
1 record, and 2 were rebuilt. The database revision is left out because an unrelated
write, such as a wearable sync, would then cancel every answer. The maintainer's rule
for choices not listed applies: this keeps the athlete in control, and it stores no
extra health data.

This extends D107 (v1.0.0), where the erasure needed the record revision and the
unchanged database revision of the command's own preview. It now also needs the
list the athlete confirmed. It extends D378 (v3.3.0): the form asks as the terminal
does, and the terminal says how many records go. It extends D132 (v1.0.0) for `ath
repair --from-revision`. It changes the example wording in spec section 12.5, the
list of inputs the connector supplies in section 12.2, and what a linked computer
refuses in section 15.2.

Rejected alternatives:

- Compare the database revision of the form's preview. Rejected because any
  unrelated write, such as a wearable sync every few minutes, would cancel the
  athlete's answer.
- Put the code only in what the sealed request is bound to. Rejected because a
  changed list would then look like a changed request, and the refusal would say "the
  confirmation does not match this request". The athlete would not learn that the
  list changed. Sealed in the state, the code still cannot be changed, and the
  refusal can say what changed.
- Compare only in the connector. Rejected because another command can still write
  between the connector's check and the command's own preview. A linked computer also
  runs the command, not the host's check.
- Send the code among the tool's inputs, as `expect_erasure`. Rejected because the
  connector's own value would then sit among the inputs the app chose, and every
  step that reads those inputs would have to tell the two apart.
- Make the typed confirmation an object that holds the ID and the code. Rejected
  because it changes a field the host and the computer already exchange. A field of
  its own says plainly what is missing when a call comes without it.
- Print the code in the `--json` preview of `ath erase` and `ath repair`. Rejected
  because it changes the 2.1.0 output that the command-line tests keep. The connector
  makes the same code from the records and files that the preview already lists.
- Show a new form in the same call when the list changed. Rejected because the
  athlete should first read in the chat why nothing was erased. The next call shows
  the new form.
- Count a file that is missing on disk as a change. Rejected because a file can go
  missing on its own, and the erasure removes its record either way.

## D404. A hosted save reaches the record its preview ran on

The hosted connector remembers, for an hour, which record answered each preview a
chat app showed. It finds a preview by the person, the app, the saving tool, and the
tool's inputs, in any order, with photos by their names and bytes. The record is not
part of it. This covers every saving tool, not only `log`. Only a call of the
`preview` tool is remembered. The preview a form makes before an erase is not,
because it runs on whichever record answers the form.

- A save of the same call that would reach a record with another database ID saves
  nothing. The refusal names both database IDs and asks the app to preview again. A
  new preview replaces the one remembered, so its save goes ahead.
- The preview a form makes before an erase, a migration, or a repair is part of the
  save, so it is refused in the same way. The athlete is never asked to type an ID
  for a record the app's preview did not show.
- A save may land on another home of the same database ID. A home is the copy on the
  host, or one link of a computer. A computer that links again, as when `ath mcp
  link` starts again, answers on a new link. So does another computer with a copy of
  the same record. The athlete approved that record. A `log` save that lands on
  another home than its preview is compared with the plan the athlete saw, as spec
  section 12.4 compares a save with its preview in one process:
  - On the copy: the copy plans the entry, as the app may see it, and saves only when
    that plan is the one shown.
  - On a computer: the host first asks the computer for a preview of the same call,
    and sends the save only when that plan is the one shown. The computer then checks
    its own save against that preview, as `ath mcp serve` does.
  - A different plan saves nothing. The refusal says where the preview ran and asks
    for a new preview. Between the computer and the copy, it also says that the two
    can differ until the next `ath host sync`.
- A `log` save that stays on the copy is compared with the plan the host remembers
  too. The copy runs in the host's process, and that process's own memory holds every
  person's previews, at most 100. Other people's previews could push the athlete's
  out of it.
- A save that succeeds forgets its preview. A save with no preview remembered takes
  the record that answers now, as before: the newest approval whose record can
  answer, with a connected computer before the copy.
- The host keeps no inputs and no plan in this memory. It keeps digests made with a
  key that is new each time the host starts, the database ID, which home answered,
  and the time. The memory is never written to disk, so a restart forgets it. At most
  100 previews are kept for each person, and the oldest goes first, so one person's
  previews never push out another's.

The reason: each chat call picks its record again. With one app approved for two
records, a preview ran on one laptop, that laptop went offline, and the save went to
the other laptop's record, which the athlete never saw a preview of. The check that
`ath mcp serve` makes did not catch it, because it finds a preview by the record's
path in its own process. A save on another record, or on another home of the same
record, looked like a save with no preview. The copy on the host can also be behind
or ahead of the computer until the next sync, so the same inputs can plan a
different entry there. Two computers with copies of one record can differ in the
same way. And a computer whose `ath mcp link` started again has lost its own
previews.

This extends D389, whose rules each keep an app from reaching more than the athlete
approved, and which names a record by its database ID. It extends spec section 12.4,
which checks a `log` save only against a preview "shown in that process", and spec
section 15.3. It keeps the rule in section 12.4 that a save with no preview is not
checked.

Rejected alternatives:

- Keep one record for each chat session. Rejected because MCP 2026-07-28 has no
  session, and a fixed record would stop the copy from answering when the computer
  sleeps.
- Refuse every save that lands on another home than its preview, even with the same
  database ID. Rejected because the athlete approved that record, and a laptop that
  sleeps between the preview and the save would then make the copy useless for that
  save.
- Let a save move to the other home without comparing the plan. Rejected because the
  copy can be behind the computer, so the save could store an entry the athlete never
  saw.
- Compare only a save that moves from the computer to the copy. Rejected because a
  chat can save on the copy before the computer syncs, so the copy can be ahead too.
  The athlete stays in control only when both directions are checked. The extra
  preview runs only for a `log` save that reaches a computer on another link than
  its preview.
- Count every computer with the same database ID as one home. Rejected because each
  link keeps its own previews. A second computer, or a computer whose `ath mcp link`
  started again, has no preview of the call, so nothing would check its save.
- Name a computer by its link ID in the host's directory. Rejected because two
  computers with copies of one record share that ID.
- Compare every save on a computer on the host. Rejected because the link a preview
  ran on checks its own save. The extra preview would add a second call to every
  save and check nothing more.
- Rely on the copy's own memory for a save that stays on the copy. Rejected because
  that memory is shared by every person on the host and keeps at most 100 previews.
  The host's memory keeps each person's previews apart.
- Keep the plan's text on the host. Rejected because the host would then hold health
  data from a record that lives on the computer. A digest made with the host's own
  key compares just as well and names nothing.
- Remember the preview each time a home runs one. Rejected because the preview a form
  makes before an erase would then replace the app's preview with the record that
  answers now, and the check would always pass.
- Find a photo by the address the chat app gives. Rejected because an app can give a
  new address for the same file on each call. The bytes stay the same.
- Send the shown plan to the computer inside the tool call. Rejected because it
  changes the message every linked computer reads. The host's own preview of the same
  call needs no new field.

## D405. An app writes only the parts its categories allow

An app that is not a main app needs the right operation on the category of each part
it writes, not only on the category of the record as a whole. This holds on a host,
on a hosted copy, and for chosen data on the computer. Coaches, services, and full
access are unchanged.

**Adding a record.** Each part of the new record that the classification table puts
in its own category needs `add` on that category. That covers a field such as a
workout's `route` (`location`), `heart_rate_samples` (`workout_streams`), or
`maximum_heart_rate_bpm` (`training_performance`); each supplied field by its key;
each summary by its name, the summaries of each lap included; and a named time zone
(`source_time_zone`), which is `location`, as the read filter has it (D340). A part
the table does not classify is refused, and so is account identity, as an
unclassified record already is. Free text is allowed. It is what the athlete asked
the app to save, such as a meal's description or a photo's file name, and the app
cannot read it back.

**Changing a record.** When an app adds, changes, or removes a part that has its own
category, it must read that category and hold `change` on it. This covers each field
and part with its own category, each supplied field by its key, each summary by its
name, free text, and a named time zone. Summaries are compared category by category:
the ones the app was shown against the ones it sent. A part sent back as it was shown
always passes. Numbers are compared by value, so an app's `2` is a stored `2.0`. A new
value must also come back whole through the read filter for the same app: a named
time zone without `location`, or a reference to a record the app cannot see, is
refused. The record's own category is still checked before and after the change, so
a change that moves a record into another category, such as a heart-rate recording
taken out of its workout, needs `change` on both.

**Laps.** While a stored lap holds a summary the app cannot read, that lap is known by
its start and end times when it has both, otherwise by its label. A lap whose times or
label appear once among the stored laps and once among the sent laps is that sent
lap, wherever the app put it. When a lap known by its times has times that appear
nowhere among the sent laps, it is known by its label instead, if no other stored lap
has that label. One sent lap with that label is that lap, so a lap moved with new
times, or with none, keeps its summaries. Two sent laps with that label cannot be told
apart, so the change is refused. Otherwise a lap whose times or label appear nowhere
was renamed or re-timed in place, so it stays where it was. A lap whose times or label
are shared cannot be told apart, so it must come back as it was shown, where it was.
A change is refused when the sent lap a stored lap would go to has the times or label
that another stored lap is known by, or a label that only another stored lap has. It
is refused too when one sent lap would get the hidden summaries of two. The app still
cannot add or remove laps while any lap holds a hidden summary. Laps with nothing
hidden stay free to edit, add, remove, and reorder.

**Data that is not a record.** Before any part is put back, an app's change is checked
for names the record type does not have, and for a value of the wrong kind where the
merge needs an object, a list, or a record ID. Such data is refused as invalid, in the
words the record decoder uses, such as `record: Unrecognized key: "nutrtion"`. On a
host the answer is `400 invalid`, not `403 permission_denied`. The data cannot be
decoded whole first, because an app cannot send a required part it cannot read, such
as a meal's description. A misspelled name is a mistake in the data, not a part the
app may not read, so the answer says so.

The reason: D343 says an approved app writes "within its categories and operations",
but the check looked only at the category of the record as a whole. An app with
`change` on `profile_basics` and read-only `nutrition` could change the foods the
athlete avoids. An app with `add` on `completed_workouts` could add a workout with a
GPS route, which stores location data the athlete never let it write. An app without
`location` could add a named time zone that the same filter hides from it. After an
app swapped two laps, the second lap held the first lap's hidden maximum heart rate,
because hidden summaries went back by place in the list.

This extends D374 (v3.3.0). D374 put back the parts an app cannot read, but let any
part the app could read take a new value, and put each lap's hidden summaries back "in
place", by position. Its sentence "Each lap keeps its hidden summaries in place, so
while any lap holds one, the app can change laps but not add or remove them" now
reads: each lap keeps its hidden summaries on the lap they belong to, matched by its
times or its label, and while any lap holds one, the app can change and reorder laps
but not add or remove them. It applies D343's "within its categories and operations"
to each part. It keeps D393 and D342: free text stays `personal_notes` for reading. It
changes spec section 13.1, which gains a line for these rules.

Rejected alternatives:

- Check only the record's own category, as before. Rejected because an app could
  change or add data in categories the athlete gave it read-only or not at all.
- Require `personal_notes` for free text in an add. Rejected because `personal_notes`
  is private and never offered to an app (D345). No app could then log a meal, whose
  description is required, or attach a photo, whose file name is free text. The text
  is what the athlete asked the app to save, and the app cannot read it back.
- Allow a part the table does not classify in an add, because it is never shared.
  Rejected because the athlete cannot see or choose what such a part holds, and a
  record the table does not classify is already refused.
- Let reading `location` be enough to write a named time zone. Rejected because a
  part with its own category needs `change` on it, and the read filter treats a named
  time zone as `location`.
- Put lap summaries back by position, as before. Rejected because a reorder moved
  readings to the wrong lap.
- When a lap's times appear nowhere, keep it where it was without trying its label.
  Rejected because an app that removed or shifted every lap's times and reordered the
  laps would put each lap's hidden readings on another lap, though each lap's own
  label showed where it went.
- Use a label as the second identity even when two stored laps share it. Rejected
  because laps named "Lap", "Lap" and re-timed in place would then be matched to each
  other's readings, or refused.
- Decode the app's data before the merge, as before. Rejected because a required part
  the app cannot read, such as a meal's description, is missing from what it sends,
  so every correction of such a record was refused.
- Report a misspelled name as a part the app cannot read. Rejected because the app
  then hears a permission problem for a typing mistake, and the owner, a coach, and a
  service hear `400 invalid` for the same data.
- Match laps only by unique times, then by unique labels, and refuse every other lap.
  Rejected because a lap renamed in place, which D374 allows, would then be refused.
- Compare the JSON values as they arrive. Rejected because an app's JSON writes a
  stored `2.0` as `2`, so an unchanged number would count as a change, and a part in
  another category could not be sent back unchanged.

## D406. `ath sync on --json --yes` switches scheduled pulls on

`ath sync on <provider>` reads `--json` and `--yes` together as the athlete's
confirmation, as `ath pull` does (D358):

- `--json` alone is a preview. It adds nothing and prints, as JSON, the entry it would
  add: the provider, `sync_on: false`, the database, `every_hours`, the scheduler, the
  command the scheduler runs, and `write_confirmed: false`.
- `--json --yes` adds the entry and prints only JSON: the same fields, with
  `sync_on: true` and `write_confirmed: true`. It prints no sentence first.
- When the entry is already there, `--json` prints the same fields with
  `sync_on: true` and `already_on: true`, with or without `--yes`, and adds nothing.
  Without `--json`, the sentence stays as it was.
- Without `--json`, nothing changes: the command prints what the entry does, then asks,
  or switches on with `--yes`.

The MCP connector already saves `sync_on` with `--yes --json` (spec sections 12.2 and
12.4), and the shared confirmation step returns "do not write" whenever `--json` is
set (rule S18). So the save always came back with `sync_on: false`, the chat said
"Done", and the scheduler held no entry. The same command run by a script did the
same. The command printed a sentence before its JSON, so no script could read the
result either. The athlete still approves each entry: the chat app asks before the
save, and the preview shows the entry first.

The MCP connector's summary line also reads the result. The result is what the command
reported, or else the JSON object at the start of its output. A save whose result says
`write_confirmed: false` or `sync_on: false` says "Nothing was saved", and one that
says `already_on: true` says "Nothing changed". Only the rest say "Done". `ath migrate`
on a record that is current, and `ath repair` with nothing to repair, print their
preview, which says `write_confirmed: false`, and then a sentence. So chat says
"Nothing was saved" for them. A command that writes reports what it wrote, so its own
preview never decides the line.

This is a per-command exception to D377's rejected alternative, "Change `--json
--yes` to print the saved result", as D358 is for `ath pull`. Rule S18
(`build-history/v2.1.1/appendix/command-behavior.md`) stays true for the shared
confirmation step, which every other command keeps. It extends D356, whose confirm
step now also runs through the chat app's approval prompt, and spec section 12.4,
whose preview shows exactly what the save adds. `ath apply --save --yes --json`
already writes and prints JSON, so it needs no change.

Rejected alternatives:

- Make the shared confirmation step treat `--json --yes` as approval for every command.
  Rejected because rule S18 makes `--json` a preview that never writes, and scripts
  rely on it. Changing it for one command keeps every other command as it was.
- Stop passing `--json` to the `sync_on` save in the connector, and read the sentence.
  Rejected because the chat needs the result as JSON (spec section 12.3), and the
  sentence names no fields an app can check.
- Remove `sync_on` from the chat tools. Rejected because the maintainer asked for every
  command as a tool (D377), and the chat app's prompt is the confirm step D356 asks
  for.
- Keep "Done" for every save that exits with status 0. Rejected because a save that
  wrote nothing then reads as a success, which is how this bug went unseen.
- Read the sentence a command prints last, such as "no migration is required", to
  tell a save that wrote nothing. Rejected because those sentences are written for
  people and can change. The `write_confirmed` field is what scripts already check.
- Say "Nothing was saved" for every save that reported nothing. Rejected because a
  command that forgets to report would then tell the athlete a save failed when it
  worked, and the athlete might save it twice.
- Leave the preview as `{provider, sync_on: false}`. Rejected because the athlete would
  approve an entry without seeing what it runs, how often, or on which record.

## D407. The computer that last ran `ath mcp link` keeps a record's link

Each run of `ath mcp link` makes a new link identity for the computer, and the host
keeps a record's link for the computer that last ran it.

- The identity is a random ID: a version 4 UUID, written as 32 hex characters. `ath
  mcp link` saves it with the link settings in `mcp.json`, as `computer_id`. It
  names nothing about the computer: no machine name and no hardware ID.
- The hello names the computer by that ID. The hello of the check that `ath mcp
  link` makes also says `new_link: true`. The host then writes the ID into the
  record's `computer_links` row, or makes the row, and closes another computer's
  live link of the record with code 4003.
- A hello from `ath mcp link --run` links only while the row names that computer.
  The host refuses a hello with another ID with code 4003 and a reason that says
  another computer ran `ath mcp link` for the record after this one, and that `ath
  mcp link` here takes the link back. So an old computer that was off when a new
  one linked never takes the link back when it wakes.
- A hello from `ath mcp link --run` never makes a row. When the record has no row,
  the host refuses it with code 4002 and a reason that says the host holds no link
  of the record for this computer, and that `ath mcp link` here links it again. So
  an old computer that was off through a new computer's `ath mcp link` and its `ath
  mcp unlink` stays unlinked too. Code 4002 is used, not 4003, because no other
  computer may hold the link: the computer's own text for 4003 says the record was
  linked again on another connection, and `ath mcp unlink` after a 4003 does not
  tell the host.
- The computer stops after a 4002 or a 4003, as after any refusal the athlete must
  act on, until `ath mcp link` runs again.
- `ath mcp unlink` sends `goodbye` in place of `hello`, with the database ID and the
  ID. The host links nothing for it, skips the limit on computers, and never
  replaces a live link. It deletes the row only when the row names that ID and is
  not unlinked, and then closes a live link of that same ID with code 4006.
  Otherwise it changes nothing. It answers by closing with code 4006 and a reason
  that says what it did: it forgot the link, the computer was already unlinked on
  the account page, the record was already deleted there, another computer holds
  the link, or it holds no link of this computer now. The computer prints that
  reason, and its `--json` output says `host_told: true` and gives the reason as
  `host_said`.
- On macOS and Linux, `ath mcp unlink` stops the link process before it says
  goodbye, and the stopping process closes its link with code 4006. So the host has
  often forgotten the link when the goodbye comes. The reason "holds no link of this
  computer now" is true in that case too. It never says that there was no link to
  forget.
- The host closes a goodbye with another code only when it cannot answer it: 4000
  for another link protocol, 4002 for a goodbye that names no record, and 1011 when
  its directory fails.
- A running link that closes with code 4006 after `ath mcp unlink` is forgotten in
  the same way: only when the row names its ID.
- When the computer's saved state says another connection took the link (close code
  4003), `ath mcp unlink` does not reach the host, because the host holds no link of
  this computer to forget. `host_told` is then `null`, and the command says why.
- A host that refuses the goodbye with code 4001 has the computer unlinked already.
  `ath mcp unlink` says so, and does not say that the host could not be told.
- The ID is optional in the hello and in the goodbye. A computer that sends none
  counts as one computer with no identity. It links while there is no row, or the
  row names no computer, and among such connections the last one wins, as before.
  Its hello may make the row. It never takes the link from a computer that sent an
  ID, unless its hello says `new_link`. Its goodbye forgets the row only when the
  row names no computer and no connection holds the record now. Every `ath` from
  3.3.0 on sends an ID, so this rule covers only other programs and tests.
- The row keeps the ID in a new column, `computer_id`, of directory step 3, which is
  new in 3.3.0. The account download lists it with the row.
- After the host adds a new link to its list of live links, it reads the row again
  before its welcome. An unlink, a deletion, a goodbye, or another computer's new
  link that changed the row meanwhile then ends the new link.
- A WebSocket close reason holds at most 123 bytes, so every reason the host closes a
  link with is short. A test checks each reason that the link code holds, including
  the ones the record deletion uses. The computer puts its own sentence about what
  to do before the host's reason.
- When `ath mcp link` runs again for the same host and the same database ID, with
  the saved sign-in, it saves the new ID in the earlier link's settings as soon as
  the host welcomes the check. It does this before any later step can fail. The
  host has saved the ID by then. So when installing `ath` from `npx`, or saving the
  sign-in, fails afterwards, the earlier link starts again as the computer the host
  knows.

Two failures still leave the earlier link with its old ID. One is a connection that
drops after the host saved the new ID and before its welcome. The other is a later
step that fails after a new browser sign-in, because the person may differ from the
earlier link's, and their row kept the old ID. The host then refuses the earlier
link with code 4003, and running `ath mcp link` again fixes it.

A host whose directory was restored from an older backup refuses some computers
until each runs `ath mcp link` again. A computer that linked after the backup finds
no row, and is refused with code 4002. One that ran `ath mcp link` again after the
backup finds the old ID in the row, and is refused with code 4003.

The reason: a link is named by the person and the database ID (D389), so two laptops
with copies of one record share one row. To say goodbye, the old laptop opened a
full link. That replaced the new laptop's connection, which closed with code 4003
and stopped until the athlete ran `ath mcp link` again. The goodbye then deleted the
shared row. A laptop that was off when the new one linked never learned that it was
replaced, so when it woke it took the link back. When the new laptop was unlinked
while the old one slept, the old one made the row again when it woke, and chat apps
approved for the record reached it. An athlete who moved to a new laptop wants the
new one to answer, and the old one to answer only after they run `ath mcp link` on
it. A new ID on each `ath mcp link` follows that choice. It keeps device details
off the host. A copied settings folder, as a move to a new computer makes, stops
counting as the old computer once `ath mcp link` runs on either one.

This changes D389's sentence "The computer's hello message cannot tell a new `ath
mcp link` from a restart": `new_link` now tells them apart. The rest of D389 stays:
an unlink on the account page lasts until "Allow again". It changes spec section
15.2, where `ath mcp unlink` closed a link with code 4006 and the last computer to
connect took the link. It extends the rule in 15.2 that a stop the athlete must act
on lasts across logins.

Rejected alternatives:

- Keep the last connection's win, and only skip the goodbye after a saved 4003.
  Rejected because a laptop that was off never learned that it was replaced, so its
  goodbye and its next start would still end the new laptop's link.
- Send the ID in the hello, and keep the goodbye as a link that closes with code
  4006. Rejected because the host replaces the live link when the hello arrives,
  before the close shows that it was a goodbye. A hello from another ID looks the
  same as a real new link.
- Use the machine's name or a hardware ID. Rejected because a copied settings folder
  or a restored backup would carry it, so two computers would count as one. The host
  would also hold a device detail it does not need.
- Keep the same ID across runs of `ath mcp link` on one computer. Rejected because a
  computer with a copy of the settings folder would then share it for good. With a
  new ID on each run, the computer where the athlete last ran `ath mcp link` keeps
  the link.
- Let a hello from `ath mcp link --run` with another ID take the link while the
  other computer is off. Rejected because the athlete who moved to a new computer
  would find the old one answering again with no action of theirs. D389 rejects the
  same for an unlinked computer.
- Let a hello from `ath mcp link --run` with an ID make the row when there is none.
  Rejected because an old computer that slept through the new computer's link and
  unlink would then link the record again by itself, and chat apps approved for the
  record would reach it.
- Refuse that hello with code 4003. Rejected because the computer would then say
  that the record was linked again on another connection, which is not so after an
  account deletion or a restored backup. `ath mcp unlink` after a 4003 would also
  skip telling the host.
- Make the ID a required field. Rejected because a link client other than `ath`,
  such as a test client, would then be refused outright. With an optional field it
  keeps the earlier rule, and it can never take a link from a computer that sends
  an ID.
- Give each computer its own row. Rejected because a chat call names a record by its
  database ID (D389), so one computer must answer for each record. With two rows the
  host would have to choose between them on each call.
- Answer the goodbye with a text message before the close. Rejected because the
  close reason already carries a short sentence, and one close is simpler for every
  client.
- Have `ath mcp unlink` say goodbye before it stops the link process, so the host
  answers "forgot". Rejected because the answer would still depend on timing: a link
  process that is reconnecting, or a stop that the system starts, can close the link
  first. A reason that is true in both orders is simpler.
- Save the new ID in the earlier link's settings whenever the check sent its hello.
  Rejected because a host that refused the check before saving the ID would then
  refuse the earlier link.
- Save the new ID in the earlier link's settings after a new browser sign-in too.
  Rejected because the person may differ, and their row kept the old ID, so the
  earlier link would be refused.
- Keep the old goodbye message for a host that predates the ID. Rejected because no
  host with the link protocol has been released. The link first ships in 3.3.0 with
  this rule.

## D408. A deleted record's computer stays unlinked, and a computer cannot bring back a deleted account

When the athlete deletes one record on the account page, the host keeps the
record's computer link row and marks it unlinked. A computer cannot make a deleted
account again by itself.

- The deletion sets `unlinked_at` on the record's `computer_links` row, and sets a
  new column, `unlinked_by`, to `deletion`. An unlink on the account page sets it to
  `page`. The column is in directory step 3, which is new in 3.3.0. The deletion
  still deletes the record's chat app approvals and consents.
- The host marks the row before it ends the record's live link, and again in the
  deletion's last transaction. So a computer that links again in between is refused
  too.
- A computer that was asleep is refused with code 4001 when it wakes. Its reason says
  that the record was deleted on the account page. It stays refused until the
  athlete chooses "Allow again" there. The account page lists the row as unlinked,
  with "Allow again", which clears both columns.
- The kept row holds no health data: the database ID, the `ath` version, the
  computer's link identity, and times. Deleting the whole account removes every row,
  unlinked ones too, as before. The same person can sign up again later, by choice.
- After a whole account is deleted, a computer cannot make the person and its link
  again by itself. The link route reads the person without making them. A person
  with an account deletion record and no principal row is refused on each hello with
  code 4002, and a reason that says to sign in on the account page, then run `ath
  mcp link`. A goodbye from them gets code 4006 and "no link to forget". The route
  writes nothing to the directory for them.
- The principal row comes back when the person signs in to the host again: on the
  account page, or through a chat app or an app of the host API. Each of those is
  the person acting. Only the computer's link never makes it.
- The account deletion removed the computer's row, so after the person signs in
  again, `ath mcp link --run` on the computer finds no row. The host refuses it with
  code 4002 until `ath mcp link` runs on it (D407). The guides
  and the host API descriptions say that the computer is refused until the person
  signs in to the host again, such as on its account page, and then runs `ath mcp
  link`.
- On a host that takes people by invitation only, a computer link counts as knowing
  the person only while it is not unlinked. A person whose only links are unlinked
  is refused on `/mcp` and on the approval page. Their computer still reaches
  `/v1/links`. Its goodbye is answered, and its hello for an unlinked record hears
  code 4001 and why. A hello for any other record is refused with code 4002 and the
  host's invitation message. "Allow again" admits the person again.
- The account page, the host API descriptions, and the guides say that the computer
  is unlinked, not that its link was deleted.

The reason: deleting a record deleted its `computer_links` row. A computer that was
asleep missed the 4001 close. When it woke on a host with open enrollment, it
registered the record again. The deleted record was back on the account page, and a
chat app approved for it later would reach it. D389 says that an unlink lasts, and
rejects letting an unlinked computer link again on its next start. A whole account
deletion had the same fault: the computer's sign-in made the principal row again,
and then a new link. And `knows()` counted unlinked rows, so on an invitation-only
host an unlink kept the person admitted.

This extends D389, so that a deletion lasts as an unlink does. It changes D401's
third step: the record's computer link is marked unlinked, not deleted. D402's rule
that the approvals, consents, and computer link stay while another copy of the
record stays is unchanged. It changes spec section 15.4, where deleting a record
removed its computer links, and where a person with any linked computer counted as
known.

Rejected alternatives:

- Delete the row, as before. Rejected because a sleeping computer links the deleted
  record again when it wakes.
- Delete the row once the computer has been refused once. Rejected because the
  computer would then link the record again on its next try.
- Keep the computer links after an account deletion, to refuse the computers.
  Rejected because deleting the account removes everything the host holds about the
  person. The deletion record already keeps the principal ID, which is enough to
  refuse a computer.
- Accept that a sleeping computer makes a deleted account again, because no chat app
  can reach the record without a new approval. Rejected because the person and the
  record would show on the host again with no action of theirs.
- Refuse every sign-in of a deleted account, also on the account page. Rejected
  because the person must be able to come back by choice.
- Keep counting unlinked rows in `knows()`, and say so. Rejected because an unlink
  on an invitation-only host would then admit the person for good.
- Refuse a person whose only links are unlinked before the WebSocket opens, as for a
  stranger. Rejected because their `ath mcp unlink` would then say that the host
  could not be told, and their computer would show a sign-in refusal in place of
  "Allow again".
- Find the reason for an unlink from the deletion records. Rejected because after
  "Allow again" and a later unlink on the page, the reason would still say that the
  record was deleted. A column on the row says it exactly.

## D409. A save matches its preview in any input order, and an app's write stays in what it can see

This extends D404 (a save and its preview) and D405 (what an app may write). Coaches,
services, and full access are unchanged. Free text stays allowed when an app adds a
record, as D405 says.

**A save and its preview (extends D404).**

- A preview is found by its inputs in any order. The connector sorts the names in
  each object of the inputs before it looks for the preview. This holds for
  `ath mcp serve`, a linked computer, and the copy on a host, which all find a preview
  the same way. A chat app can send the same inputs in another order on the next call.
- `grade` is compared with its preview, as `log` is. A save of `grade` plans the grade
  again from the record, and saves only when that plan is the one shown. The plan
  leaves out the new grade's ID, the ID of a link it makes, and the time the plan
  takes from the clock. The prediction and the result are named with their
  revisions, so a result corrected after the preview gives another plan. This holds
  on the computer, on a linked computer, and on the copy on a host, with the host's
  memory for each person as D404 describes.
- After a save on the copy succeeds, the copy forgets its preview, as the host's
  memory and `ath mcp serve` already do.

**What an app may write (extends D405).**

- **Level.** An app's add or deletion needs the operation on each part's category at
  that part's level, and on the record's own category at the record's level. A
  route is `location` at the detail level, so `add` on `location` at the summary
  level does not let an app add one. A time zone name is `location` at the summary
  level. A change already needs the app to read each part it changes, at that part's
  level.
- **Links in an add.** Each record ID in a link field, and each `{record_id,
  revision}` reference in the data, must name a record the app can see. A hidden
  record and a missing one get the same refusal. A record the same write adds, such
  as a photo a log entry names, counts as one the app can see when the app may read
  it.
- **A change or a deletion names a record the app can see.** On a host, any other
  record gets the answer a missing record gets, `404 not_found`, as the connector on
  the computer already answers "record not found". This covers a record outside the
  app's data window. The host checks this before it checks the data a change sends,
  so data with a misspelled name gets the same answer for a hidden record and a
  missing one.
- **A deletion takes every part.** The app must read each part that has its own
  category and hold `delete` on it at that part's level: a field such as a workout's
  `heart_rate_samples` (`workout_streams`), each supplied field by its key, each
  summary by its name, a named time zone, and each extension. A part the table does
  not classify, or account identity, stops the deletion. Free text and links go with
  the record. No app can read free text, so requiring it would stop every app from
  deleting a meal it logged. A deletion leaves a linked record in place.
- **Laps.** A lap with a hidden summary that cannot be matched to exactly one sent lap
  is refused with the reason. It is never placed by its position. A stored lap is
  known, in order, by its start and end times, by a label no other stored lap has,
  or by its start time or end time alone when no other stored lap has the same one.
  The first of these that a sent lap has decides. A lap known by none of them must
  come back as it was shown, where it was. A lap whose times and label all changed
  is the one sent lap left over, only when no other lap changed in the same way and
  that sent lap is where it was. So an app can rename or re-time one such lap at a
  time, and can still move the boundary between two laps called "Lap".

The reason: a chat app writes the same inputs in any order, so the check of D404
missed a save whose preview it had shown. A save of `grade` planned again from the
record, so a result corrected between the preview and the save gave a grade the
athlete never saw. An app with `add` on `location` at the summary level could add a
route. An app could link what it added to a record it could not see, and learn from
the answer that the record exists. An app with `delete` on `completed_workouts` could
delete a workout and its heart-rate samples without `workout_streams`, and an app
could change or delete a record outside its data window. Laps with repeated or
missing labels that were changed in time and reordered in one edit kept their hidden
readings by position, so a reading could land on another lap.

This extends D404, whose memory of previews now finds a call by its inputs in any
order and covers `grade`. It extends D405, which checked each part's category but
not its level, checked an add's links only for a change, left a deletion to the
record's own category, and placed a lap by position when its times and label both
changed. It keeps D374: a change still keeps the parts the app cannot read. It keeps
D350: a write still moves a route into a position recording of its own. It changes
spec sections 12.4, 13.1, and 15.3, and the summary of what 3.3.0 adds.

Rejected alternatives:

- Keep the inputs in the order the app sent them. Rejected because the same call in
  another order then looks like a save with no preview, so it is not checked.
- Compare only `log`, as before. Rejected because `grade` also plans again from the
  record and takes no revision. A corrected result would give a grade the athlete
  never saw.
- Check only the category of each part, not its level. Rejected because a permission
  names a level, and the read filter already needs that level to show the part.
- Let an add link to any record ID. Rejected because the app could tie its data to a
  record it may not read, and the answer could tell it that a hidden record exists.
- Let an app delete any record in a category it may delete. Rejected because the
  deletion also takes parts in other categories, which the athlete did not give the
  app.
- Require `delete` on each part's category but not reading it. Rejected because the
  app would then take parts it cannot see, which a change does not allow either.
- Require `personal_notes` for free text in a deletion. Rejected because
  `personal_notes` is never offered to an app (D345), so no app could delete a meal,
  whose description is required free text.
- Answer a hidden record's change or deletion with `403 permission_denied`. Rejected
  because that tells the app the record exists, while a read of the same record says
  it is missing.
- Keep placing a lap by position when its times and label both changed. Rejected
  because a lap that also moved then gets another lap's hidden readings.
- Refuse every lap whose times changed unless a unique label matches. Rejected
  because an app could then not move the boundary between two laps with the same
  label, a normal correction.

## D410. A failed backup does not stop the others, the newest backup of each record stays, and a failed backup is in the audit log

`ath-host backup` goes on after one athlete's backup fails, and the cleanup keeps
the newest backup of each record on the host, so a record whose backup fails keeps
its last good backup until a backup works:

- The command backs up each athlete in turn. When one backup ends, the command
  writes it to the audit log and prints its line straight away. A failed backup
  prints `failed`, the athlete ID, and the message on standard error, and the next
  athlete goes on. After the last athlete, the cleanup always runs. The command then
  exits with status 1 if any backup failed, and says how many.
- The cleanup keeps the newest backup of each record on the host, even when it is
  older than `backup_retention_days`. A record on the host is one that is active or
  frozen and whose deletion is not open. For each backup it keeps past the setting,
  it prints `kept` and the file. Older backups of that record still go. When a later
  backup of the record works, that backup is the newest, and the kept file expires
  under the setting as before. So in practice the rule keeps a file past the setting
  only for a record whose backup failed, or that the run did not back up.
- The rule holds in every run, also in one that names an athlete with `--athlete`.
  Such a run still cleans the whole backups folder, and keeps every other record's
  newest backup. A deleted record is not on the host, so its backups go on time in
  every run. A copy whose deletion is not finished, a copy that is still arriving,
  and a record that moved away are not counted either, so their backups go on time
  too.
- A folder the cleanup cannot read, or a file or folder it cannot delete, does not
  stop it. It goes on with every other folder, and prints each `removed` and `kept`
  line. It then prints `not cleaned`, the path, and the reason on standard error for
  each one, and the command exits with status 1.
- A failed backup goes in the audit log as the operator command `backup-failed`.
  When the backup read the whole record before it failed, because the trial restore
  or the write of the file failed, the entry names every data category, as a backup
  that worked does. When it failed before it read the record, the entry names no
  category. `ath-host report-access` lists the athlete with `operator:backup-failed`
  either way.
- The command prints `skipped`, the athlete ID, and the reason for each copy it
  leaves out: a copy whose deletion is not finished, and a copy that is still
  arriving from another host. `ath-host migrate` prints the same line for a copy
  whose deletion is not finished. Named with `--athlete`, such a copy is refused by
  both commands with the reason, as D401 says they leave it out.
- With libSQL storage, the deletion reads the names of a record's photos from its
  server database with a plain query, and builds no working copy. A working copy
  refuses a database at an older SQL step, so before, the deletion of such a record
  could never finish, and `ath-host migrate --athlete` was the only way out. Now
  that command refuses the copy, and the deletion finishes without it.

The cleanup also touches only what a backup makes. It enters only real folders named
`ath_…`, follows no link, and deletes only regular files named exactly
`<time>-<12 lowercase hex>.zip`. It removes a folder only when it emptied it. A
half-written `….zip.partial` file goes when nothing has changed it for an hour,
whatever its time. A backup that fails to write, protect, or rename its file removes
the partial file at once. At the top of the backups folder, a copy of the directory
named `host-<time>.sqlite`, as the guide saves it, goes after the same number of
days.

The reasons. The loop stopped at the first failure. The backups made before it were
neither printed nor in the audit log, the athletes after it were not backed up, and
the cleanup never ran, so every other athlete's old backups stayed past the setting.
One broken record stopped the backups of a whole host. Once the other athletes go on
and the cleanup runs, a record that fails every night would lose its last good backup
after `backup_retention_days`, while it still exists and the athlete still uses it. A
backup is there for a record that breaks, so the last good one must stay while the
record is broken. A run with `--athlete` backs up one athlete and cleans the whole
folder, so the rule must hold for the athletes it did not back up too. Keeping the
newest backup of each record on the host does that, and in a full run it keeps a file
only for an athlete whose backup failed. The cleanup also stopped at the first folder
it could not read or file it could not delete. It then printed no `removed` line, not
even for the files it had deleted, and the folders after it were never cleaned.
Which folders came after it depended on the order the file system gave. A failed
backup that exported the record had read all of it, and the breach report must name
every read of a record (D391), so it goes in the audit log too.

The cleanup deleted any old file whose name began with a time, in every folder of
the backups folder. It deleted an unrelated `photos/20200101T000000Z-holiday.zip`,
entered linked folders, and removed empty folders it did not make. A partial file
holds a whole record, and the cleanup never deleted one, so it outlived the setting
and the athlete's deletion. The guide saves the directory copies in the backups
folder and says each run deletes the backups there that are older than the setting,
but the cleanup looked only inside subfolders, so they never went. They hold the
names, grants, and access logs of deleted accounts.

This changes spec section 15.4, where backups are kept for `backup_retention_days`:
the newest backup of each record on the host stays, so the last good backup of a
record whose backup fails stays until a backup works or the record is deleted. It extends D264, whose backups are checked by a trial restore, and
D382, whose backups expire under the setting. It extends D401: the commands now say
which copies they left out, and `ath-host migrate --athlete` refuses a copy whose
deletion is not finished, as `ath-host restore` does.

Rejected alternatives:

- Stop at the first failure, as before. Rejected because one broken record then stops
  every athlete's backup and the cleanup.
- Go on after a failure, but print and log the backups only at the end. Rejected
  because a crash later in the run would then lose the audit entries of files that
  were written.
- Expire every backup under the setting, also for an athlete whose backup failed.
  Rejected because a record that keeps failing would lose its last good backup while
  it still exists, which is when the backup is needed.
- Keep every backup of a failed athlete. Rejected because the setting would then mean
  nothing for that athlete, and the files are whole health records.
- Keep the newest backup only of each athlete whose backup failed in this run.
  Rejected because a run with `--athlete` backs up one athlete, so it deleted the last
  good backup of every other athlete whose backups still failed.
- With `--athlete`, clean only that athlete's folder and the directory copies.
  Rejected because a host whose operator runs only named backups would then never
  expire a deleted record's backups, and the athlete asked for them to go.
- Keep the newest backup in every `ath_…` folder, whether the record is on the host
  or not. Rejected because a deleted record's last backup would then never expire.
- Skip the cleanup when any backup failed. Rejected because every other athlete's
  expired backups, and deleted records' backups, would then stay.
- Stop the cleanup at the first folder it cannot clean, as before. Rejected because
  every folder after it then keeps its expired backups, and the files it already
  deleted are never printed.
- Skip a folder it cannot clean without failing. Rejected because a deleted record's
  backups could then stay past the setting with no sign to the operator.
- Leave a failed backup out of the audit log. Rejected because a backup that read the
  whole record before it failed is a read that the breach report must show.
- Log a failed backup that never read the record with every category. Rejected
  because the report would then claim a read that did not happen. The entry with no
  category still names the attempt.
- Delete a partial file only when it is older than the setting. Rejected because it
  is never a good backup and holds a whole record. The hour keeps a file that another
  backup is writing now.
- Tell operators to keep the directory copies in another folder. Rejected because the
  guide already put them in the backups folder and promised that each run deletes
  the old ones.
- Let `ath-host migrate --athlete` migrate a copy whose deletion is open, so that
  its deletion can finish. Rejected because the migration saves a restore copy and
  a package first, so it would fetch every photo and write a whole deleted record to
  disk.

## D411. A backup removes the copies of records it makes, and one backup at a time uses a data folder

`ath-host backup` leaves no copy of a record in its data folder when it ends:

- With libSQL storage, the backup takes the lock a serving host holds,
  `.ath-host.lock`, before it opens anything. When a host holds it, the backup
  refuses, and the message points to the guide's section on giving the backup a data
  folder of its own.
- With libSQL storage, the backup removes each record's working copy and attachment
  files after that record's backup, whether it worked or not. It removes every
  working copy and temporary file in the data folder when it starts, for what a
  backup that stopped partway left, and again before it ends, also after a failure.
  A command that ends with an error stops at once and runs no clean-up of its own,
  so the backup clears the folder before each such end.
- In both modes, the backup makes each record's package and its trial restore in a
  folder of their own in `staging/verify/`, and removes that folder after the
  record's backup, whether it worked or not. It never uses `staging/exports/`, where
  the host makes the exports that people download. Only a backup uses
  `staging/verify/`.
- With folder storage, the records in `athletes/` are the live data, so the backup
  never clears them and still runs while the host serves. It removes everything in
  `staging/verify/` when it starts and before it ends, and no other folder of the
  serving host.
- One backup at a time uses a data folder, in both modes. A backup holds
  `.ath-host-backup.lock` while it runs, and a second one refuses with "another
  ath-host backup is using this data folder". So a starting backup can remove what
  an earlier one left without removing the trial restore of one that runs now.
- A trial restore removes its folder whatever the result. Before, some errors
  returned without removing it.

The reason: with libSQL storage, the guide gives the backup its own data folder, and
the backup builds a full working copy of each record there. Only a serving host
cleared working copies, so the copies stayed after the backup ended. Deleting the
athlete's record on the host deletes only the serving host's own copies, so it never
reached them, and a deleted record stayed on disk in the backup's folder. With folder
storage, a crashed backup left a whole restored record in the serving host's
`staging/verify/` until the host restarted, and a deletion did not reach that either.
A backup that stopped during its export left the whole unpacked package in the
serving host's `staging/exports/`, which only a host start clears, so the backup now
makes its package in `staging/verify/` too.
A backup must not clear a folder that a running host uses, so it takes the host's
lock first in libSQL mode.

This extends D268, whose idle working copies are deleted after a set time and when
the host starts: a backup's own working copies are deleted when the backup ends and
when the next one starts. It extends D264, whose backups are checked by a trial
restore. It changes `docs/developers/host/back-up-and-restore.mdx`, where the advice
to give a libSQL backup its own data folder was a recommendation and nothing
checked it.

Rejected alternatives:

- Leave the working copies for a serving host to clear. Rejected because a backup's
  data folder has no serving host, so nothing ever cleared them.
- Remove the copies with a guard that runs when the command ends. Rejected because a
  command that ends with an error exits at once and runs no guard, which is when a
  copy is most likely left.
- Run a libSQL backup in the serving host's data folder and skip the clean-up.
  Rejected because the host's working copies and the backup's would then share one
  folder, and the backup's would stay.
- Clear the trial restores older than a day, with no lock. Rejected because a
  crashed backup's copy could then stay for a day and more after the next run, and
  the age is a guess. The lock lets the next backup remove all of them at once.
- Allow two backups on one data folder at a time. Rejected because each would then
  remove the other's trial restore, and both would clean up the same backups folder.
- Clear `athletes/` or other staging folders in folder mode. Rejected because they
  hold the live records and the serving host's requests.
- Make the backup's package in `staging/exports/` and clear exports older than a
  set age. Rejected because that folder holds the downloads of the serving host's
  requests, and the age is a guess, as above.

## D412. With no settings named, `ath-host` reads `/config/ath-host.json` if it is there

When a command gets neither `--config` nor `ATH_HOST_SETTINGS`, `ath-host` reads its
settings from `/config/ath-host.json` if that file is there:

- It writes `ath-host: reading settings from /config/ath-host.json` to standard error
  first, so the log shows which file it read.
- The file is read only when neither named place gives settings. With `--config`, or
  with `ATH_HOST_SETTINGS` set and not empty, the file is not read, even when it is
  there and not valid.
- Settings in both named places are still refused, as before.
- With no settings anywhere and no file, the command prints its usage and exits with
  status 2, as before. The usage now names the file. A file that is there but cannot
  be read, or is not valid, stops the command with an error that names the file.
- The rule holds on every machine, not only in the container. The image still starts
  with `serve`, and the guides still name the file with `--config` in their own
  commands.

The reason: images before 3.3.0 started with `serve --config /config/ath-host.json`.
The 3.3.0 image starts with `serve`, so that `ATH_HOST_SETTINGS` works on platforms
that cannot mount a file. A container set up for the old image mounts its settings in
`/config` and names no command. On the new image it printed the usage and stopped
with status 2, so an upgrade stopped the host. With the fallback, the old `docker run`
command works unchanged on the new image, and the environment-only setup works as
before. The project published no image before 3.3.0 (D385), so only images that
people built themselves are affected, but the upgrade must not stop them.

This changes the rule of Part B, step 9 in `build-history/v3.3.0/progress.md`, and
of `docs/developers/host/run-with-docker.mdx`: without `--config`, the settings came
only from `ATH_HOST_SETTINGS`. It extends spec section 15.4, "settings from
environment variables as well as the file", and D385, which ships the image.

Rejected alternatives:

- Only change the upgrade guide and the usage text, and say what to add to the old
  command. Rejected because a host that restarts on the new image stops until someone
  reads the guide, and its records cannot be reached meanwhile.
- Start the image with `serve --config /config/ath-host.json` again. Rejected because
  a platform that sets `ATH_HOST_SETTINGS` and mounts no file, such as Railway, would
  then be refused for settings in both places, or fail to read the file.
- Read the fallback file in the container only, through an environment variable the
  image sets. Rejected because it adds a second variable to explain, and the same
  file name in the same place serves an operator who runs the program by hand too.
- Read the fallback file even when `ATH_HOST_SETTINGS` is set, and refuse settings in
  both. Rejected because a container that once mounted a file and now uses the
  variable would stop, which is the fault this fixes.
- Read the fallback without saying so. Rejected because an operator who forgot which
  settings the host uses could not tell from the log.

## D413. The read counts stay after a deletion, under an ID that holds no name

The host keeps its access log rows, the daily counts of reads by coaches, apps, and
services, when a record or an account is deleted:

- When a coach, or anyone else who read other people's records, deletes their
  account, their access log rows stay with the records they read. Each row keeps
  the reader's principal ID, the app's client ID, the data category, the day, and
  the count. The host still deletes their principal row, with their name, and
  every other row the account deletion removed before.
- When an athlete deletes one copy of a record, or the whole account, the record's
  access log rows stay too. The rows of a deleted record are found by its athlete
  ID, which the deletion record keeps.
- `ath-host report-access` lists these reads as before. The owner of a deleted
  record shows as `deleted`. A coach whose account was deleted, and who has not
  signed in on the host's pages since, shows as `person:<principal ID> (account
  deleted)`. The host holds an account deletion record and no principal row for
  them.
- The athlete still sees a deleted coach's reads in the record's access log while
  the record stays. The account download lists the reads of each copy the athlete
  owns, and the reads of each record they deleted, marked `record_deleted`. A
  deletion record names the deleted record's athlete ID, so the host finds them.
- A principal ID is made from the sign-in provider's issuer and subject, never from
  a name or an email address (D260). It holds no name. A person who signs in again
  later gets the same ID, so their old rows are theirs again. The operator guide
  says so.

The reason: an account deletion removed the reader's access log rows, and a record
deletion removed the record's rows. Then the breach report for the same days no
longer showed that a coach had read an athlete's data. A breach found after the
deletion could not be reported in full. The athlete also lost, in their own access
log, the entries that said the coach had read their data. D391 keeps the audit log for
this reason, "who read which kinds of data in a window, for a breach notice, even
about a record that is gone", and the same reason holds for the access log. Its rows
hold no health values: IDs, a category name, a day, and a count. The account
deletion also deleted rows by the coach's `coach_id`, but reads are counted under
the principal ID, so that statement never matched a row and is removed.

This extends D391 from the audit log to the access log. It changes spec section
15.4, whose deletion bullet says that a deletion removes the record's directory rows
and keeps the audit log. It changes the comments of `delete_record_rows_in` and
`delete_account_rows_in`. It extends D402: the account download holds everything
the host keeps about the person, so it now also lists the kept reads of the records
they deleted.

Rejected alternatives:

- Delete a reader's rows with their account, as before. Rejected because the
  operator's breach report would then leave out reads that happened, and D391
  rejects this for the audit log.
- Keep a coach's rows, but delete the rows of a record the athlete deletes. Rejected
  because a breach notice can concern a record that is gone, as D391 says, and the
  rows hold no values.
- Replace the reader's principal ID with a new random ID when they delete their
  account. Rejected because the operator could then not tell that two rows were
  read by one person, and a person who signs in again would not find their own
  rows. The principal ID already holds no name.
- Keep the reader's name with their rows. Rejected because the account deletion
  removes everything that names the person, and the report needs only to tell
  readers apart.
- Leave a deleted reader as `person:<id>`, with nothing to say the account is gone.
  Rejected because the operator would then look for an account that is not there.
- Leave the reads of a deleted record out of the account download. Rejected
  because the host still keeps them, and D402 promises the person everything the
  host holds about them.
- Expire the rows after `backup_retention_days`. Rejected because the audit log has
  no such limit (D391), and a breach can be found later than the retention setting.

## D414. A deleted account comes back only through the host's own pages

After a person deletes their whole account, only a sign-in on the host's own pages,
such as the account page, makes their principal row again:

- A chat app's call to `/mcp`, a call of the host API, and a computer's link look the
  person up without making them. While the host holds an account deletion record
  for the person and no principal row, each is refused, and the host writes nothing
  to the directory for them.
- `/mcp` and the host API answer `403 permission_denied` with a message that says
  the account was deleted and names the account page. A host that runs no connector
  has no pages, so its message says to ask the operator. A computer is refused with
  code 4002, as D408 says.
- The repeat-request check of the host API (D261) also looks the person up without
  making them. It lets the request go on, and the route refuses it.
- The sign-in of the host's pages, which the account page and the approval page
  share, makes the person again. That is the person acting in a browser on the
  host. After it, chat apps, apps of the host API, and `ath mcp link` work again.
  Each chat app needs a new approval, and each computer a new `ath mcp link`.
- One SQL statement checks for the deletion record and makes the row. So an account
  deletion that finishes during a call is never undone by that call.

The reason: D408 refused a computer that wakes after an account deletion, because it
would make the person and its link again with no action of theirs. A chat app or an
app of the host API that still holds a token did the same: its next call made the
principal row again. The person then showed on the host again although they had
left it. The maintainer chose that a deleted person comes back only when they sign
in on the account page. An app's stored token is not the person's choice. A sign-in
on the host's pages is.

This changes D408's bullet "The principal row comes back when the person signs in to
the host again: on the account page, or through a chat app or an app of the host
API". It keeps D408's rule that a computer never makes the row, and its rejected
alternative "Refuse every sign-in of a deleted account, also on the account page".
It changes spec section 15.4, whose deletion bullet says a computer's hello is
refused "until the person signs in to the host again". It extends D260, which makes
a principal on first sight.

Rejected alternatives:

- Let any sign-in bring the person back, as before. Rejected because an app that
  still holds a token would make the person again with no action of theirs, which
  D408 rejects for a computer.
- Refuse every sign-in of a deleted account until the operator allows it. Rejected
  because the person must be able to come back by their own choice (D408).
- Answer the chat app with `401` and a sign-in challenge. Rejected because the chat
  app would sign in at the provider again and get the same refusal, in a loop. A
  `403` with a message tells the person what to do.
- On a host that runs no connector, let the host API make the person again, because
  it has no pages. Rejected because an app that still holds a token would again bring
  the person back by itself. An operator who turns the pages off can turn them on
  again.
- Check for the deletion record first, and make the row in a second statement.
  Rejected because an account deletion that finishes between the two would be undone.

## D415. A chat import that writes nothing says so, an app writes only inside its data window, and an `apply` save matches its preview

This extends D406 (the summary line of a chat save), D405 and D409 (what an app may
write), and D404 and D409 (a save and its preview). Coaches, services, and full
access are unchanged. On the computer, and for a chat app through a hosted
connector, chosen data has no data window, so the window rule below changes nothing
there today.

**A chat import that writes nothing (extends D406).**

- `ath import <package> --yes` writes nothing when the package holds a field or a
  record this version cannot read. It still prints its preview and the sentence
  "nothing written; every unknown field and unrepresentable record must be
  resolved", and exits 0, as 2.1.0 did. It now also reports its preview to the MCP
  connector. The preview says `write_confirmed: false`, so the chat's summary says
  "Nothing was saved", and the result names each unknown field and each record it
  could not read. The terminal output does not change.

**An app writes only inside its data window (extends D405 and D409).**

- **Adding a record.** The data window of the permission that lets the app `add` in
  the record's category must hold the record's day. So must the window of each
  part's category: a route needs a `location` window that holds the day too. The
  record's day is the one the read filter uses. A record that names no day of its
  own, such as an attachment, is about the day it is added. A record with no day at
  all, such as a source, is inside every window, as the read filter has it.
- **A derived record.** The read filter shows a derived record, such as a saved
  calculation, only when the app reads each input's category on the derived
  record's own day (D341). So an add of a derived record also needs its day inside
  the window of each input's category. A saved calculation is added under `add` on
  `training_load`, so that window must hold its day as well, though the read filter
  does not use it.
- **Changing a record.** A change that moves the record to another day needs that
  day inside the window of `change` on the record's category. Each part the change
  adds, changes, or removes needs the new day inside the window of `change` on that
  part's category as well. Each stored part must also read the same on the new day
  as on the old one, even when the app sends it back as it was shown. A part the
  app reads must stay readable, or the app could not read it back. A part hidden
  from the app must stay hidden, or the move would show it. A part the app reads on
  neither day, such as one in a category the app holds no permission on, does not
  stop the move. A derived record needs each input's category on its day after any
  change, so a change that adds an input, or moves the record, is refused when the
  app could not read the record back. A change on the same day is otherwise
  unchanged: the app could already see the record.
- A refused write changes nothing. The answer names the category, the days its
  window holds, and the day of the write, such as "this app may add
  completed_workouts only for days from 2026-11-21 on, so it cannot add this
  workout_session on 2026-11-20". On a host the answer is `403 permission_denied`.
  The data is the app's own, so the answer tells the app nothing about the record.
  A move that would show a hidden part names no part. It says only "this app cannot
  see all of this workout_session, so it cannot move it to 2026-11-16", as a change
  to a field with a hidden part already says that the app cannot see all of it
  (D374).

**An `apply` save matches its preview (extends D404 and D409).**

- `apply` is compared with its preview, as `log` and `grade` are. `ath apply --save
  --yes` runs the calculation again from the record as it is at the save, and its
  preview shows the result it would save. A chat save of `apply` therefore runs the
  preview again first, and saves only when that plan is the one shown. The plan
  leaves out the time the result is made. The result names each record it read
  with its revision, so a workout corrected after the preview gives another plan.
  This holds on the computer and on a linked computer, with the host's memory for
  each person as D404 describes. `apply` never runs on the copy on a host.

The reason: a chat import that wrote nothing said "Done", because the command
reported nothing and printed only text. The athlete would believe the package was
imported. An app could add a workout dated before its data window, and could move a
workout it could see to a day outside the window. It then wrote data on days the
athlete did not share with it, and could not read that data back. A move could also
take a route the app read out of the `location` window, or bring a route the app
could not read into it. With the second, an app could move each older workout into
the window, read its route, and move it back. An app could add a saved calculation
on a day outside its input's window, because only `training_load` was checked,
which the read filter does not use. D405 already
refuses a changed value the app could not read back, and D409 refuses a change or a
deletion of a record outside the window, but neither checked the day an add or a
change writes. A chat save of `apply` ran the calculation again, so a workout
corrected between the preview and the save gave a saved result the athlete never
saw, as a `grade` save did before D409.

This extends D406, whose rule "A command that writes reports what it wrote, so its
own preview never decides the line" now also covers a command that writes nothing:
`ath import` reports its preview when it cannot import the package. It extends D405,
which checked each part's category on an add but not the window of that category,
and D409, which limited a change or a deletion to a record inside the window but
let the change move the record out of it. It extends D341: the inputs' categories
that decide whether a derived record is shown now also limit the days an app writes
one. It extends D404 and D409, whose memory of
previews now covers `apply` too. D406's sentence "`ath apply --save --yes --json`
already writes and prints JSON, so it needs no change" still holds for the summary
line. It keeps D374: a change still keeps the parts the app cannot read. It changes
spec sections 12.3, 12.4, 13.1, and 15.3.

Rejected alternatives:

- Read the sentence "nothing written" in the connector to tell an import that wrote
  nothing. Rejected because D406 already rejects reading sentences written for
  people. The `write_confirmed` field is what scripts and the connector check.
- Make `ath import --yes` fail with status 1 when it cannot import a package.
  Rejected because 2.1.0 exits 0 here, the rebuild keeps 2.1.0's exit statuses
  (2.1.1 spec section 13.1), and scripts rely on that.
- Let an app add a record on any day, because the data is its own. Rejected because
  the athlete set the window to limit the days the app works with. A record outside
  it is data the app could not read back, which D405 refuses for a change.
- Check only the record's own category on an add. Rejected because a part in another
  category, such as a route, would then be written on a day outside that
  category's window.
- Check the window only on an add. Rejected because a change could then move a
  record out of the window, with the same result.
- Let a part sent back as it was shown move with the record. Rejected because a
  route the app read could then leave the `location` window, so the app could not
  read it back. A route hidden from the app could also enter the window, so the app
  would read a route the athlete did not share with it.
- Refuse a move whenever the app holds no `change` permission that covers each
  stored part on the new day. Rejected because a part the app holds no permission
  on at all would then stop every move, though the read filter hides that part on
  both days and the app does not write it.
- Refuse an app's add unless the read filter would show the new record to the same
  app. Rejected because an app may hold `add` without `read` on a category, and
  D405 lets it add what it cannot read back, such as free text. Every add of such
  an app would be refused. The check of each input's category covers what the
  read filter adds for a derived record.
- Check only `training_load` for a saved calculation. Rejected because the read
  filter shows a saved calculation under its inputs' categories alone, so an app
  could add one on a day it could not read back.
- Leave out the `training_load` window for a saved calculation, because the read
  filter does not use it. Rejected because `add` on `training_load` is the
  permission that lets the app add the calculation, and the athlete set its window
  to limit the days the app adds one, as for every other record.
- Check the window on every change, also on the same day. Rejected because the app
  can already see the record on that day. For a saved calculation that the app sees
  through its inputs, a `training_load` window that ends earlier would then refuse
  every change.
- Answer a write outside the window with `404 not_found`, as a hidden record gets.
  Rejected because the data is the app's own, so the answer reveals nothing, and the
  app needs the reason to tell the athlete.
- Leave `apply` out of the preview memory because it runs only on the computer.
  Rejected because a chat on the computer, or through a linked computer, can still
  save a result the athlete did not see.
- Compare an `apply` save with its preview in the command, with a new
  `--expect-result` option. Rejected because the connector already compares a plan
  for `log` and `grade` the same way, and a second way would add a command option
  for chat alone.

## D416. A link or a deletion from an AI app names the app

`ath link` and `ath delete` take `--agent <name>`, as `ath log`, `ath correct`, and
`ath predict` do. The MCP connector gives both commands the AI app's name, so a link
or a deletion made through it names the app:

- On the athlete's computer, the result's new revision names the app in
  `changed_by`, and the deletion names it in `deleted_by`. Each is
  `RecordActor::Agent`, with the app's name from the install, or the name the app
  gives, and its version when that is a version number.
- On a copy on the host, the host's own `link` and `delete` steps name the app the
  same way, from the same call.
- Neither tool offers `agent` as an input. The connector fills it in, as it does for
  `log`, `correct`, and `predict`.
- Without `--agent`, both commands name the athlete, as before. A link or a deletion
  typed in a terminal is still the athlete's.

Spec section 12.8 says a record saved through the connector names the AI app as its
agent. `log` and `correct` already did, on both homes, but `link` and `delete` named
the athlete. So the history credited the athlete with a change an app made, and the
computer and the host copy could not tell the two apart. A record's history is how
the athlete and a coach see who changed what, so it must name who did.

This carries out spec section 12.8 for `link` and `delete`. It replaces the note in
the step 3 entry of `progress.md`: "`link` and `delete` take no `--agent` option, so
the records they change name the athlete, as on the terminal." It follows change 8 in
`appendix/cli-changes.md`, which gave `ath predict` the same option, and is change 13
there. It keeps D377: every tool still runs its command, and the app's name reaches
the command as an option.

Rejected alternatives:

- Keep naming the athlete, as the step 3 notes describe. Rejected because spec
  section 12.8 says the app is named, and a history that credits the athlete with an
  app's change is wrong.
- Pass the app's name some other way than a command option, such as a setting the
  connector writes before the command runs. Rejected because D377 runs every tool
  through its command, and `--agent` is how `log`, `correct`, and `predict` already
  take the name. A second way would be one more path to keep the same.
- Let the app give the name as a tool input. Rejected because an app could then
  name another app, or no one. The name comes from the install, or from the app
  itself when it connects, as for every other saving tool.
- Name the athlete on the host copy, because the athlete approved the app. Rejected
  because an approval says what the app may do, not who made a change. The same
  change on the computer names the app, and both homes must keep the same history.

## D417. A records list says when more records exist, and `--newest` lists the most recently saved first

`ath records list` and its `records_list` tool now say when the list was cut off,
and can start from the most recently saved records:

- `ath records list --json` ends with a new field, `more`. It is `true` when more
  records match past `--limit`, and `false` when the list holds every match. It
  follows `records`, so `file` and `records` keep the places 2.1.0 gave them. The
  table that `ath records list` prints without `--json` is unchanged.
- A new flag, `--newest`, lists the most recently saved records first, in reverse
  creation order. The order is by when each record was added, not when it happened.
  One import saves all its records at the same time, so they follow their record IDs,
  in the order the import made them. After an import of older data, the most
  recently saved workout can be an old one. Without the flag, the list keeps the
  creation order 2.1.0 used, the first saved first. With `--newest`, `more` says that
  records saved earlier exist past the limit.
- The `records_list` tool returns the same result and gains the `newest` input. Its
  description says that the list is in the order the records were saved, the first
  saved first, or the most recently saved first when `newest` is true. It says that
  the order is when each record was added, not when it happened. It tells an app
  asked about workouts to give `type` as `workout_session`, because a list of every
  type can fill its limit with other records. Before the app names the latest
  workout, it is told to compare the workouts' `start_at` times, and to ask again
  with a larger `limit` while `more` is true. It says what `more` means. The words
  "use `limit` to ask for fewer" are gone from this tool, because the problem is a
  list that holds too few.
- With chosen data, the connector reads the list again from the record, with the
  command's inputs, after the command has checked them. It lists only the records the
  app may see, as the filter shows them, up to the limit. `more` is `true` only when
  the app may see another record past the limit. A record the app cannot see takes no
  room in the list and is never counted, so the list and `more` say nothing about
  hidden records. A hosted copy and a linked computer use the same filter, so they
  answer the same. Each record in that list is written with the numbers the command
  prints, so a whole number such as an average heart rate of 168 has no `.0`, as
  with full access. A typed client then reads the same kind of number at every
  access level.
- The workout view says "No workouts" only for an answer that holds no records and
  whose `more` is `false`. Any other answer without a workout says "No workouts in
  this answer". When `more` is `true`, the view adds a note: "The record holds more
  records than this answer shows."

The reason: the list returned the oldest records first, at most 100 by default, and
gave no sign of more. The tool returned the first 100 records of every type, and the
workout view picked out the workouts. When none were in that page, its heading said
"No workouts", even when the record held one. A chat usually asks about recent
records, and those were the ones cut off. With chosen data, the command listed the
first records of every kind and the filter removed the hidden ones afterwards. So
hidden records used up the limit. An app could get fewer records than it asked for,
or none, while records it may see existed past them, and nothing told it so.

`more` changes the `--json` output that the 2.1.0 golden test pins (D218). This is a
deliberate change, recorded in `build-history/v3.3.0/appendix/cli-changes.md`. The
golden test takes the field out before it compares, and `tests/lists_records.rs`
checks its value. `--newest` is a new option, recorded in the same list and in the
command inventory's changes.

This extends D377: the tool still returns the command's real result, and with chosen
data the list is read again so that it holds only what the app may see, as `stats`
already counts only what the app may see. It extends D340 and spec section 13.1: the
same core filter decides which records the list holds. It changes spec section 12.3,
which says that large lists are paged with the command's own `--limit`. No offset
existed, so the limit only cut a list off. It adds to spec section 12.9 what the
workout view says when an answer holds no workout.

Rejected alternatives:

- Put `more` only in the tool's result. Rejected because D377 says that the tool
  returns the command's real result. The terminal and the tool would then disagree,
  and a script that reads `--json` needs the same answer.
- Leave `more` out, and change only the heading and the description. Rejected
  because neither the app nor the view could tell a cut-off answer from a complete
  one. The view could then never say "No workouts" truthfully.
- Give a count of every matching record in place of `more`. Rejected because with
  chosen data the count must leave out hidden records, so every list would read the
  whole record. An app needs to know only whether to ask again.
- List the most recently saved records first by default. Rejected because it
  changes the order that 2.1.0 printed, and that scripts and the golden tests rely
  on.
- Order `--newest` by when each record happened. Rejected because each record type
  keeps its own time in its own field, such as `start_at` for a workout, and some
  types, such as a source or a goal, have no single time. That order would need a
  rule and an index for every type, and a list of every type would still mix times
  that mean different things. The time a record was saved is the one time every
  record has. The tool's description says what the order is, and tells an app to
  compare `start_at` to find the latest workout.
- Add `--offset` to page through the list. Rejected because reaching the most
  recently saved records would then need the total first, and a second call. With
  chosen data, an offset over every record would count hidden ones. `--newest`
  reaches the most recently saved records in one call. `--type`, and a larger
  `--limit` of up to 10,000, still reach the records saved earlier.
- Remove hidden records before the limit inside the command. Rejected because the
  command line does not know an app's access; the connector holds it (spec section
  13). The hosted copy already runs the connector's filter on the command's result.
- Read the tool's inputs in the view, through the MCP Apps tool-input message, to
  know whether the app asked for workouts. Rejected because spec section 12.9 says a
  view draws only the result, and not every app sends the inputs.

## D418. The terminal command an app gives runs as it is printed

When an app cannot show the form for a change that cannot be undone, the connector
gives the athlete a command to run in a terminal (D378). The connector builds that
command from the command's words, never from the text of a summary:

- It holds the command's name and inputs, then `--file` with the record's path when
  the record is on the athlete's computer, then the record ID. So it works from any
  folder.
- It leaves out what the connector adds for itself: `--json`, `--yes`, the typed ID,
  the list's code, and the app's name. The athlete makes this change.
- `--` comes only before an argument that starts with `-`. The IDs `erase` takes
  never do, and `migrate` and `repair` take none, so the printed command has no `--`.
- A hosted connector names no file on the computer (D384), so its command has no
  `--file`. The athlete runs it in the record's folder.

One quoting rule serves this command and the summary line of every tool call. A word
made only of letters, digits, and `_ - . / : = +` stays as it is, and on Windows a
backslash does too. Any other word goes in single quotes. A quote inside is written
`'\''` for the shell on macOS and Linux. For PowerShell on Windows, each character
PowerShell reads as a single quote is written twice: the straight quote `'` and the
typographic quotes `‘ ’ ‚ ‛`. The summary of a preview leaves out the connector's own
`--json` word from the list of words, so an input that holds the text ` --json` is
shown whole.

The printed command put `--file` after `--`, so `ath erase` read the path as a second
argument and stopped with "too many arguments". The athlete could not run the one
command the refusal gave. The command was made by removing " --json" from the
preview's summary and adding `--file` at the end. The summary of a preview was made
the same way, so an entry that held " --json" was shown without it. The summary also
put a word in single quotes without escaping a quote inside it, while the terminal
command used double quotes on Windows. PowerShell is the Windows terminal the docs
use. In its single quotes every character stays as it is, except the five characters
it reads as a single quote: the straight quote and the four typographic quotes
`‘ ’ ‚ ‛`. Each of these ends the quoted word unless it is doubled. A folder name such as
`Coach’s records` holds one, so a command that doubled only the straight quote would
still fail.

This carries out D378 and spec section 12.5, which say an app that cannot show forms
gets the exact terminal command. It adds to spec section 12.5 how that command is
written.

Rejected alternatives:

- Keep editing the summary's text, and only move `--file` before `--`. Rejected
  because an input that holds the same text would still be changed. The summary also
  shows a `--data` value as `<data>` and photos by their names, so it cannot always
  be run.
- Double quotes on Windows. Rejected because PowerShell reads `$` and the backtick
  inside double quotes, and a folder name may hold either.
- Always print `--` before the arguments, as the connector does when it runs a
  command. Rejected because these commands never need it, and PowerShell reads `--`
  as a token of its own language. Leaving it out keeps the command the same in each
  shell.
- Put every word in quotes. Rejected because the summary line is for reading, and
  quotes around every word make it harder to read.

## D419. The three host clients read the hosted connector and whether an app has used a record

The JavaScript, iPhone, and Android host clients read the optional fields that a
3.3.0 host adds to the replies they already model:

- The reply of `capabilities` gains an optional `connector`: the connector's `mcp`
  address, its `protected_resource` metadata address, the `links` address a linked
  computer keeps open, the `link_protocol` version, the `account` page, and an
  optional `computer_client_id`. JavaScript names the type `HostConnectorCapabilities`
  and keeps the wire names. Swift and Kotlin name it `ConnectorCapabilities`, with
  `protectedResource`, `linkProtocol`, and `computerClientID` in Swift or
  `computerClientId` in Kotlin.
- Each app on a record's list gains the optional `used` field in Swift and Kotlin.
  JavaScript has had it since D398.
- Every new field is optional. A reply from a host that runs no connector, or from a
  host older than 3.3.0, reads as before, with the field empty. No call changes, and
  no existing field changes. In Kotlin the new constructor parameters come last, with
  a default of `null`, so code that builds these classes still compiles.

Spec section 16 says `/v1/capabilities` names the connector so that a client can check
what a host supports. Without the field, an app had to read the raw reply to find the
account page or to see whether the host links computers. D398 gave `used` to
JavaScript only, and its progress entry said the phone libraries did not read it yet.
A release ships every program complete, so all three clients read the same replies.

The JavaScript test reads the capabilities of a real `ath-host` with a connector and of
one without. The Swift tests decode replies with and without each field, and both
phone libraries check `used` against a real host for an app approved ahead. The phone
tests run in the release check, because pull requests do not build the phone
libraries (`.github/workflows/validate.yml`).

This extends spec section 16 and D330, the phone host client, and it completes D398 for
the phone libraries. It replaces the line of the D398 progress entry that says the
iPhone and Android libraries do not read `used`.

Rejected alternatives:

- Add `connector` to JavaScript only, and note the gap for the phone libraries, as
  D398 did for `used`. Rejected because a phone app is the client most likely to show
  the account page, and leaving a piece for a later release goes against shipping each
  release complete.
- Leave the clients as they are, and let apps read the raw reply. Rejected because the
  clients exist so that apps do not parse the host's JSON themselves, and the
  libraries' other reply types are all modeled.
- Make `connector` required in the reply types. Rejected because a host without a
  connector, and every host before 3.3.0, leaves it out, so the reply would fail to
  decode.
- Add the Kotlin parameters with no default, in their natural place. Rejected because
  existing code that builds a `Capabilities` or a `ConnectedApp` would stop
  compiling, and the public API must only grow.

## D420. An ordinary save keeps the chat app's own prompt, and the guides say so

An ordinary save through the MCP connector works as D378 and spec section 12.4 say.
`ath` asks the app to show a preview with the read-only `preview` tool. The chat
app's own approval prompt, such as "Allow once" or "Always allow", confirms the save.
`ath` adds no prompt of its own, and a save with no preview shown in that process is
not checked against one. Nothing in the program changes.

The public guides now say this as it is:

- "Connect an AI app" says that `ath` asks the app to show a preview, and that the
  app asks for approval with its own prompt. It says that an app set to always allow
  can save without asking and without showing a preview.
- It says that a change that cannot be undone always asks the athlete to type the
  record ID or the database ID: in a form in the chat, or in a terminal when the app
  cannot show forms. A key or a sign-in uses a page in the browser, or a terminal
  when the app cannot open links.
- "Ways to add your data" says which commands ask: `ath log` asks to confirm, and
  `ath import` and `ath pull` write only when run again with `--yes`. It lists the
  three ways that save without a preview: pulls on a schedule, `ath pull --date`, and
  an AI app.
- "Pull new data" says that a pull the athlete runs starts with a preview, and that
  scheduled pulls and `ath pull --date` write without one.

The reason: the guides said that every way to add data shows a preview, and that
nothing changes until the athlete confirms. A chat app set to always allow, a
scheduled pull, and `ath pull --date` all save without a preview, so the athlete was
promised a step that did not happen. An athlete can only stay in control of what is
saved when the guides say exactly when they are asked. Whether a chat app keeps
asking is the athlete's choice in that app, as D378 says.

This keeps D378 and spec sections 12.4 and 12.5 as they are, and keeps the rule that
D404 repeats, that a save with no preview is not checked. It keeps D356: the athlete
approves scheduled pulls once, with `ath sync on`. It changes only the public guides.

Rejected alternatives:

- Make every save through the connector need a preview first, and refuse a save
  whose call was not previewed. Rejected for D378's reason: with the chat app's own
  prompt, it asks twice for each save. It would also override the athlete's own
  choice to let the app save without asking.
- Show `ath`'s own form before each save as well. Rejected in D378, because it asks
  twice for each save.
- Keep the guides' old wording. Rejected because it promised a confirmation that a
  chat app set to always allow, a scheduled pull, and `ath pull --date` never ask
  for.

## D421. A deletion ends the record's approvals and link first, the newest copy of the directory stays, and a host start leaves a running backup's files

A record deletion, the backup cleanup, and a host start follow these rules:

- When a deletion request deletes the record's chat app approvals, consents, and
  computer link, the host ends them before it deletes any part of the record. It
  marks the record's `computer_links` row unlinked with `unlinked_by` set to
  `deletion`, closes the live link with code 4001, and withdraws each chat app
  approval and consent of the database ID that is in force. Then come D401's steps:
  the photos, the database and the files on this machine, and the last directory
  transaction. That transaction deletes the withdrawn approvals and consents, keeps
  the deletion record, and marks the link again. Each part can run again. The
  request keeps the database ID, so the last step still finds these rows. A copy
  whose approvals and link stay for another copy of the same record changes none of
  them (D402).
- Sending the delete form again with only `record` finishes a copy's deletion that
  stopped. The host first looks for an unfinished deletion of a record only on a
  linked computer with that database ID, and then for the one unfinished copy
  deletion that names it. When two unfinished copy deletions name it, the host
  deletes nothing more and answers `400` "Choose a deletion to finish", which points
  to Finish deleting on the account page.
- With libSQL storage, a download or a backup fetches the photos that the working
  copy lacks without the record's lock, so reads and writes of the record go on
  meanwhile. It writes each photo into the working copy with the lock, and only
  while the record's deletion has not begun and its working copy is there.
- With libSQL storage, a backup brings the working copy, a whole copy of the record,
  up to date before it fetches the photos. When any later step fails, the
  `backup-failed` entry in the audit log names every data category, as for a backup
  that failed in its trial restore. Those steps are listing the photos in the copy,
  fetching a photo, making the package's folder, and reading the record into the
  package. When building the working copy fails, the entry names no category, as D410
  says for a backup that failed before it read the whole record.
- The cleanup after `ath-host backup` keeps the newest copy of the directory,
  `host-<time>.sqlite` at the top of the backups folder, even when it is older than
  `backup_retention_days`, and prints `kept` and the file. The older copies go after
  the setting, as before. A record's newest backup goes when the athlete deletes the
  record, but the newest directory copy goes only once a newer copy is saved. Until
  then it still holds the names, grants, and access logs of the people who deleted
  their accounts after it was made. So a `kept` line for a copy of the directory
  needs the operator to fix the directory's backup. The guide says that such a line
  means that the directory has not been backed up for longer than the setting. The
  guide and the operator duties page say that the kept copy still holds the entries
  of accounts deleted since it was made.
- A host that starts while a backup holds `.ath-host-backup.lock` leaves
  `staging/verify/`, where that backup makes and checks its packages. It clears the
  other staging folders as before. The backup removes its own folder when it ends,
  and the next backup removes what a crashed one left. To find out, the host tries to
  take the lock. When it gets the lock, it holds it until the staging folders are
  clear, and then lets it go. A backup that starts in that time refuses with "another
  ath-host backup is using this data folder", and the next run works. When the lock
  file is not there, no backup has used the data folder yet, and the host clears it
  without the lock, because the first backup creates the file.

This also records how D408 changed D402. D402 says: "A single copy with a linked
computer works as before: deleting the copy also removes the approvals and the
link." Since D408, deleting the last copy of a database ID deletes the approvals and
consents, and marks the computer link unlinked. The row stays, refused, until the
athlete chooses Allow again or deletes the account. D402 rejects "Keep the shared
rows until the account is deleted" because "deleting the last copy of a record must
remove its approvals and link". That still holds for the approvals and consents. For
the link, it is read as: deleting the last copy ends the link. Keeping the unlinked
row is D408's rule, not the alternative D402 rejected, because an unlinked row lets
nobody reach the record.

The reasons:

- The host unlinked and closed the computer link, and deleted the approvals, only
  after the photo step and the storage step. A deletion that stopped at either step,
  for example because the bucket did not answer, left the approval in force and the
  computer linked. The chat app then went on reading and saving the record on the
  athlete's computer, though the athlete had asked to delete its approvals. The page
  said that the host no longer lets anyone read or change the record, and the
  operator guide said that nobody can read, change, or restore what is left. The
  approvals and the link are not needed to find the record's files, because the
  request keeps the database ID.
- With only `record` in the form, the host looked only for unfinished deletions of
  records on a linked computer, so it missed the copy's own request. It then
  answered `404` "That record is not one of yours on this host", though D401 and
  the operation text of `POST /account/records/delete` say that sending the form
  again finishes the deletion.
- The host listed a record's photos with the lock, then fetched and wrote them
  without it. A deletion that ran in between deleted the working copy, and the
  photo that arrived after it made `working/<athlete id>/attachments/` again. The
  deletion had already removed the copy from the idle list, so only the next host
  start cleared that photo of a deleted record.
- A backup that failed after it built the working copy, for example because a photo
  could not be fetched or the package's folder could not be made, was logged as one
  that never read the record. But the host had already copied the whole record from
  the libSQL server into the working copy. D410 names every category when a backup read the record, so that
  the breach report shows every read (D391).
- The cleanup deleted each directory copy older than the setting, with no newest-copy
  rule. When the separate `sqlite3` command that saves the directory stopped
  working, every copy went once it was that old, and nothing warned the operator.
  The guide says that without the directory the host cannot tell who owns which
  record. D410 keeps the newest backup of each record for the same reason: a backup
  is there for when something breaks, so the last good one must stay.
- With folder storage, a backup runs while the host serves, and since D411 it does
  all its work in `staging/verify/`. A host start cleared that folder. So a host
  restart during a backup, as at an upgrade, made that athlete's backup fail and the
  command exit with status 1. D411 says that one backup per data folder keeps a
  running backup's trial restore safe, but the host start was not covered.
- D408 changed D402's sentence about a deleted copy's computer link without saying
  so, and D402 and D408 read as if they disagree.

This changes D401: a deletion whose request deletes the approvals and link ends them
first, before its three steps, and the delete form with only `record` finishes a
stopped copy deletion. It extends D402 and D408 as described above, and keeps D402's
rule that the approvals, consents, and link stay while another copy stays. It
extends D410: the newest directory copy stays past the setting until a newer one is
saved, and a backup that built the working copy and then failed names every
category. It
extends D411 and D268: a host start leaves the trial restores of a backup that holds
its lock. It changes spec section 15.4 (deletion and backups),
`docs/developers/host/duties-of-an-operator.mdx`, and
`docs/developers/host/back-up-and-restore.mdx`.

Rejected alternatives:

- Make chat calls skip a database ID that an unfinished deletion names. Rejected
  because every chat call would then read the open deletions, and the computer would
  stay linked and connected until the deletion finished.
- Delete the approvals and consents at the first step, instead of withdrawing them.
  Rejected because D401 deletes the record's directory rows in one transaction with
  its deletion record. Withdrawing stops every use at once, which is what a stopped
  deletion needs, and it is the same change as the account page's withdraw button.
- Keep the old order, and say on the page that chat apps can still reach the record
  until the deletion finishes. Rejected because the athlete asked to delete the
  approvals, and a bucket that does not answer can stay down for days.
- Answer the form with only `record` with a message that points to Finish deleting,
  in every case. Rejected because D401 and the operation text promise that sending
  the form again finishes the deletion, and older pages and clients send only
  `record`.
- Finish both unfinished copy deletions that name one database ID. Rejected because
  a database ID that two copies share names neither copy (D402).
- Hold the record's lock while the photos are fetched. Rejected because a slow
  bucket would then hold up every read and write of the record for the whole
  download.
- Fetch the photos into a staging folder and move them in with the lock. Rejected
  because the check with the lock is what keeps the file out, and a staging folder
  adds one more place where a photo of a deleted record can stay.
- Log a backup that failed after it built the working copy with no category, and
  say so. Rejected because the working copy is a read of the whole record, and D410
  rejects an entry that hides a read.
- Name every category when building the working copy fails. Rejected because the
  copy was not made, and D410 rejects an entry that claims a read of the whole
  record that did not happen.
- Make `ath-host backup` exit with status 1 when the newest directory copy is older
  than the setting, and still delete it. Rejected because the last good copy of the
  directory would still be deleted, and a working backup of every record would fail
  the command each night.
- Keep every directory copy. Rejected because each copy holds the names, grants, and
  access logs of the accounts deleted after it was made, which must go under the
  setting (D410). The newest copy is kept despite that, because without any copy the
  host cannot tell who owns which record. The `kept` line tells the operator to fix
  the directory's backup, and the copy goes once a newer one is saved.
- State in the guide that a host start during a folder backup makes the backup fail.
  Rejected because an operator restarts the host at every upgrade, and the athlete's
  backup would fail for a reason that has nothing to do with the record.
- Make the host wait at start until the backup ends. Rejected because a backup of
  many records takes a long time, and the host would not serve meanwhile.
- Clear the trial restores at start when they are older than a set age. Rejected
  for the reason D411 gives: the age is a guess, and the lock says exactly whether a
  backup runs.
- Test the lock, let it go, and then clear. Rejected because a backup that takes the
  lock between the test and the clear makes a trial restore that the host then
  removes.

## D422. The workout view says only that an answer holds no workouts

The workout view never says "No workouts" by itself. Its heading counts the
workouts in the answer, such as "1 workout". An answer without a workout says "No
workouts in this answer", whether or not it holds other records and whatever `more`
says. The note "The record holds more records than this answer shows." still follows
when `more` is `true`, and the note that names the other records the view does not
draw is unchanged.

The reason: the view is drawn beside every `records_list` call, and the result does
not say which type the app asked for. A list of goals from a record with workouts and
no goals is empty and complete, so the view said "No workouts" for a record that
holds workouts. The view cannot tell that answer from an empty list of workouts. Only
"No workouts in this answer" is true for both, and the chat's own text says what the
app asked for.

This changes D417's bullet "The workout view says "No workouts" only for an answer
that holds no records and whose `more` is `false`", and the matching bullet of spec
section 12.9. It keeps D417's `more` field and the note that uses it. It keeps D417's
rejection of reading the tool's inputs in the view.

Rejected alternatives:

- Add the type the list was filtered to, such as `"type": "goal"`, to the result, and
  say "No workouts" when no type was given or the type was `workout_session`.
  Rejected because it changes the `ath records list --json` output that the 2.1.0
  golden test pins a second time, for one heading in a view. D377 says the tool
  returns the command's real result, so the field could not go in the tool's result
  alone.
- Read the type from the text of the result, where the command's words are shown.
  Rejected because that text is written for people and apps to read, not for the view
  to parse, and spec section 12.9 says a view draws only the result.
- Keep "No workouts" for an empty, complete answer. Rejected because that heading is
  false for an empty list of another type, as above.

## D423. Only a good copy of the directory counts as the newest, a host start makes the backup lock file, and a libSQL backup that asked for rows read the record

The backup cleanup, a host start, and the audit entry of a failed libSQL backup
follow these rules:

- The cleanup after `ath-host backup` checks the copies of the directory,
  `host-<time>.sqlite` at the top of the backups folder, from the newest, until it
  finds a good one. A good copy starts with SQLite's header, passes SQLite's quick
  check (`PRAGMA quick_check`), and has the directory's tables `host_settings`,
  `principals`, and `athletes`. The cleanup opens each copy read-only and immutable,
  so it changes nothing and makes no file beside it, also for a copy whose header
  says it uses a WAL file (write-ahead log), as SQLite's `.backup` command saves a
  copy of the host's directory. A copy on a Windows network share,
  `\\server\share\…`, gets the address `file:////server/share/…`, with the server's
  name in the path, because SQLite as the host builds it refuses an address that
  names a server, `file://server/…`.
- The newest good copy stays past `backup_retention_days`, and the cleanup prints
  `kept` and the file, as D421 says for the newest copy. The older copies go after
  the setting, and the cleanup does not check them.
- A copy newer than the newest good one that is not good, such as the empty file that
  a failed `.backup` leaves, does not count. While it is within the setting, the
  cleanup leaves it, prints `not cleaned`, the path, and the reason on standard
  error, and the command exits with status 1. The reason says "The newest good copy
  stays" only when the cleanup found a good copy, and "The cleanup found no good
  copy" when it did not. Once it is older than the setting, it goes.
- A copy that the cleanup cannot open or read stays, whatever its age, and is named
  in the same way, because it may be a good copy. Every error from opening the copy
  counts as "cannot open", because opening reads no page that could show the file is
  not a database. An error from the checks after it counts as "not good" unless it
  says that the file could not be read.
- The command's closing line for a cleanup that left a folder or file names both
  cases: "the cleanup could not clean each folder or file named above, for the
  reason given. It cleaned the others".
- The guide's command opens the directory as `file:<data folder>/host.sqlite?mode=rw`,
  so SQLite opens it only if it is there. When it is missing, SQLite prints an error,
  exits with status 1, and makes no file in the data folder. The command saves the
  copy as `host-<time>.sqlite.partial`, and renames it
  to `host-<time>.sqlite` only when SQLite ends without an error. The cleanup deletes
  a `host-<time>.sqlite.partial` once nothing has changed it for an hour, as D410
  does for a `….zip.partial`. The guide's crontab has a line for the directory copy,
  before the backup's line, with each `%` written as `\%` and without `sudo`.
- The check shows only that a copy is a whole SQLite database with the directory's
  tables. It cannot tell whether the copy holds every entry, so the guide shows how
  to check a copy by hand, and says no more than the check shows. The check by hand
  counts the rows of `athletes` whose state is not `retired`, and compares that number
  with the lines that name an athlete in a backup run soon after the copy: the
  records backed up, and the `skipped` and `failed` lines.
- A host that starts opens `.ath-host-backup.lock` for reading and writing, creates
  it when it is not there, never empties it, and always tries to take the lock. When
  it gets the lock, it clears `staging/verify/` while it holds the lock, and then lets
  it go. When a backup holds the lock, or the file cannot be opened or locked for any
  other reason, the host leaves `staging/verify/`, and the next backup clears it
  (D411). The host clears the other staging folders in every case, as before.
- With libSQL storage, building a record's working copy first checks the server's
  revision and access epoch, and the database's SQL step. Those checks read no
  record data, so a backup that fails in them names no category in its
  `backup-failed` entry. Once the host asks the server for the replication log or
  for a table of the record, some rows may have arrived. So a failure from then on,
  in reading the log, replaying it, copying the tables, or writing the copy, names
  every data category, as for a backup that failed after it built the copy. That
  includes a rebuild after a log that could not bring the copy up to date, when the
  rebuild then fails in its check of the SQL step.

The reasons:

- The cleanup chose the newest copy of the directory by the time in its name only.
  When the guide's `sqlite3` command could not open the directory, for example after
  the data folder moved, it still left an empty `host-<time>.sqlite`, and exited with
  status 1. When the folder held no `host.sqlite`, SQLite made an empty one, saved a
  database with no tables, and exited with status 0. Either file became the newest
  copy. Once the last good copy was older than the setting, the cleanup deleted it,
  printed no `kept` line, and the command exited with status 0. So the last good copy
  went in the case D421 keeps it for, with no sign to the operator. The guide's
  rename stops a failed run from leaving a file named like a copy. But a crontab with
  an old line still makes bad copies, so the check must be in the cleanup too. A failed run of the new command leaves a
  `.partial` file every time, so those must expire too. A half-written copy can hold
  the names, grants, and access logs of deleted accounts.
- `?mode=rw` makes the case that exited with status 0 fail with an error. Cron mails
  the error, and the rename does not run. The host's own data folder gets no empty
  `host.sqlite` either. `mode=rw` opens the file for writing, as the command without it
  did, so it also works on a directory in WAL mode with no WAL file beside it.
- The cleanup's reason said "The newest good copy stays" before it knew whether a
  good copy was there, so it was false when every copy was bad. The closing line said
  the cleanup "could not read or delete" each named file, which is false for a copy it
  read and chose to leave.
- On Windows, the `url` crate writes a file on a network share with the server as
  the address's authority. The bundled SQLite is built without
  `SQLITE_ALLOW_URI_AUTHORITY`, so it refuses that address with a general error, and
  the cleanup counted every such copy as not good and deleted it after the setting.
  So the last good copy went. SQLite's own code gives `file:////server/path` as the
  form for such a file. The project has not run this on Windows; the rule that an
  open failure means "cannot open" keeps the copy if that form is wrong.
- A count of every row in `athletes` includes records that moved away, and a
  backup prints no line for those. So a good copy looked as if it held more
  records than the backup.
- Cron turns each unescaped `%` into a new line, and `sudo` fails in the `ath-host`
  user's own crontab. So the directory command, as the guide gave it, could not run
  on the schedule the guide described, and nothing warned, because a `kept` line
  needs a copy to exist.
- D421 let a host clear `staging/verify/` without the lock when the lock file was not
  there, because the first backup creates the file. But a folder backup can create
  and lock the file between the host's check and its clear. The host then removes
  that backup's trial restore, and that backup fails. The host also opened the file
  read-only, which no other lock site does. On a Linux NFS mount, `flock` works as a
  byte-range lock, and an exclusive lock on a file opened only for reading fails with
  an error that is not "would block". So the host cleared a running backup's files
  there. Leaving the folder whenever the host does not hold the lock is safe, because
  the next backup clears it (D411).
- D421 counted every failure while building the working copy as no read. But
  building the copy asks the server for each table of the record in turn, so a
  failure in a later table comes after the rows of the earlier tables arrived. The
  replication log holds record changes too. The audit entry then hid a read, which
  D410 rejects, and the breach report must show every read (D391). The host cannot
  always tell how many rows arrived before a failure, so it counts the failure as a
  read once it has asked for rows. The checks before that read no record data, so
  they stay a failure without a read, as D410 requires. A rebuild that follows the
  log has asked for rows already, so its checks count as a read there.

This changes D421 in three places. Its bullet on the newest copy of the directory
now keeps the newest good copy. Its rule "When the lock file is not there, no backup
has used the data folder yet, and the host clears it without the lock, because the
first backup creates the file" is replaced: the host creates the file, and never
clears `staging/verify/` without the lock. Its rule "When building the working copy
fails, the entry names no category" now holds only for the checks before the host
asks for rows. D421 rejected "Name every category when building the working copy
fails", because the copy was not made and the entry would claim a read that did not
happen. That reason still holds for the checks, which read no record data. It does
not hold once the host asked for rows, because a part of the record may have
arrived. D421 also rejected "Test the lock, let it go, and then clear"; this rule
closes the same gap for a lock file that was not there yet.

It extends D410: its rule for half-written backups now covers
`host-<time>.sqlite.partial`, and a failed backup's entry names every category once
the host asked for record rows. It keeps D411's rule that the next backup clears what
an earlier one left in `staging/verify/`. It changes spec section 15.4 (backups),
`docs/developers/host/back-up-and-restore.mdx`,
`docs/developers/host/duties-of-an-operator.mdx`, and
`docs/developers/host/store-records-in-a-folder.mdx`.

Rejected alternatives:

- Add `-readonly` to the guide's `sqlite3` command, so a missing `host.sqlite` fails.
  Rejected because a read-only connection cannot create the WAL file. After a clean
  stop of the host, SQLite removes the directory's WAL file, and the command then
  fails with "unable to open database file", so the directory is not backed up while
  the host is stopped.
- Check for the file with `test -f` before `sqlite3`. Rejected because the test
  fails without a message, and cron reports output, not the exit status, so nothing
  warns.
- Build every address with an empty authority by hand, without the `url` crate.
  Rejected because the crate already writes each other part of the address,
  including the characters SQLite needs written as `%HH`.
- Keep every copy that SQLite cannot open as "not good". Rejected because opening
  reads no page of the file, so the error says nothing about the copy, as the
  Windows network share shows.
- Check for SQLite's header only, and count every later error as "cannot read".
  Rejected because a damaged copy then stays forever, and it can hold the entries of
  deleted accounts.
- Check only the first 16 bytes of each copy for SQLite's header. Rejected because
  the run that finds no `host.sqlite` saves a whole SQLite database with no tables,
  which passes that check.
- Run SQLite's full check (`PRAGMA integrity_check`) on each copy. Rejected because
  the copies that cost the last good copy hold no directory at all, and the quick
  check with the table check finds them. The full check also compares every index
  with its table, which adds time on a large directory for no case the cleanup acts
  on. The guide shows the full check for an operator who checks a copy by hand.
- Fix only the guide's command, with no check in the cleanup. Rejected because
  crontabs that already use the old line keep making bad copies, and without
  `?mode=rw` the run that finds no `host.sqlite` exits with status 0, so the rename
  still happens.
- Delete a copy that is not good at once, whatever its age. Rejected because the
  operator needs to see what the failed command left, and the copy goes after the
  setting anyway.
- Keep each copy that is not good until the operator deletes it. Rejected because a
  damaged copy can still hold the entries of deleted accounts, which must go after
  the setting (D410).
- Treat a copy that the cleanup cannot read as not good, and delete it after the
  setting. Rejected because it may be the last good copy, for example one that
  another user owns.
- Leave a `host-<time>.sqlite.partial` for the operator to delete. Rejected because a
  failed run leaves one every time the schedule runs, and a half-written copy can
  hold the entries of deleted accounts.
- Keep D421's rule that a missing lock file means a clear without the lock. Rejected
  because a backup that starts in that gap loses its trial restore and fails.
- Open the lock file without creating it, and clear without the lock when it is not
  there. Rejected for the same reason: it keeps the gap D421 accepted.
- Clear `staging/verify/` when the lock fails for a reason other than "would block".
  Rejected because on a Linux NFS mount that reason can come while a backup runs.
- Count no failure while building the working copy as a read, as D421 said.
  Rejected because a failure in a later table comes after rows of the record
  arrived, and the audit entry would hide that read.
- Count a read only once the first record row has arrived. Rejected because the host
  would have to follow each query's progress inside the libSQL client, and a query
  that fails partway may have sent rows already. An entry that names a read for a
  failure after the host asked for rows, but before any arrived, is the smaller
  error, because the breach report must not miss a read.
- Count every failure while building the copy as a read, the checks too. Rejected
  because the revision check and the SQL step check read no record data, and D410
  rejects an entry that claims a read that did not happen. A record at an older SQL
  step would then be logged as read in every backup until it is migrated.

## D424. The delete form with only `record` takes what the account page lists first, every deletion's approvals and links end before any photos go, and a copy's refusals of migrate, repair, and erase say what works

The account page's deletions and the hosted connector's refusals on a copy follow
these rules:

- A delete form that names only `record`, a database ID, is matched in this order.
  First comes an unfinished deletion of a record only on a linked computer with that
  database ID. Second comes what the account page lists now: the one copy that stays
  with that database ID, or a record on a linked computer that the page lists. Two
  copies that stay with that ID name neither, and the answer stays `400` "Choose a
  copy". Third, only when the page lists nothing by that ID, comes the one unfinished
  copy deletion that names it. When two unfinished copy deletions name it, the host
  deletes nothing more and answers `400` "Choose a deletion to finish", as before.
- A copy deletion can keep the record's approvals and links, because another copy
  used them when it began (D402). When such a deletion finishes, the answer reads the
  host after the deletion. It says "Its approvals and links stay, because another copy
  of the same record is still on this host" only when a copy that is not being
  deleted still has that database ID. Otherwise it says that this deletion left the
  approvals and links as they were, and that the account page lists any that are
  left.
- An account deletion saves the request of every record first, as before. Then it
  ends the approvals, consents, and computer link of every record whose request
  deletes them, before it deletes any part of any record. Each is ended as D421 says
  for one record: the `computer_links` row is marked unlinked with `unlinked_by` set
  to `deletion`, the live link is closed with code 4001, and each approval and consent
  in force is withdrawn. A host that starts makes the same pass over the unfinished
  deletions of every person, before any deletion's photo step. It holds each person's
  deletion lock and reads that person's requests again, so a deletion that the page
  finished meanwhile is left alone. When ending them fails for one record, the host
  logs it and goes on, as D401 does when a record fails. That record's own deletion
  tries again, and it stops before any part of the record when it fails.
- Through a hosted connector, `migrate`, `repair`, and `erase` are refused on a copy
  on the host. Each refusal says what is true for a copy, which may have no record on
  any computer, and names the route that works:
  - `migrate`: the host opens a copy only when its database is at the SQL step this
    host uses, so the copy needs no update. The operator updates every copy with
    `ath-host migrate` when they upgrade the host. A record on the athlete's computer
    is a separate file, which the athlete updates there with `ath migrate`, or through
    `ath mcp link`.
  - `repair`: the host has no repair of its own. `check` on the copy shows whether it
    has a problem, and if it does, the athlete asks the operator. A repair on a
    computer changes only that file, because it saves no revision, so `ath host sync`
    does not send it. The athlete repairs the computer's file there with `ath repair`,
    or through `ath mcp link`.
  - `erase`: an erase reaches the copy from a computer whose record `ath host connect`
    keeps in step with it. The athlete runs `ath erase` there, then `ath host sync`.
    With that computer linked through `ath mcp link`, chat can erase there while the
    computer is on, and the next `ath host sync` erases the record on the host. A main
    app for the record can also erase it through the host API's erasure route.

  Every other tool that does not run on a copy keeps the refusal that names the
  command to run on the athlete's computer.

The reasons:

- D421 looked for the unfinished copy deletion before it read the account page. A
  copy whose deletion stopped while another copy stayed keeps the record's approvals
  and link, so its request does not hide the record's computer link from the page.
  Once the other copy's deletion had deleted the approvals and unlinked the computer,
  the athlete could choose Allow again, or a computer could link the record anew. The
  page then listed the record on the computer, with a form that names only `record`.
  Sending that form finished the old copy deletion instead, which changes none of the
  record's approvals or links. The computer stayed linked, the approvals stayed in
  force, and the answer said that another copy of the record was still on the host.
  The case D421 was written for still works. A stopped deletion of the only copy
  deletes the approvals and link, so it hides the link, the page lists nothing by
  that ID, and the third step finds the deletion.
- The answer to a finished copy deletion came from the request alone, which was set
  when the deletion began. A later deletion of the other copy deletes the approvals
  and unlinks the computer, so the answer then named a copy that was gone.
- An account deletion ended each record's approvals and link only when that record's
  turn came. The photo and storage steps of the earlier records went first. With
  libSQL storage, each earlier record can wait up to a minute for a bucket that does
  not answer, and a record with thousands of photos takes minutes. Meanwhile a later
  record on a linked computer, or a copy whose database ID a computer also links,
  stayed readable and writable through its link, though the athlete had asked to
  delete everything. At a host start, an account deletion that a crash cut off waited
  behind every other person's unfinished deletions. D421's reason, that a deletion
  that stops partway leaves nothing a chat app can reach through the host, holds for
  every record the athlete asked to delete, not only for the record whose turn it is.
- On a copy, the host refused all three tools with "needs the athlete's computer"
  and told the athlete to run the command on the computer. For a copy that is not
  true. The host opens a copy only at its own SQL step and refuses an older or a newer
  one, so a copy that a chat app reaches needs no migration, and only `ath-host
  migrate` changes a copy's step. A repair saves no revision, and the record's change
  log holds only revisions, deletions, and erasures, so `ath host sync` sends nothing
  for it. `ath-host` has no repair. An erasure does travel in a sync, as the host's
  sync tests show. Any app can make a copy with `POST /v1/athletes`, so a copy may
  have no record on any computer, and "run it on the computer" can name a file that
  does not exist.

This changes D421's second bullet, the order for the delete form with only `record`.
It extends D421's first bullet and D401: an account deletion and a host start end
the approvals and links of every record before any part of any record is deleted.
It keeps D401's rule that an account deletion goes on past a record that fails, and
D402's rule that the approvals, consents, and link stay while another copy stays. It
changes spec section 15.3, the list of commands that need the athlete's computer,
and spec section 15.4, the deletion bullet. It changes the operation texts of
`POST /account/records/delete` and `POST /account/delete`, and the hosted notes on
the generated tool pages for `erase`, `migrate`, and `repair`.

Rejected alternatives:

- Keep D421's order, and hide a record's computer link from the page while any
  unfinished copy deletion names its database ID. Rejected because a copy deletion
  that kept the approvals and link leaves the link working. The page would hide a
  record that a chat app can still reach, and the athlete could delete it only with
  the whole account.
- When a copy deletion that kept the approvals and links finishes, and no other copy
  stays, delete them then. Rejected because a computer that links the record again,
  and the approvals made since, belong to the record on that computer, which the
  athlete did not ask to delete.
- Answer the form with only `record` with "Choose a deletion to finish" whenever an
  unfinished copy deletion names the database ID. Rejected because the page's own
  form for a record on a linked computer names only `record`, so the athlete could
  not delete that record from the page.
- Keep the answer from the request, and change its words to say that the approvals
  and links may stay. Rejected because the host can read whether another copy stays,
  and an answer that hedges tells the athlete less.
- Stop an account deletion before any photo step when ending one record's approvals
  and link fails. Rejected because D401 rejects stopping an account deletion at the
  first record that fails. That record's own deletion tries again, and it stops
  before any part of that record.
- Make chat calls refuse every record of a person whose account deletion is
  unfinished. Rejected for the reason D421 gives for one record: every chat call
  would read the unfinished deletions, and the computer would stay linked and
  connected.
- At a host start, end the approvals and links from the list read once, without each
  person's deletion lock. Rejected because a deletion that the page finished
  meanwhile can be followed by Allow again, and the pass would then unlink a computer
  that the athlete had just allowed.
- Keep "needs the athlete's computer" for the three tools, and add the operator's
  route. Rejected because none of the three needs the computer for a copy, and a copy
  may have no record on any computer.
- Run the migration or the repair on the copy from the chat. Rejected because
  `ath-host migrate` needs the host stopped and moves every copy, which is the
  operator's choice. A repair makes a verified backup file beside the database and
  rewrites rows outside the host's write path, which with libSQL storage keeps the
  server and the working copy in step (D268).
- Run `erase` on the copy from the chat, as `delete` runs there. Rejected because
  the host erases a copy only through its own erasure, from the host API or from
  `ath host sync`. That erasure saves an erasure intent in the directory first. A
  host that starts finishes an erasure that stopped, and `ath-host restore` erases
  the record again after it restores an older backup (D264). A tool on the copy runs
  the command through the copy's write path, which saves no intent. So a restore
  from an older backup would bring back what the athlete erased. D343 is not the
  reason. It limits the host API's erasure to a main app, and a chat app with full
  access already reaches `erase` on a linked computer.

## D425. `ath mcp link` checks the password store first and says what a failed check may have changed, and a hosted terminal command says when to add `--file`

`ath mcp link` and the hosted connector's terminal command now say what happened and
what to do next:

- Before it signs in, `ath mcp link` checks that the computer has a password store
  that `ath` can use: Keychain through the `security` program on macOS, the Secret
  Service through `secret-tool` on Linux, and Credential Manager through PowerShell on
  Windows. When that program is missing, the command stops. It says that the link's
  sign-in cannot be kept, names what is missing and how to add it, such as "Install
  the secret service (secret-tool)", and says that nothing was changed. It gives no
  advice about gateway keys. A store whose program is there can still refuse one
  save. That failure comes after the host's check, and its message stays as D407
  says.
- A store's refusal ends with its own period. The two messages that quote it, the one
  after the host's check and the warning of a running link that could not save a new
  sign-in, leave that period out, so each sentence ends with one period.
- The check of `ath mcp link` can fail after the computer sent its hello: the host
  does not answer in time, or the connection ends before the host's answer. The
  command then does not say that nothing was changed. It says that the host may
  already count this computer as the one linked to this record, and may have
  disconnected another computer that held the link. It asks the athlete to run `ath
  mcp link` again. When the earlier link on this computer is of the same record, it
  adds that the earlier link may be refused until then. A failure before the hello
  is sent, such as a host that cannot be reached or a refused sign-in, and a host
  that closes the link with a code, still say that nothing was changed.
- Through a hosted connector, the refusal for an app that cannot show forms adds a
  sentence after the terminal command: "If the record's file is not named
  athlete.ath.sqlite, add --file with its path." The guide "Connect an AI app" says
  the same.

The reason: a computer with no password store went through the browser sign-in and
the host's check, and only then failed to save the sign-in. By then the host counted
that computer as the one linked to the record, and had closed another computer's
link. The message told the athlete to install `secret-tool` or to set
`AI_GATEWAY_API_KEY` or `OPENROUTER_API_KEY`. Those variables hold gateway keys, and
they cannot fix a link. Running `ath mcp link` again took the link once more and
failed the same way. A check before the sign-in stops before the host changes
anything. The message also read "... to a file.. The host ...", because the store's
refusal ends with a period and the message added another.

After the hello, the host writes the new identity into the record's row, and closes
another computer's live link, before it sends its welcome (D407). So a late welcome
or a dropped connection can leave the host changed, and the host then refuses the
earlier link on this computer with code 4003. "Nothing was changed" was false in
that case. The athlete was not told to run `ath mcp link` again, which D407 names as
the fix.

Without `--file`, `ath` looks only for `athlete.ath.sqlite` in the current folder.
`ath init --file` and `ath mcp link --file` accept any name that ends in
`.ath.sqlite`. In a folder whose record has another name, the printed command stopped
and suggested `ath init`, which makes a new, empty record.

This changes D418's last bullet, "A hosted connector names no file on the computer
(D384), so its command has no `--file`. The athlete runs it in the record's folder."
The athlete now runs it in the record's folder, and adds `--file` with the file's
path when the record's file has another name. It extends D407, which names a
connection that drops after the host saved the new identity as one way the earlier
link keeps its old identity: the command now says so when it happens. It changes
spec section 15.2, which says that nothing changes when the check fails, and spec
section 12.5, which says where to run a hosted terminal command.

D417 rejected leaving `more` out partly because the view could then never say "No
workouts" truthfully. Under D422 that reason no longer applies, and `more` stays for
D417's other reason, that the app and the view's note must tell a cut-off answer from
a complete one.

Rejected alternatives:

- Keep the order of the steps, and change only the message when the sign-in cannot
  be saved. Rejected because the host would still move the link to a computer that
  can never keep it, and close the other computer's link each time the athlete tries.
- Save a test secret in the store before the sign-in, to prove that it works.
  Rejected because it writes to the athlete's password store for no use, can ask
  the athlete to unlock it, and still does not prove that the next save works.
  Checking that the store's program is there catches a missing store, the case that
  always fails.
- Keep the sign-in in a file when the store is missing. Rejected because `ath` never
  writes a secret to a plain file when the store is missing (D75).
- Treat a check with no answer as refused, and say that nothing was changed.
  Rejected because the host may have changed the link, and the athlete would not
  know to run `ath mcp link` again.
- Say after every failed check that the host may have changed the link. Rejected
  because a failure before the hello, or a host that refuses with a close code,
  changes nothing, and the athlete should know that.
- Put `--file athlete.ath.sqlite` in the hosted terminal command. Rejected because the
  host does not know the file's name or its folder (D384), and a wrong name fails in
  the same way.
- Let `ath` use the only `*.ath.sqlite` file in the folder when no `--file` is given.
  Rejected because it changes how every command finds the record, and a folder can
  hold two records.

## D426. ath finishes quietly when the program reading its output stops early

When the reader of `ath`'s standard output stops reading and closes it, `ath` drops
the text nobody reads and finishes the command. It exits with the command's own status
and prints nothing about the closed output. `head -n 1` and `grep -q` close a pipe this
way once they have what they need. This holds for standard output whatever it is
connected to. A write to a file, or to a pipe or connection that `ath` opens itself,
still reports its error. `ath mcp serve`, `ath mcp link --run`, and the JavaScript
client's worker keep their own standard output and are not changed.

The reason: the reader chose to stop, and the command did its work. Before, `ath`
turned the closed pipe into the error "Broken pipe (os error 32)" and exit status 1.
A script with `set -o pipefail` then failed although the command had worked. The
release check's archive test failed this way on macOS. `ath repair --json | grep -q`
found the 110 damaged records, but `ath` exited with status 1, so the step said "the
repair preview did not find the 110 damaged records". Finishing the command, not
stopping at the first failed write, means a command that prints before it saves still
saves.

This adds a rule for the command line's standard output. It changes no command's
output, and no exit status of a command whose output is read to the end. The test of
the rule is `a_reader_that_stops_early_gets_no_error` in `tests/cli_executable.rs`.
It closes the pipe before `ath` starts, so `ath`'s first write fails every time. The
archive test meets the rule only when `grep` stops reading before `ath`'s last write.

Rejected alternatives:

- Keep the error and exit status 1. Rejected because the work was done, and a status
  that says it failed breaks scripts that stop reading early.
- Stop at once, as programs written in C do when the system ends them on a closed
  pipe (exit status 141 in a shell). Rejected because a command can print before it
  saves, so stopping at the first failed write could leave a save undone, and
  `set -o pipefail` scripts would still fail.
- Exit at once with status 0, as some search tools do. Rejected for the same reason:
  the save after the printing would not run.
- Change the archive test to read all of `ath`'s output first. Rejected as the only
  fix because athletes and agents pipe `ath` into `head` and `grep -q` too.

## D427. A chat app with full access erases on a copy on the host, through the host's own erasure

Through a hosted connector, `erase` runs on a copy of the record kept on the host:

- It takes a chat app the athlete approved with full access, and the record ID the
  athlete typed in the form the app shows (D378). The ID and the code of the list
  come only from the connector's form, never from the app's inputs. A call to the
  copy without them erases nothing, so the model can never confirm an erasure.
- The preview runs `ath erase --json` on the copy in the host's read path, as the
  other tools on a copy do. So the form names the same list and the same counts as on
  a computer (D403). The path of an attached file starts at the record's folder,
  because the host's own path never shows (D384).
- The save goes through the host's own erasure, which the host API's erasure route
  uses too. It lists what goes, and erases nothing when that list is not the one the
  athlete confirmed. It then notes an erasure intent in the directory for each record
  on the list, not only for the record named. The notes go in one transaction, with
  up to 400 in each statement, because a source record can have thousands of
  dependents, and on a libSQL directory each statement is a round trip while every
  other write on the host waits. It erases them in one write under the
  access epoch (D262), and erases nothing when the list changed meanwhile. Then it
  completes each note. A host that starts finishes an erasure that stopped, and
  `ath-host restore` erases each record again after it restores an older backup
  (D264).
- An erasure that stops takes back the note of each record that is still there, and
  completes the note of each record that is gone. When the host cannot read the
  record then, the notes stay unfinished, and the next start finishes them. This
  holds for the host API's erasure too, so a refused request, such as one with a
  revision that is not current, leaves no note.
- A chat app with chosen data, or read only, is refused, and the refusal starts "erase
  is for the record's owner, so only an app with full access can use it." It then
  says how to change the app's access, as before. Every owner tool that the access
  leaves out gets such a first sentence, and it names the access that lists the tool.
  Read only lists the owner tools that only read, such as `check`, so for those the
  sentence says "only an app with full access or read-only access can use it".
- A repeat of the same erase, from the same app with the same inputs within 10 to 20
  minutes, returns the first result and erases nothing (D389). The host answers it
  before any preview or form, because the preview of an erased record fails. The
  library's erasure keeps no receipt in the record, so the directory keeps the
  erase's result. Its receipt key holds the copy's athlete ID beside the app and the
  inputs, and a kept result answers only on the copy it names. Two copies of one
  person's record can hold the same record IDs, so the same inputs on another copy
  are another erasure, with its own form. The row names the copy's athlete ID, so
  deleting the copy deletes it. It holds the erased record IDs, which the notes hold
  too, and no values.
- The result has the shape `ath erase` reports on a computer: `erased_record_ids`,
  `erased_attachment_count`, and `database_revision`. A repeat adds
  `repeat.first_saved_at` and an empty `repeat.changed_since`, as the other repeats
  on a copy do.
- An erasure records no actor in the record. Each erased record leaves only a marker
  with its ID, the time, and the reason (D107). So D416's rule has no author to name.
  The audit log entry names the chat app by its client ID, with the action `change`,
  as for the other saves on a copy, and a repeat is logged as a read. Chat calls write
  no access log rows, as before.
- The record's change log carries an erasure entry for each record, as after the host
  API's erasure. So a computer whose record `ath host connect` keeps in step erases
  the record, and every record that depends on it, on its next `ath host sync`.
- An app that cannot show forms gets no terminal command for a copy, because no
  terminal reaches it. The refusal names what works: an app that can show forms, a
  main app through the host API, or `ath erase` on a computer kept in step, then
  `ath host sync`.

The reasons:

- A record can live only on the host, such as one a phone app made with
  `POST /v1/athletes`. Under D424, chat could not erase it at all. The athlete then
  needed a main app or a computer kept in step, and may have neither.
- D424 rejected running `erase` on the copy from the chat because a tool on the copy
  ran the command through the copy's write path, which saves no erasure intent, so a
  restore from an older backup would bring back what the athlete erased. The save now
  goes through the host's own erasure, which saves the intents first. That reason no
  longer holds.
- An erasure removes every record that depends on the one named (D107). A restore
  from an older backup brings back each record as that backup held it. A record that
  came to depend on the named one only after the backup, such as a report linked to
  the workout later, comes back without that link. Erasing the named record again
  then leaves it, with its data. Its own note erases it.
- The host API's erasure noted the erasure before it checked the revision, and kept
  the note when it refused. The next start then erased the record at whatever
  revision it had, though the answer had said nothing was erased. The chat path would
  have done the same with a list that changed. Taking back the notes of an erasure
  that erased nothing keeps the answer true.
- One function serves the host API's route and the connector, so the two cannot
  drift apart.

How it relates to D343: D343 limits the host API's erasure to a main app, the app
that holds the whole record. The connector's route needs a chat app the athlete
approved with full access, which reaches the whole record too. It also needs the
record ID typed in a form that the model cannot answer. A chat app with full access
already reaches `erase` on a linked computer (D424), so this gives no access a new
reach. A chat app is not a main app, and it still cannot use the host API's erasure
route.

This changes D424's `erase` bullet and its rejected alternative "Run `erase` on the
copy from the chat, as `delete` runs there". It keeps D424's rules for `migrate` and
`repair`. It extends D264: the host notes each record an erasure removes, and takes
back the notes of an erasure that erased nothing. It extends D389 to `erase` on a
copy, with the receipt in the directory. It extends D418 and spec section 12.5: an app
that cannot show forms gets the terminal command, except for an erase on a copy on a
host. It changes spec sections 12.5, 13.1, 15.3, and 15.4, and the hosted notes on the
generated tool pages for `erase` and the tools overview.

Rejected alternatives:

- Keep the refusal of D424. Rejected because a record only on the host could not be
  erased from chat, and the athlete may have no main app and no computer kept in step.
- Run `ath erase` on the copy through the copy's write path, as `delete` runs there.
  Rejected for D424's reason: it saves no erasure intent, so a restore would bring
  back what the athlete erased.
- Note only the record named, as the host API's erasure did. Rejected because a
  restore from an older backup could bring back a record that came to depend on the
  named one after that backup.
- Show that erasing the named record again erases the same list. Rejected because it
  does not hold: the backup can hold a dependent without its link to the named record.
- Keep the receipt in the record, as the other saves on a copy do. Rejected because
  the library's erasure runs its own transaction and takes no receipt. Adding one
  changes the erasure of every caller, on a computer, in a sync, and through the host
  API. The directory already keeps the host's own receipts and the erasure notes.
- Find the repeat only in the save, after the preview. Rejected because the preview of
  an erased record fails with "Record was already erased", so a retry after a lost
  reply would get an error, not the first result.
- Print a terminal command for an app that cannot show forms. Rejected because no
  terminal reaches the copy on the host. A command without `--file` would run on
  whatever record is in the athlete's folder, which may not be this one.
- Key the erase's receipt only by the app and the inputs, as the other saves on a
  copy do. Rejected because their receipts sit inside the record, so they match only
  there. This one sits in the directory, so the same inputs on another copy would get
  the first copy's result, which says the records are gone, and erase nothing.
- Say "only an app with full access" for every owner tool that the access leaves
  out. Rejected because read only lists the owner tools that only read, such as
  `check`. Naming only full access would point the athlete to more access than the
  tool needs.
- Note each record in its own statement. Rejected because on a libSQL directory each
  statement is a round trip while the directory's write lock is held, so an erasure
  with thousands of dependents would make every other write on the host wait.
- Let a chat app with chosen data erase a record it can see. Rejected because an
  erasure removes every record that depends on it, including kinds of data the app
  may not see, and erasing is an owner action (spec section 13.1).
- Leave the notes of an erasure that stopped. Rejected because the next start would
  then erase records the athlete was told stayed, at whatever revision they had then.

## D428. An erasure on the host erases only what the athlete confirmed, answers what it did, and removes each file it lists

An erasure on a host, through the host API, through `erase` on a copy (D427), or
through `ath host sync`, follows these rules:

- **A move stops it.** The host's erasure reads the record's state again after it
  reads the access epoch, and refuses unless the record is active. A save on a copy
  does the same. `move/freeze` raises the access epoch right after it marks the record
  frozen. So an erasure whose form waited while the owner's main app froze the record
  erases nothing. Every write reads the epoch before the record's state. A staged
  write's commit now does too, and writes under that epoch. So a write that began
  before the freeze saves before the final package is made, or it saves nothing, and
  the final package stays the one the move checks.
- **Its notes hold the list.** Each erasure note names its erasure, with an ID the notes
  of one erasure share. It names the record's revision on the list the athlete
  confirmed, and for an attachment, the stored name of its file. `erased_at` says when
  the host saw the record gone. These are new columns in directory step 3, which 3.3.0
  adds and has not released. A statement writes up to 200 notes, because each note now
  has four values of its own.
- **An erasure that erased nothing takes back its notes at once.** This covers an access
  epoch that changed, a list that changed, a revision that is not current, and a record
  that was busy for more than 5 minutes. The host does not read the record again for
  these. With libSQL storage, a changed epoch and a commit conflict stop the write
  before the server saves any row. So they are certain refusals too, and they get the
  answer that folder storage gives.
- **When the records are gone, the answer says so.** That holds when a file could not be
  removed, and when the host could not tell at first and then read the record. On a
  copy the answer is the result `ath erase` reports, with status 0. When a file is not
  removed yet, the summary says how many, and that the host tries again when it next
  starts. The receipt is kept, so a retry gets the first result, and the audit log
  records a change. The library's sentence about the next `ath` command is not shown,
  because no `ath` command runs on a copy on a host.
- **Each listed file goes by its stored name.** With libSQL storage, the host deletes
  each listed file from the bucket, whatever the working copy holds. The result counts
  the files deleted there. With folder storage, the host also finishes the removals
  that the library noted in the record. A file that the library could not remove, and
  that the host's second try removed, counts as removed. A note whose file stays is
  marked erased and stays unfinished. A host that starts removes the file and completes
  the note. A saved write whose bucket delete fails is no longer a failed write: the
  failure is logged.
- **An erasure that `ath host sync` brings works the same way.** Before the merge, the
  host notes each record it erases: the record that each erasure marker names, and
  every record that depends on it on the host. Each note has the stored name of its
  file. After the merge, the host removes each file by that name, from the bucket too,
  and completes the notes as above. A noted record that the merge left gets its note
  taken back. The merge's answer does not change. A file that stays is logged, and a
  host that starts removes it. Only a chat app that erased on a copy tells the athlete
  that a file is not removed yet.
- **When the host cannot tell.** The host may not know whether the write erased the
  records, such as when a commit's reply is lost. Then it reads the record. When every
  listed record is gone, the erasure is done. When some are still there, it takes back
  their notes. When it cannot read the record either, the notes stay. The answer says
  that the host could not tell, which records it erases once it can read the record
  and which stay, as the next rule says, and to try again later. The host tries again
  every 30 seconds for 10 minutes, and then at its next start.
- **A note never erases more than the athlete confirmed.** This holds at a start, in a
  retry, and in a restore. A note of an erasure the host could not tell whether it made
  erases its record only when that record, and every record that depends on it now,
  is on the confirmed list at the confirmed revision. So a record stays when its
  revision changed, or when a new record depends on it. Each noted record that it
  depends on stays too, because erasing a record erases every record that depends on
  it. The confirmed records that depend on it are erased, unless they changed or
  gained a dependent themselves. The note of each record that stays is taken back, and
  the log says how many records stayed. The athlete can erase what stayed again, with
  a form that shows the new list.
- **A restore covers older revisions.** A restore puts back a backup made before the
  erasure, so a noted record may be at an older revision there. The restore erases it
  at the confirmed revision or an older one. Every record that depends on it in the
  backup must still be a noted record. A newer revision still keeps the record. A start
  and a retry keep the exact revision.
- **A note whose record the host saw gone is applied again at any revision,** as D264
  does after a restore. So the operator's step after a provider restore, which marks
  notes unfinished, still erases each record again. A note with no erasure ID, written
  before 3.3.0 or by `ath host sync`, is applied as before. A note of a sync now names
  the stored name of its file, so the host removes that file too.
- **A start leaves a young erasure of another process alone.** With libSQL storage,
  several host processes can run at once. A host that starts leaves an unfinished
  erasure alone while its newest note is less than 30 minutes old, because another
  process may still be making it. It finishes that erasure once the 30 minutes have
  passed. The host's erasure never makes its write more than 5 minutes after its
  notes. With folder storage one process owns the data folder, so a start finishes
  every note.
- **A refusal is true for where the record is.** Through a hosted connector, some tools
  run with no access there. Each gets the refusal that is true there, before the access
  refusal. These are a tool that needs a secret or a sign-in, and a tool that does not
  run on a copy on the host, such as `pull`. So the athlete is never told to approve the
  app again with full access for a tool that full access cannot use there.
- **A result on a copy never shows the host's own folder.** That includes a refusal
  from the library's erasure, whose words can name the copy's file. D427 cited D384 for
  this rule, but D384 does not hold it. The rule came with the hosted connector's code,
  with no decision and no sentence in the spec. It is stated here, and in spec section
  15.3.
- **The refusal for an app without forms names full access.** It says to erase from a
  chat app that can show forms and that the athlete approved with full access. It
  explains a main app as an app that gets the whole record.

The reasons:

- On MCP 2025-11-25, a form waits up to 10 minutes inside one call. The connector found
  the copy's state before the form. A freeze needs only the owner's main app, and it
  raised no epoch. So an erasure could run on a frozen record. The destination then kept
  erased records, or the move failed after the source retired.
- With libSQL storage, the working copy holds no photo until an export asks for one. The
  write deleted bucket objects only for the files that left the working copy. So an
  erased photo stayed in the bucket for good, even after the whole copy was deleted,
  and the result counted 0 files where the form said 1.
- An erasure that removed the records and then could not remove a file answered status
  1, kept no receipt, and logged a read. The records were gone. The chat, the audit
  log, and a retry all said otherwise.
- A note kept only the record ID. A start erased the record at whatever revision it had
  then, with every record that depended on it by then. So a record linked to the
  workout after the athlete confirmed was erased too. D403 says the typed ID holds only
  for the list shown, at the revisions shown.
- A start finished every unfinished note. With libSQL storage, another process could be
  between its notes and its write. It then answered that nothing was erased while the
  starting host erased it all.
- A chat app with chosen data that called `pull` on a copy was told that full access can
  use it. With full access it was then refused, because `pull` does not run on a copy.
- The host's paths name its data folder and the athlete IDs of the copies on it. An app
  has no use for them.
- With libSQL storage, a sync merge erased in the working copy, which holds no photo.
  Its notes had no stored name. So an erased photo stayed in the bucket for good, and
  the page about the bucket said otherwise.
- A restore required the exact revision the athlete confirmed. A backup is older than
  the erasure, so a record that the erasure may in fact have removed came back, and
  its note was taken back. D264 says a restore erases each record again.
- With libSQL storage, a changed epoch answered as a failure of the host. The host then
  read the record again. When that read failed, the notes stayed, and a later retry
  erased the records. Yet nothing had been written, and the athlete had been told to
  try again.
- A staged write's commit carried no epoch. A commit that passed its state check just
  before a freeze could save after the final package, and the destination would lack
  it.
- A file that the host's second try removed was not counted, so the result could say 0
  files where the form said 1 and the file was gone.
- The athlete can choose what to do with a record that came to depend on an erased one
  later. Erasing it takes that choice away. Leaving every confirmed record leaves what
  the athlete asked to erase, when most of it can go without touching anything new.
  This rule keeps the athlete in control and stores no health data: the notes hold IDs,
  revisions, and file names made from record IDs.

This changes D427: its erasure rules, the 400 notes in each statement, and its citation
of D384 for the host's own path. It extends D264: a note holds the confirmed list, a
start finishes only that list, a restore covers older revisions of it, and the note of
a synced erasure names its file. It extends D267 and D262: the freeze raises the access
epoch, and a staged write's commit writes under it. It keeps D403 for an erasure the
host finishes later. It changes spec sections 13.1, 15.3, 15.4, and 16.

Rejected alternatives:

- Erase a noted record at whatever revision it has at the next start, as D264 did.
  Rejected because it erases records and revisions the athlete never saw (D403).
- Erase the whole noted list, with the records that came to depend on it later.
  Rejected because it erases what the athlete did not confirm.
- Take back every note of an erasure whose list changed, the confirmed records too.
  Rejected because it leaves confirmed records that can go without touching anything
  new.
- Refuse every write to a record while its erasure notes are unfinished. Rejected
  because every write path of the host would need the directory's check. With libSQL
  storage, other host processes write too. The retry and the rule above keep the gap
  short, and never erase more than the athlete confirmed.
- Keep a heartbeat of each running host process in the directory, so a start finishes
  only the notes of a process that stopped. Rejected because it needs a new table and a
  task in every process. A time limit on the erasure's write and a wait on its notes
  give the same result with what the notes already hold.
- Answer an erasure whose file stays as stopped, with status 1, in the library's
  words. Rejected because the records are gone, and the audit log and a retry would
  say otherwise.
- Keep the library's sentence about the next `ath` command. Rejected because no `ath`
  command runs on a copy on a host.
- Check the record's state only when the connector finds the copy. Rejected because a
  form can wait 10 minutes inside the call.
- Check the state in the connector only. Rejected because the host API's route shares
  the erasure. Without the epoch raise, a short gap stays between the check and the
  write.
- Count the erased files from the working copy. Rejected because a working copy holds
  no photo until an export asks for one.
- For a sync, note only the records that the computer's markers name. Rejected because
  the host can hold a photo that depends on an erased record and that the computer
  never had. The merge erases it too, and its file needs a name.
- Find the files a write removes from the rows its changeset deletes. Rejected because
  a deleted row in a changeset holds only its key, so the stored name is gone by then.
- In a restore, keep the exact revision. Rejected because a record that the erasure
  may have removed then comes back and is never erased again.
- In a restore, erase a noted record at any revision. Rejected because a newer revision
  is one the athlete never saw.
- Leave the staged write's commit as it was and narrow the move page's sentence.
  Rejected because a commit could then save after the final package, and the
  destination would not have it.
- Keep a changed epoch with libSQL storage as a failure of the host. Rejected because
  the host then reads the record again, and a failed read leaves notes that a retry
  erases later, though nothing was written.
- Keep each erasure's list in a table of its own. Rejected because each note already
  names one record. Columns keep the list in the same rows, which go with the copy's
  other rows when the copy is deleted.
- Keep the access refusal first for a tool that does not run where the record is.
  Rejected because it sends the athlete to approve the app again for nothing.
