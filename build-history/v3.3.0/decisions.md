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
