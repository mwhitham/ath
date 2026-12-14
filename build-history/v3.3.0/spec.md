# Athletic Standard 3.3.0 — equipment, training schedule, food needs, and food targets

Status: **built; not released.** The decisions are D369–D373 in
[decisions.md](decisions.md). Progress is in [progress.md](progress.md).

Version 3.3.0 lets any coaching app read what equipment an athlete has, when they can
train, and what they eat or avoid. It follows 3.2.1, which changed no record.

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
  (D370):
  - `equipment`: what the athlete has or can use, each with a name, an optional
    detail, and an optional place (`home`, `gym`, `work`, or `outdoors`);
  - `training_schedule`: days a week, how long a session can last in seconds,
    preferred days, and a note;
  - `nutrition`: diets, food allergies, food intolerances, and foods avoided.
- A new authored record, `nutrition_target`, holds one daily amount of one nutrient
  from a date. The athlete or a coach sets it, and a coach can change their own
  (D371).
- Each new part has a data category (D372). Food allergies and intolerances are
  `clinical_records`, which is Private.
- When an app changes a record on a host, the parts it cannot read keep their values
  (D373).
- Migration step 11 records the version, adds the record type, and adds its table
  (D369).
- `ath skill install` updates unedited 3.1.0 and 3.2.0 calculation skills (D369).

## 3. What 3.3.0 is not

- It does not change meal logging. `nutrition_entry` and
  `nutrition_model_interpretation` stay as they are.
- It does not change who may write the profile. The athlete writes it, or an app or
  agent acting for the athlete after the athlete confirms. A coach or a service cannot.
- It adds no command. The profile and targets are written with `ath log` and
  `ath correct`, like other records.
- It removes and refuses nothing. Every 3.2.0 record, package, and database stays
  valid.

## 4. Version and database

Version 3.3.0 is minor (D290). The program, the record, and the database are 3.3.0
(D366, D369).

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
