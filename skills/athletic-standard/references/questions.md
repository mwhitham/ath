# Follow-up questions

A record is only as good as its inputs (D298). For every field, fill in what
measured data or the athlete's saved preferences show, and ask for the rest. Never
guess silently.

## How to ask

1. Preview with `ath log ... --json`. The preview lists `questions`, with
   `question_count`, an `id`, the exact `question`, its `choices`, what it `fills`,
   whether it is `required`, and whether it is `assumable`.
2. Tell the athlete how many questions there are before the first one. Ask one at a
   time, in plain words. Say they can skip any of them.
3. Pass each answer back with `--answer <id>=<value>`, preview again, and show the
   result. A question the athlete skips stays unanswered: its field stays empty.
4. Write with `--yes` only after the athlete approves the preview.

The athlete's `preferences.follow_up_questions` on the athlete profile decides how
many questions to ask:

| Preference | What to do |
|---|---|
| `ask_all` (or none saved) | Ask every question in the preview |
| `ask_required_only` | `ath log` lists only the questions that change which records are saved |
| `ask_none` | Ask nothing. For an `assumable` question, you may answer from context with `--assume <id>=<value>`; the record labels it as assumed. Never assume any other question. The preview lists the rest under `not_asked`, and their fields stay empty |

Save preferences only after the athlete confirms them (D297). They are the athlete's
own statements, not settings you choose.

## Questions by record

`ath log` asks the plain-text questions itself. For a structured record, ask the
questions below before you write it, and leave out any the athlete skips.

### A lift with a one-rep maximum

"I just did a 405 lb back squat one-rep max" saves a workout with the set at once.
Two questions decide whether an `intensity_reference` for `one_rep_max` is saved:

- `one_full_rep`: Was it one full repetition, with no help?
- `plan_from_it`: Should it be the one-rep maximum that percentages are planned from?

Only two yeses save it, with `basis: test`, the value in kg, and the workout as
evidence.

### Injury and illness (`athlete_report`)

"Left knee pain since Tuesday" fills `report_type: injury`, `body_region`, `side`,
and `onset_date`. `ath log` then asks:

- `same_problem`: when an earlier report of the same region and side is not
  resolved, is this the same problem? Yes links `first_report_id` and sets
  `problem_status: ongoing`.
- `onset`: did it start suddenly or gradually?
- `onset_date`: what day did it start, when the text does not say?
- `training_impact`: over the past 7 days, did you train fully (`full`), train less
  (`reduced`), or not train at all (`none`)?

These are the athlete's own words, not a diagnosis. Never add a cause or a
treatment.

### Workout sport and machine

A workout with `sport` needs `machine`. Fill it from the source's label, then what
the athlete said, then their saved default for the sport, then ask
(`machine_<n>`). Only then is it `unknown`. `field_basis.machine` records which
(`source`, `athlete`, `preference_default`, or `assumed`).

### `intensity_reference`

- Which quantity, and for which sport and machine (or movement, for a one-rep
  maximum)?
- How was it found: a test, a formula or model, a device setting, recorded in
  training, or set by a person? A test or a recorded value needs the records it
  came from as evidence.
- On what date does it take effect?
- Should it be the value targets are planned from now? If not, do not save it.
- Is it for particular conditions, such as heat or altitude? If so, put them in
  `environment` or `after`; such a value is used only when a plan names it.

Never estimate a maximum heart rate from age unless the athlete asks for that
estimate, and say it may be about 10 bpm off (D320).

### `event`

- What is it, and when: start date, and start time if known?
- How important is it: priority A, B, or C?
- What are its segments, each with its sport and machine?
- What conditions are expected?
- Which efforts matter, and how far into the event do they come?

### `approval`

Only the athlete or a coach approves. You never author an approval (D293). Ask the
athlete whether they approve the exact versions shown: the plan and each session, by
record ID and revision. To withdraw, save a new revision with `status: cancelled`.

### `calculation_result`

Show the result first. Ask whether to save it. Save it only when asked, with every
record and revision the calculation read as evidence (D308).

### Benchmarks scored by power, distance, or energy

Ask how long the test lasts; `score_duration_s` is required.

### Preferences

Ask before saving: main sports, the usual machine for each sport, how many
questions to ask, and how they want to be spoken to.
