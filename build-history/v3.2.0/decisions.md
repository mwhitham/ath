# v3.2.0 decisions

Decisions continue after D336 in [v3.1.0](../v3.1.0/decisions.md). D272–D289 were
proposed for the Open Wearables pull plan and were never adopted. They stay unused
(D338). The plan is [spec.md](spec.md).

## D337. Version 3.2.0 and migration step 10

This release is 3.2.0. Under
[D290](../v3.0.0/decisions.md#d290-version-300-under-a-clearer-version-rule) it is a
minor release. It adds data categories, permissions, host tables, protocol operations,
commands, and a crate. Every 3.1.0 record, package, and database stays valid.
`workout_session.route` is not refused (D350).

Migration step 10 sets `athleticstandard_version` to 3.2.0 and moves stored routes into
position recordings (D350). A 3.1.0 program refuses a step-10 database, because its SQL
step is newer, and asks for an update. A 3.2.0 package declares 3.2.0. `ath import` in
3.2.0 restores every package version 3.1.0 restores.

The task that started this plan asked for decisions from D335. 3.1.0 used D335 for
calendar-day bounds and D336 for the meaning of `training_impact`, so this plan starts
at D337.

Rejected alternatives:

- 4.0.0, with new writes refusing `route`. Rejected because nothing in this plan needs
  a refusal. Moving a route on write keeps one shape without breaking an older writer.
- 3.1.1. Rejected because D290 keeps a patch for fixes, and this release adds record
  parts and commands.

## D338. Direct provider connections replace the Open Wearables pull plan

`ath` reads each provider's own API with the athlete's own credentials (D352). It does
not pull from an Open Wearables server. The 3.1.0 plan said the Open Wearables pull
plan would follow as 3.2.0 with migration step 10 and keep D272–D289 (D334). That plan
is replaced. D272–D289 stay unadopted, and their numbers are never reused. The draft
that proposed them is kept unchanged in
[appendix/draft-2.2.0/](appendix/draft-2.2.0/spec.md) (D224). This replaces the part of
D334 that named the next plan; the rest of D334 stands.

The pull plan needed a server that the athlete runs, which holds every provider login
in one place. Reading each provider directly needs no extra server, and the same
provider code serves `ath`, the phone library, and a sync service. Open Wearables files
keep importing through the shipped mapping file.

Rejected alternatives:

- Build the pull plan as written. Rejected because it adds a server between the
  athlete and every provider, and that server holds every login.
- Renumber the draft's decisions into this plan. Rejected because cited numbers must
  keep one meaning (D224).

## D339. Data categories replace the seven coach permissions

A permission now answers five questions: who (one named person, an app, or a service;
no teams), what (a data category), how much detail (`status`, `summary`, or `detail`,
each including the ones before it), what they may do (`read`, `add`, `change`,
`delete`), and when (a data window and an end date). The categories and their default
levels are in spec section 4.3. Each category has a sharing level for coaches:
Allowed, Optional, Restricted, or Private. `account_identity` is never shared. The
owner always sees the whole record. This replaces D315's seven permissions, which
extended D262.

Coaches, apps, and services need different and narrower access than one fixed list of
seven gives. Medical, sexual, and reproductive data needs a stronger default than "no
route reads it". A category says what the data is, so the same permission means the
same thing whichever route reads it.

Existing grants convert automatically, as spec section 4.9 lists, with an all-history
window and no end date, so each keeps the same reach. Free text, which reached coaches
through workout details, now needs `personal_notes`.

A new coach's permissions can start as a copy of another coach's grant. The athlete
confirms the copy as a new offer.

Rejected alternatives:

- Add more fixed permissions. Rejected because every new kind of data would need a new
  permission and a new route.
- Teams of coaches. Rejected because a permission names one person, so the athlete
  always knows who sees what.
- Classify by record type alone. Rejected because one workout holds location, free
  text, and readings, which need different permissions (D340).

## D340. One filter in the core, classified by record type, field, and name

`core/src/access/` holds the category list, the classification table, and the filter.
Every place data leaves the record calls it: host reads for coaches, apps, and
services; shared copies (D362); and the protocol's `access.filter`. It has no file,
database, or network access (D312), so the host, `ath`, and the phone library run the
same code.

The table classifies each part of a record by its record type, its field, and, where a
field holds names, by the name:

- a provider summary by `summary_type`, and a provider score by `metric`;
- a source-reported summary by its `name`;
- a point measurement, measurement sample, or device recording by its quantity, and a
  recording also by whether it belongs to a workout;
- an athlete report by `report_type`;
- a `supplied_fields` key and an extension key by the key.

Anything the table does not name is unclassified and never shared. That covers an
unmapped `supplied_fields` key, a new summary or score name, an extension key, and a
list value added later. A test fails when a value of a closed list that the table reads
has no class, and when a field of any record type has no class. A filtered record can
lack a field the full record requires, because the part was left out. The filtered
shapes say so.

A link to a record the recipient cannot see is left out. A measured record's
`source_id` stays, because every measured record names one and a random ID alone says
nothing.

Named time zones (`source_time_zone` and the profile's `default_time_zone`) are
`location`, because a zone name says where someone was. UTC offsets stay with their
record, because every local time needs one. No record type holds a stage-by-stage sleep
timeline yet, so `sleep_timeline` is empty until one does.

Rejected alternatives:

- A filter in each route handler, as 3.0.0 had. Rejected because the seven gaps in
  spec section 4.11 came from exactly that.
- Treat unknown names as their record's category. Rejected because an unmapped name
  can hold anything, including location or medical data.

## D341. Derived records take the most sensitive category of their inputs

A record built from other records belongs to its own category and to the category of
every record it was built from: saved calculation results, predictions and their links,
grades, and analyses, saved training reviews, approvals, and intensity references with
evidence. A recipient sees it only when they may see every one of those categories.
For listing, it is shown under the most sensitive of them. An input that is itself
derived adds its own inputs. An input that is unclassified makes the record
unclassified.

A calculation that read HRV shows something about HRV, whatever its name says. Taking
only the single most sensitive category would let a recipient who holds that one
category see results built from another category they do not hold, so the recipient
must hold all of them.

A saved calculation result takes only its inputs' categories. One with no inputs is
unclassified. A saved training review is `training_load` plus its inputs.

The rule covers records that an author built from other records. A measured value the
software calculated on import, such as RMSSD from heartbeat intervals, keeps its
quantity's category. Its links to the intervals are left out when the recipient cannot
see them.

Rejected alternatives:

- Classify a saved calculation by its name. Rejected because the same calculation can
  read different data, and names are an open list.
- Show a derived record with the input links removed. Rejected because the values
  still carry the inputs' meaning.

## D342. Free text is personal notes

All free text is `personal_notes` (Private) unless the table names the field as an
exception. Exceptions are text that an author writes for the record's own purpose:
titles, objectives, descriptions, and notes of plans, sessions, goals, events, coaching
notes, intensity references, predictions, and reviews; benchmark definitions and tags;
the score text of a benchmark result; and a source's `detail`, which `ath` writes. A
workout's `name`, `description`, and `text_result`, an athlete report's `note`, a
nutrition entry's `athlete_description`, an attachment's `description`, and the
athlete's communication preference are personal notes.

A record whose only content is free text is personal notes as a whole: an athlete
report with nothing but a note, and a nutrition entry with no reported items. WHOOP
journal answers are such records. So "Have any alcoholic drinks?" and every other
journal question stay private by default, and a coach who holds `nutrition` or
`mood_and_stress_reports` sees no trace of them.

Free text can say anything, including where the athlete was or what medicine they take.
The filter cannot read meaning from text, so text is private unless its purpose is
known.

Rejected alternatives:

- Classify journal answers by matching words in the question. Rejected because a word
  list misses questions and misreads others. The answer stays private either way.
- Drop journal text on import. Rejected because the athlete's own record should keep
  what they said.

## D343. Apps ask for categories, and a main app has the whole record

An app the owner signs in with for the first time asks for the categories it needs.
Until the athlete approves the request from a main app, the new app reads nothing
except `data_freshness`. The athlete approves or trims the list. Private categories
are never offered to an app. An approved app reads and writes as the athlete, within
its categories and operations. Only an app the athlete marks as a main app has full
access, including export, merge, erasure, grants, and other apps.

The app that creates a record is its first main app. At the directory upgrade, every
app already connected to a record becomes a main app, so it keeps the same reach. The
athlete can mark more than one app as main, for example `ath` on a computer and a phone
app, and can remove the mark from any main app except the last.

D270's rules still hold: an app can be disconnected, and the last connected main app
cannot be.

Rejected alternatives:

- One main app only. Rejected because records often already have several connected
  apps, and taking full access away from all but one would break them at upgrade.
- Let a new app read everything until the athlete objects. Rejected because data
  already read cannot be recalled.

## D344. A service signs in as itself

The host can name OAuth clients as services in its sign-in configuration
(`sign_in.service_clients`). A token issued to such a client is a service caller,
identified by its client ID. Its subject must be its client ID, as client-credential
tokens usually are, so the host knows which service a grant names before the
service first signs in. A service is never an owner, never a coach, and never a
guardian, and it cannot create a record.

The athlete grants a service one permission: add measured data, in the categories the
athlete chooses, for the providers the service names. A service grant also gives
`data_freshness`. A service can add measured records only in its categories, and can
change or delete only records it added, when the provider sends a newer version or a
deletion. The host keeps the list of records each service added. A service reads
nothing else. The athlete can revoke the grant at any time.

This is what the sync service in
[issue 80](https://github.com/mwhitham/ath/issues/80) needs. No athlete's own login is
stored by the service.

Rejected alternatives:

- Let the service sign in as the athlete. Rejected because the service would then hold
  the athlete's login and full access.
- Mark a service by a claim in its token. Rejected because sign-in providers name
  client-credential tokens differently. The host's own list is plain.

## D345. Data windows, end dates, the yearly review, and the access log

- **Data window.** Each category in a permission has a window. By default it is the 90
  days before the grant plus everything new. The athlete can set a start date, all
  history, or an end date, per recipient and per category. A record outside the window
  is not shown. A record with no date of its own, such as a source, is always in the
  window.
- **End date.** A grant can end on a date. None is set by default. A private category
  always has one.
- **Private sharing.** A Private category can be granted only to one named person, one
  category at a time, each with its own confirmation and end date. It is never offered
  to an app or a service.
- **Restricted categories** need a confirmation listing each one.
- **Yearly review.** A record's review is due one year after its oldest unreviewed
  grant started or was last reviewed. Apps read the due date, show who can see what,
  and can remove anyone in the same request that marks the review done.
- **Access log.** Each recipient read is counted by recipient, category, and day. The
  owner reads the log. Only counts are kept, never what was read.
- Every change takes effect on the next request (D262).

A window and an end date keep an old grant from reaching more than the athlete meant.
A yearly reminder makes forgotten access visible.

Rejected alternatives:

- Log every record read. Rejected because the log would become a second copy of what
  each coach saw, and counts answer "who looked at what".
- Send reminders from the host. Rejected because the host has no way to reach the
  athlete; apps already show the athlete their record.

## D346. Guardians

A record can name a guardian. The owner invites them with the athlete's birth date. The
host sets the age of control (`guardian_age`); the default is 18, and operators set it
by local law, often between 13 and 18. The host keeps only the day control passes to
the athlete, never the birth date.

Until that day, the guardian approves and removes coaches, apps, and services: grant
offers, app approvals, service grants, revocations, and narrowing come from the
guardian. The athlete's own attempt is refused with a message that names the guardian's
role and the day control passes. On that day, control passes to the athlete. The host
lists everything the guardian set up as notices, so the athlete sees who can see what.

`docs/hosting.md` says that operators must follow local law on children's data.

Rejected alternatives:

- Store the athlete's birth date in the host. Rejected because the host needs only the
  day control passes, which says less.
- Let the athlete make offers that wait for the guardian. Rejected because an offer's
  code is shown once to whoever makes it, so a waiting offer would need a second way to
  hand the code over.

## D347. Coaches change or withdraw only their own records

A coach can add coaching notes, training plans, planned sessions, approvals, events,
and intensity references when granted `add` on the matching category. A coach can
change or withdraw a record only when the record's author is that coach. A change saves
a new revision; a withdrawal saves a new revision with status `cancelled`. Every
version is kept. The owner is told through a list of notices, one per coach change.
A coach never touches measured data or athlete reports (D255).

Goals stay outside what a coach writes, as D255 lists. `add` on `goals_and_events`
covers events.

A coach's own notes are always visible to that coach. Other coaches' notes need the
`coaching_notes` category. Another person's name in authorship or in a revision's
`changed_by` is `account_identity`, so it is left out.

Rejected alternatives:

- Let coaches delete their records. Rejected because a withdrawal keeps the history the
  athlete may need, and deletion of shared advice should stay the athlete's choice.

## D348. The host API stays at version 1, and old permission names keep working

The host keeps API version 1. Every 3.1.0 route and field stays. The seven coach routes
keep their paths and answers, and are now served by the core filter with the converted
grant. The `permissions` field of an offer still accepts the seven names and converts
them as spec section 4.9 lists. A grant's `permissions` lists each old name whose
converted reach the grant fully holds. The new shape is in new fields and new routes:
`access` on offers and grants, app approvals, service grants, the access log, guardians,
notices, the yearly review, freshness, and the `shared` read and write routes.

The API description is generated into `schema/3.2.0/host-api.json`, beside the record
schemas of this version. Issue 76 asked to regenerate `schema/host-api/1/`. D324 keeps
each released copy unchanged, and that file is the 2.1.3 release, so it stays as it is.

Apps, the npm client, the phone library, and the examples use the version 1 routes. Old
names keep them working while new apps use the new shape.

Rejected alternatives:

- API version 2 with only the new shape. Rejected because every existing client would
  break at once.
- Keep `permissions` as the only field. Rejected because seven names cannot describe a
  category, a level, a window, or an end date.

## D349. Every GPS route is a position recording

A GPS route is a `position` device recording linked to its workout, whatever imported
it. When the route data has altitude, speed, or distance, each becomes its own
recording. This replaces D38's rule against storing coordinates and the storage part of
D175. D175's reading rules still hold: which points are stored, and how an inline route
and a named route file are found.

D305 already made a route its own recording, so it can be erased alone and read in
blocks, and FIT imports already write it. The Apple, Garmin, and Strava readers still
wrote the older inline field. One shape means one erasure, one permission (`location`),
and one way to read.

A route recording keeps each point's instant. Its `input_start_timestamp` keeps the UTC
offset the source wrote. Where the offset changes inside a route, the route is split
into one recording per offset, so every point keeps its offset. Other per-point values
the source sent, such as course and accuracy, are not recording quantities. A reader
counts them in the preview as left out.

Rejected alternatives:

- Keep coordinates out of the record, as D38 said. Rejected because D305 already
  stores them in recordings, with erasure and a permission of their own.
- Keep both shapes. Rejected because every reader, the filter, and erasure would need
  to handle both forever.

## D350. `workout_session.route` stays readable, and stored routes move at step 10

`workout_session.route` stays in the 3.2.0 format. Every older file, package, and
database stays valid, so 3.2.0 is minor under D290. `ath` never writes the field.

- Migration step 10 moves each current, not deleted workout's `route` into position
  recordings with the same points, times, and offsets, writes the import key the
  readers use for those recordings, and saves a new workout revision without `route`.
  Earlier revisions keep their points as history, so erasing the route recording also
  lists those revisions. A deleted workout keeps its route in history.
- Importing a package from an earlier version moves routes the same way after the
  restore.
- A write that carries `route` is saved as sent, then moved in the same write by the
  same function. So the record holds one current route shape, and nothing a writer
  sends is lost.

Issue 69 asked whether `route` stays readable or is removed. Removing or refusing it
would make this release 4.0.0, and no part of the plan needs that.

How the build settled the details:

- The move runs after every package import, whatever the package's version. A current
  workout never holds `route`, so for a 3.2.0 package it finds nothing.
- A move is one write by the `ath` tool, with one database revision. A restore that
  moves routes ends one revision past the package.
- A later import of a file whose workout no longer has route points leaves the stored
  recordings as they are. 2.1.0 saved a workout revision without `route` instead.
- Garmin and Strava routes stored before 3.2.0 kept no UTC offset or altitude, so the
  next import of the same file corrects their recordings rather than matching them
  exactly.
- `ath-host migrate` on a remote database runs the SQL files on the server, then moves
  the routes as one replicated write (D268).

Rejected alternatives:

- Refuse `route` on new writes. Rejected because D290 makes that a major change.
- Move routes only on new imports. Rejected because stored routes would keep the old
  shape forever.

## D351. Splits and elevation gain read the recording

The kilometre splits and elevation gain of D38 are worked out from a route's position
readings and, when present, its altitude readings, by one function in the core. Every
reader that writes a route uses it: Apple, Garmin, Strava, FIT, and the live readers.
The arithmetic is 2.1.0's, unchanged: splits interpolated at each kilometre, a partial
split of 100 m or more, and climbs under 1 m between points ignored.

Apple Health workouts keep taking their splits and climb from every route file
their time overlaps, as 2.1.0 did, through the same core function. Garmin, Strava,
FIT, and live workouts take them from their own readings: the splits become the
workout's segments when it has no laps, and the climb becomes an `elevation_gain`
summary when the source states none.

Rejected alternatives:

- Keep the arithmetic inside the Apple reader. Rejected because the other readers
  would each need their own copy.

## D352. Athletes use their own credentials

Each athlete registers their own developer app with each provider and uses its client
ID and secret. For Garmin, they use their own Personal API key. No shared app is ever
used. The athlete reads their own data with their own credentials (D6).

So no operator becomes the developer under a provider's terms on the athlete's behalf,
and no provider approval stands between an athlete and their own data. A provider's
own limits on personal apps still apply. For example, Google signs a testing-mode app
out every 7 days, and the connect step says so.

Rejected alternatives:

- A shared app run by this project or a host operator. Rejected because one app would
  hold every athlete's login and depend on one operator's provider approval.

## D353. Which providers sync automatically, and which stay file imports

These providers sync automatically: Garmin (Personal API key), Polar AccessLink, WHOOP
API v2, Withings, Ultrahuman, and the Google Health API, which replaced the Fitbit Web
API when Fitbit shut it down on 2 November 2026.

These stay file imports, each for the reason given:

| Provider | Reason | Who decided |
|---|---|---|
| Strava | Its API agreement from 1 June 2026 bans using API data with AI models, even with the athlete's consent, and bans aggregators. | The provider's terms |
| Oura | Its API agreement from 8 June 2026 bans giving API data to any AI model, even with consent. | The provider's terms |
| Suunto | It gives API access only to approved companies. | The provider gives no access to individuals |
| Coros | No API for individuals was found. | The provider gives no access to individuals |
| Apple Health, Health Connect, Samsung Health | The data lives only on the phone. | The provider has no cloud API |
| Fitbit Web API | Shut on 2 November 2026; Google Health replaces it. | The provider shut its API |

Open Wearables files keep importing through the mapping file; the pull is replaced
(D338).

One provider table in Rust holds every row. It generates `docs/sync.md` and the output
of `ath connect list`, and `cargo test --test generated` fails when the page is behind.
Each row says whether the provider syncs, how, what the athlete needs, and if not, why
and who decided.

Rejected alternatives:

- Call Strava's or Oura's API anyway, with the athlete's consent. Rejected because
  both agreements ban AI use even with consent, and `ath` exists for AI agents to read.

## D354. Garmin follows its personal-key terms

Garmin's Personal API terms limit a key to tools the account holder uses for their own
purposes. So Garmin syncs from the athlete's own computer or phone, or through a sync
service only when the athlete runs that service for themselves. The provider table
marks Garmin this way, and a service grant for Garmin is refused unless the service
says it serves one athlete only.

Rejected alternatives:

- Let any sync service fetch Garmin with the athlete's key. Rejected because the key is
  then used by a tool that serves other people.

## D355. No raw provider copies are kept

A pull keeps only Athletic Standard records. The provider's response is read, turned
into records, and dropped. Values the provider sent that have no typed field stay in
`supplied_fields` under the names they arrived with, as for file imports. A downloaded
FIT file is read and dropped; its fingerprint is kept (D307), and D153 stands.

A raw copy would be a second record with no checks, no erasure, and no permissions.

Rejected alternatives:

- Keep each response for reprocessing. Rejected for the reasons above; a later reader
  can pull again.

## D356. Laptop sync cannot be switched on by accident

`ath sync on <provider>` runs scheduled pulls through the computer's own scheduler:
`launchd` on macOS, a `systemd` user timer on Linux, and Task Scheduler on Windows. It
is off by default and switched on per provider. A confirm step comes first, listing
what will run and how often. Nothing else switches it on: not `ath connect`, not
`ath pull`, not an import. It is refused while a sync service fetches that provider for
this record. `ath sync status` lists every active provider, and `ath sync off
<provider>` switches one off.

A scheduled job reads the athlete's data while nobody watches, so it must be the
athlete's deliberate choice.

How the build settled the details:

- A scheduled pull runs every 6 hours, as `ath pull <provider> --yes --file
  <database>`.
- When the database is a local copy of a record on a host, `ath sync on` reads the
  host's service grants. A grant that is in force and names the provider refuses the
  command. When the host cannot be asked, scheduled pulls stay off.
- `ath disconnect` switches off that provider's scheduled pulls.

Rejected alternatives:

- Switch sync on when a provider is connected. Rejected for the reason above.
- A background process of `ath`'s own. Rejected because the computer's scheduler already
  survives restarts and sleep, and the athlete can see and remove its entry.

## D357. Provider code lives in a `connect` crate

A new workspace crate, `athleticstandard-connect` in `connect/`, holds the provider
table, sign-in, token rules, HTTP rules, rate pacing, windows, and history rules. It
holds no file or database code, so `ath`, the phone library, and a sync service share
one copy. Logins are kept in the computer's password store: `KeyAccount` gains a
provider account, and the client ID, secret, and tokens of each provider are saved
there (D75). Garmin's key exchange moves here from `src/runtime/garmin_pull.rs`.

The token, HTTP, rate-limit, window, and history rules are those of spec section 6.2.

Rejected alternatives:

- Keep provider code in `src/runtime/`. Rejected because the phone library and a sync
  service could not use it without the whole command line.

## D358. Readers keep each provider's meaning

Each reader maps the provider's own fields, so a provider value has `field_basis.value`
`provider`. HRV is stored as RMSSD or SDNN only where the provider documents which it
is (D22); otherwise it stays in `supplied_fields` under its own name. Value rules
adapted from Open Wearables fixes are in spec section 6.3.

Open Wearables (MIT) was read for provider response shapes, type tables, and its bug
fixes. The Rust is written for `ath`. `NOTICE.md` credits Open Wearables for the
adapted tables and rules, with its licence. Nothing is copied from its Android SDK
repository, which has no licence.

How the build settled the details:

- A value the provider gives only a date for, such as Polar and Google daily
  values, is placed at noon UTC, so it stays on that date in every time zone. Its
  receipt says the provider gave no time. Where the provider gives the instant the
  day starts (Garmin, WHOOP, Withings, Ultrahuman), that instant is used.
- Polar's aerobic and anaerobic thresholds name no sport, and a threshold is kept for
  a sport (D303). So they are left out with a line that says why. Polar's maximum
  heart rate setting is stored.
- Weight and height the athlete typed into Polar or WHOOP are stored under a manual
  source, not the device.
- Each page a pull reads is one preview and one write. `ath pull --json --yes`
  writes and prints the report. An import never writes with `--json`, but a pull
  with `--yes` was asked to write.

## D359. Oura's current membership export

`ath import` reads both Oura layouts: the older flat comma CSV and the current export,
which has one semicolon CSV per API model, a `score` column, and nested objects as JSON
text. `dailyreadiness.csv` gives the readiness score and each contributor;
`dailysleep.csv` gives the sleep score and its contributors; `dailyspo2.csv` gives the
night's average SpO2 from `spo2_percentage.average`. Oura's body temperature
contributor is `temperature` (D340). A recognised Oura file whose filled columns made
no record is counted in the preview as left out, so nothing is dropped silently.

This fixes [issue 26](https://github.com/mwhitham/ath/issues/26).

## D360. Importers and mapping files name a category for every name they create

Every provider summary name, provider score name, and source-reported summary name an
importer creates is listed in the classification table with its category, and so is
every `supplied_fields` key an importer writes under a fixed name of its own. A test
runs every importer on its invented fixtures and fails when a created name has no
class. A supplied field keeps a value under the name the file gave it, so it is not
created by the importer and stays unclassified unless the table names it.

A mapping line that writes a provider summary, a provider score, or a workout's
source-reported summary gives its category with `category <name>`. Every line in the
shipped mapping files does, and a test checks it. A declared category must agree with
the table; loading fails otherwise. A mapping file written for 2.1 has no
declarations. It still loads, and a name it creates that the table does not list stays
unclassified, so it is never shared.

Rejected alternatives:

- Classify names at read time by pattern. Rejected because a pattern cannot know what a
  new name means.
- Refuse a mapping line without a category. Rejected because every mapping file written
  for 2.1, including the 2.1.0 reference files, would stop loading. Leaving the name
  unclassified is already safe.

## D361. What live connections return, and routes from them

Every live connection maps a value to the same record field a file import uses for it,
so one value means the same thing whichever route it came by (#53). Thresholds and
device settings become `intensity_reference` records under D303 and D321;
second-by-second power, cadence, speed, and heart rate become device recordings; daily
values become provider summaries; vendor scores become provider scores.

Routes:

- Garmin: each activity's FIT file is downloaded from Garmin's own host and read by the
  FIT reader, so the route, readings, laps, and device settings arrive (#73).
- Polar: each exercise's route is requested and written as a position recording.
- WHOOP, Withings, Ultrahuman, and Google Health give no workout route through their
  APIs.

What a live connection gives that no export file does, and the reverse, is listed per
provider in [docs/connections.md](../../docs/connections.md).

How the build settled the details:

- A `Retry-After` longer than 5 minutes stops that provider for this run instead of
  waiting. The other providers still run, and the command ends with exit status 1.
- A day that still fails with a server error after its window is split is skipped
  and named in the report. The other days are still read.
- `ath disconnect` deletes the login on this computer even when the provider gives
  no way to cancel it (Garmin, Withings) or cannot be reached, and says so.
- Scopes ask for no more than the readers use. WHOOP also asks for
  `read:body_measurement`, for the maximum heart rate setting. Ultrahuman asks for
  `ring_data` and `profile`, not `cgm_data`. Google reads daily steps and distance
  by its daily roll-up and does not read active energy.

## D362. A shared copy and the protocol use the same filter

`ath export <folder> --share <access file>` writes a shared copy: the records the access
file allows, each filtered by the core. A shared copy is not a package. It cannot be
restored or merged as the athlete's record, and `ath import` refuses it. The protocol
gains `access.categories` (the category list), `access.classify` (a record's
categories), and `access.filter` (records filtered by an access description), so an app
that serves records from a local file uses the same rules as the host.

Rejected alternatives:

- Write a filtered package. Rejected because a filtered record can lack required
  fields, and a package that restores as an incomplete record would be mistaken for the
  athlete's whole record.

## D363. The phone host clients cover the 3.2.0 access routes

The Swift and Kotlin host clients (D330) gain every 3.2.0 route that an athlete's app,
an app that is not a main app, or a coach's app calls:

- The app routes (D343): `requestAppAccess`, `approveApp`, `makeMainApp`, and
  `removeMainApp`. An app in `apps` also carries `main`, `access`, `requested`,
  `requested_at`, and `approved_at`.
- The recipient routes (D340): `myAccess`, `freshness`, the shared record and recording
  reads, and prepared shared writes for a new record, a correction, a deletion, and a
  coach's withdrawal.
- The athlete's routes (D339, D344–D346): offers by data category, `setGrantAccess`,
  service grants, the yearly review, the access log, notices, and guardian invitations
  and guardians. Grants, offers, and roster entries also carry `access` and `ends_at`;
  `capabilities` carries `categories` and `guardian_age`; and an athlete carries
  `access_review_due_at`.

The one 3.2.0 route left out is `setConnectionStatus`. Only a service calls it, and a
service is a server program, not a phone app.

Under D343 an app that did not create a record sees only what the athlete approved.
Without the app and recipient routes, a phone app that is not the first app could not
ask for access or read what was approved. The athlete also could not approve it, or
make it a main app, from another phone app. Without the athlete's routes, a person who
uses only a phone app could share with a coach only through the three 3.0.0 names,
could not see who read their data or what they were told, and could not do the yearly
review or set up a guardian.

Permissions use the generated core types `CategoryPermission`, `Category`,
`DetailLevel`, and `AccessOperation`, as records do (D329). The phone library gains
`dataCategories`, `categoryName`, `categoryFromName`, `categoryPermissionsFromJson`,
`categoryPermissionsToJson`, `checkAppPermissions`, and `restrictedCategories`. An app
shows the published category list and asks the athlete to confirm a restricted
category with the core's rules, and the host checks the request again. Shared reads
return the host's JSON, because a filtered record can lack fields a full record
requires.

Rejected alternatives:

- Permissions as string types written for the host client, as its `Permission` is.
  Rejected because the core already generates these types, and a second category list
  in Swift and Kotlin could drift from the core's.
- Shared reads as the generated record types. Rejected because decoding a filtered
  record as a full record fails when a required field was left out.

## D364. The docs are written for a first-time reader, in plain English

Every page on the docs site is written for a reader who has never used ATH.FIT and may
never have used a terminal or a database. The rules are on the site itself, in
[Write the docs](../../docs/project/contribute/writing-docs.mdx), and they extend D24:

- Each page is one of four types: a tutorial, a how-to, a reference page, or an
  explanation. Each type has a template in `.mintlify/templates/`.
- One idea per sentence, 25 words at most, and 3 sentences at most per paragraph. Write
  to "you", in the active voice and the present tense.
- Every technical word and sport word is explained in plain words the first time it
  appears on a page, in the same sentence. Abbreviations are written out first.
- Every command is shown with the output it really prints, from the demo record or an
  invented file. Examples use invented people and values only.
- Task headings start with a verb. Questions are headings only on the common-questions
  and problem pages, and in explanations that answer a question readers ask.
- Each page has a one-sentence description and keywords, and answers its main question
  in its first paragraph, so search engines and AI tools can find and quote it.
- In prose the project is "ATH.FIT" the first time on a page, then "ATH". "Athletic
  Standard" appears only where a page explains the name. Names in code stay
  `athleticstandard`, and the command stays `ath`. The command help text follows the
  same naming, because the command pages are built from it (D365).

Vale, a prose checker, enforces the word list and warns on reading level. Mintlify's
own checks and `tests/docs_site.rs` enforce the page rules that a program can check. A
reviewer reads each new page once against the list.

The earlier docs were written for people who already knew the project. The audit in
[docs-study.md](appendix/docs-study.md) found about 270 technical terms that were never
explained, 165 decision numbers, and 33 links into `build-history/` across 14 published
pages. Readers who are new to training data, to the terminal, or to the project could
not follow them.

Rejected alternatives:

- Write for developers only, and link newcomers to outside tutorials. Rejected because
  athletes who keep their own record are a main reader, and an outside tutorial cannot
  explain ATH's own words.
- Use a published style guide as it is, such as Google's. Rejected because none covers
  this project's needs: sport words, health measures that must stay apart, and
  invented-data rules. The rules cite those guides where they agree.
- Questions as every heading, which some AI search guides advise. Rejected because
  task headings that start with a verb are easier to scan, and GOV.UK advises against
  question headings. Questions stay where readers ask them.
- Keep "Athletic Standard" as the name in prose. Rejected because the site, the
  website, and the address are ATH.FIT, and one project should have one name in front
  of readers.

## D365. One docs site at ath.fit/docs, organized by task, with generated reference pages

The docs are one Mintlify site, built from `docs/` in this repository and served at
`ath.fit/docs`. `docs.ath.fit` redirects there permanently. The menu has six tabs:

1. Get started: a front page with two equal paths, one for athletes and one for app
   builders, plus the quickstarts and the main ideas.
2. Athlete guides: how-to pages for every task with the `ath` command.
3. Build apps: the JavaScript, WebAssembly, iPhone, Android, and host clients.
4. Run a host: setting up and running `ath-host`.
5. Reference: one page per command, the record format, providers, skills, the APIs,
   the glossary, and releases.
6. Project: principles, the research studies, and how to contribute.

Reference pages that a program can write are generated, so they cannot drift from the
code:

- One page per top-level command, from the command table in `src/cli/spec.rs` and the
  examples in `src/cli/examples/`. Subcommands are sections of their parent's page. A
  hand-written notes file in `docs/snippets/cli/` adds what the command does and what
  can go wrong. The menu groups commands the same way `ath --help` does.
- One page per calculation skill, from its `SKILL.md`.
- The record types, from the model in `core/src/model/`.
- The data categories and the provider table, as before (D340, D338).
- The host API pages, from the OpenAPI description that `host/src/operations.rs`
  already generates (D266).

`tests/generated.rs` fails when a generated page is behind its source.
`tests/docs_site.rs` checks that every published page is in the menu, has a title and
a description, and that every command has a page, and that every address of the
earlier guides still leads somewhere.

The earlier guides at `ath.fit/docs` were written by hand in a separate repository.
They fell behind the program: they named 3.1.0 as the latest release after 3.2.0 was
out, had no pages for `ath connect`, `ath disconnect`, or `ath sync`, and described
`ath pull` as it was before 3.2.0. The study is in
[docs-study.md](appendix/docs-study.md).

Rejected alternatives:

- `docs.ath.fit` as the address. Rejected because the earlier guides already live at
  `ath.fit/docs`, so search engines and AI tools know those addresses, and one host
  keeps one set of crawler rules. Google treats both forms the same, so the move would
  cost redirects and gain nothing.
- Hand-written command pages. Rejected because that is how the earlier pages drifted.
- One page per subcommand, as `gh` does. Rejected because most subcommands are a few
  lines, and readers look for the command they typed first.
- Tabs for the four page types (tutorials, how-to, reference, explanation). Rejected
  because readers arrive with a task, not a page type. Each page still has one type.
- Keep publishing the research studies with their decision numbers and appendix links.
  Rejected because a reader cannot follow them. The studies stay on the site, cleaned
  up, with their sources listed at the end.
