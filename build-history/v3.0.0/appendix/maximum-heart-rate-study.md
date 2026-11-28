# How Athletic Standard should estimate and label maximum heart rate

Study written on 2026-11-27 for the maximum heart-rate estimate in section 6 of
[spec.md](../spec.md) (D309). It answers two questions. How should version 3.0.0 work
out an athlete's maximum heart rate? How should each value be labelled in an
`intensity_reference`? No real athlete data was used. Every number in the worked
examples is invented.

The maintainer chooses from the questions at the end before this is built.

## 1. Recommendation

**Ship two calculations, and keep every value labelled with how it was found.**

1. **The highest heart rate held for 5 seconds in the athlete's own recordings**
   (operation `highest_heart_rate_held_5_s`). It reads the last 365 days of
   heart-rate readings. It ignores single spikes and readings that match the running
   step rate. It is always a lower bound: the athlete's true maximum is at least this
   high. It is saved only after the athlete says one of those sessions was a
   near all-out effort.
2. **One age formula, 208 minus 0.7 times age** (operation
   `age_formula_208_minus_0_7_age`). It runs only when the athlete asks for it or
   agrees to it. It is saved with `basis: model`. Every answer that uses it says it
   may be about 10 bpm off.

Do not ship any other formula. Do not ship a sex-specific formula. Give the other
formulas, the tests, the device setting, and a value the athlete states their own
method names, so values from outside tools are labelled the same way.

**D172 should change, narrowly.** Today `ath` never works out a maximum from age. In
3.0.0, `ath` may work it out when the athlete asks, and saves it as a labelled
estimate. The zone and load calculations still never fall back to a formula on their
own. If no `intensity_reference` for `maximum_heart_rate` is in effect, they say the
maximum is missing. This keeps D172's real rule, which is "never guess silently". It
drops the part that refused to help an athlete who wants a starting value.

**Prefer measured values over formulas.** A test beats a recorded peak. A recorded
peak beats a device setting. A device setting beats a formula. A value the athlete or
coach sets on purpose is never replaced without asking. A recorded value held for
5 seconds that is higher than the maximum in effect shows that the maximum in effect
is too low, so `ath` offers to replace it.

The reasons follow.

## 2. Why maximum heart rate matters here

Heart-rate zones divide each reading by the maximum. The `time_in_zones` operation
puts zone boundaries at 60, 70, 80, and 90 % of the maximum. The heart-rate
training-load operation uses the maximum in its heart-rate reserve fraction. An error
in the maximum moves every boundary.

An error of 10 bpm moves the 80 % boundary by 8 bpm and the 90 % boundary by 9 bpm.
With a maximum near 183 bpm, each zone is about 18 bpm wide. So a 10 bpm error moves
every boundary by about half a zone.

Example: an athlete aged 36 whose true maximum is 195 bpm. The 208 − 0.7 × age
formula gives 183 bpm. A reading of 170 bpm is 92.9 % of 183 (zone 5) but 87.2 % of
195 (zone 4). A threshold interval would be reported as an all-out effort.

## 3. Age formulas

### 3.1 What each formula is, and where it came from

| Formula | Source population | Typical error (one standard deviation) | Notes |
|---|---|---|---|
| 220 − age | No study. It was drawn through about 11 older data sets in 1971. | 7–12 bpm in later reviews | A 2002 review traced its history and found it has no research basis. Refitting the same data gave 215.4 − 0.91 × age. |
| 208 − 0.7 × age | Pooled analysis of 351 studies with 18,712 adults, then checked in a lab study of 514 healthy adults | About 10 bpm | The same line fit men and women, and active and sedentary people. |
| 207 − 0.7 × age | 132 adults followed for 25 years, 908 treadmill tests | ±5–8 bpm around the group average, for ages 30–75 | Almost the same line as 208 − 0.7 × age. The same study also gave a curved formula, 192 − 0.007 × age². |
| 211 − 0.64 × age | 3,320 healthy adults aged 19–89, treadmill tests | 10.8 bpm | Sex, activity, fitness, and body size did not change the line. |
| 206 − 0.88 × age (women) | 5,437 women without symptoms, clinical treadmill stress tests | Not used as an exercise-prescription formula in the source | Built to judge clinical stress tests. A peak in a clinical test is often not an all-out effort. |
| 202 − 0.55 × age (men), 216 − 1.09 × age (women) | Trained athletes | Not reported in the summary read for this study | Athletes had lower maximums than sedentary people of the same age. |
| 209.3 − 0.72 × age | A large national treadmill test registry, as reported in a later comparison | See below | |

### 3.2 How they do on people outside their own study

A 2020 study tested nine formulas on 99 healthy adults aged 17–67 with above-average
fitness. Each person did a treadmill test to exhaustion. Results, in bpm (bias is the
average miss; root mean square error is the typical size of a miss):

| Formula | Average miss | Typical miss |
|---|---:|---:|
| 220 − age | −0.15 | 11.65 |
| 207 − 0.7 × age | 0.35 | 10.71 |
| 208 − 0.7 × age | 0.39 | 10.74 |
| 209.3 − 0.72 × age | −0.14 | 10.75 |
| 211 − 0.64 × age | −4.90 (too high) | 11.76 |
| 206 − 0.88 × age, women only | 8.18 (too low) | 14.77 |

The authors found poor agreement for every formula. They advised using a measured
maximum when one exists. Errors were largest for people far from the group average.

### 3.3 Bias by age and fitness

- **Age.** 220 − age and 208 − 0.7 × age give the same answer at age 40 (180 bpm).
  At age 20, 220 − age is 6 bpm higher (200 against 194). At age 60 it is 6 bpm lower
  (160 against 166). The 2001 pooled analysis found 220 − age too high for young
  adults and too low for older adults.
- **Fitness.** The large studies found that fitness and activity did not change the
  line. A study of trained athletes found lower maximums than in sedentary people of
  the same age. The evidence is mixed. A formula should not be adjusted for fitness.
- **Sex.** The two largest healthy-adult studies found no difference between men and
  women. The women's formula from clinical stress tests read 8 bpm too low in fit
  women. So 3.0.0 should not use `sex` for the maximum.

### 3.4 How often a formula misplaces zones

Every formula above has a typical error of about 10–12 bpm. If misses follow a bell
curve with a spread of 10 bpm:

- About one person in three is more than 10 bpm off. That moves each zone boundary by
  about half a zone.
- About one person in twenty is more than 20 bpm off. That moves each boundary by
  about a whole zone.

Picking a different formula changes the answer by a few bpm. The spread between
people is 10 bpm or more. So the choice of formula matters much less than the choice
to use a formula at all.

### 3.5 Which formula to ship

Ship 208 − 0.7 × age only. It has the largest source population. It applies to men
and women. In the 2020 comparison it did as well as any other. 207 − 0.7 × age is
1 bpm lower at every age and has no clear advantage.

Do not ship 220 − age. It has no research basis and misses older and younger adults
in opposite directions. Give it a method name (section 7) so a value from an outside
tool or a watch can be labelled honestly.

## 4. The highest heart rate in the athlete's own data

### 4.1 Why it is useful, and why it is low

A heart rate the athlete actually reached is a fact, not a population average. It is
only a lower bound. The athlete's maximum is at least that high, and usually higher,
unless the data includes a true all-out effort.

Training rarely reaches the maximum. A 2022 preprint on predicting fitness from
wearable data noted that devices rarely record near-maximum heart rates in everyday
use ([arXiv:2205.03116](https://arxiv.org/abs/2205.03116)). Races and hard
intervals do reach it. One study of 20 university distance runners found the
highest heart rate in interval training (207 bpm) and in races (206 bpm) was higher
than in a lab treadmill test (194 bpm). The study is small, but the direction
matters: a hard session can beat a lab test.

No study found for this report gives a number of workouts or hours that is enough.
The reliable rule is about effort, not volume. One near all-out effort of a few
minutes tells more than a hundred easy sessions. So the method does not refuse on a
count. It asks the athlete whether the session it found was near all-out.

### 4.2 How long to look back

Look back 365 days from the date of the estimate. The maximum falls by about 0.7 bpm
a year with age. A year of data then adds less than 1 bpm of age error. A longer
window catches more hard efforts, but also older ones.

### 4.3 Single highest reading or a held value

Use the highest value held for 5 seconds. The single highest reading is often an
error: a sensor spike of one to three readings. A value held for 5 seconds is harder
for a short spike to produce. Lab tests also report heart rate averaged over short
windows, commonly 5 to 30 seconds.

"Held for 5 seconds" means: a run of readings at least 5 seconds long, with no gap
over 5 seconds between readings, where every reading is at or above the value. The
held value of the run is its lowest reading. The answer is the highest held value of
any run. Section 8.2 gives the exact arithmetic.

A longer hold, such as 30 seconds, rejects more errors. It also cuts the true peak,
because heart rate is only at its top for a short time at the end of an effort. Five
seconds is a balance. It is fixed inside the operation and named in it. A different
hold length is a different method with a different name (D230).

### 4.4 Sensor errors

- **Chest straps** measure the heart's electrical signal. They are the reference
  that other wearables are tested against. They can read falsely high in the first
  minutes of a session when the skin contact is dry, often in cold, dry air. This is
  widely reported by users, but no study was found for this report that measures it.
- **Optical wrist and arm sensors** read blood flow under the skin with light. They
  are good at rest and during steady effort. They are less accurate during cycling,
  arm-lever machines, gripping, and fast changes in effort. Error during activity was
  about 30 % higher than at rest in one study.
- **Cadence lock** is one optical error: the sensor reads the rhythm of the arm swing
  or footfall instead of the pulse. In running, step rate (often 160–190 steps per
  minute) falls in the same range as hard-effort heart rate. The reading then sits
  close to the step rate for minutes.

What the method does about each:

| Error | Rule |
|---|---|
| Short spike | The 5-second hold rejects it. |
| Long false high from a dry strap | Not detected. The result names the workout and the time into it, so the athlete can see "this was in the first 2 minutes of an easy run" and say no. |
| Cadence lock in running | If the workout has a step-rate recording, a run where every heart-rate reading is within 2 of the step rate is left out. The left-out run is listed in the result, never dropped silently. |
| Impossible values | Readings below 30 or above 250 bpm are treated as gaps. |

The result also gives the source of the recording, so an app can say whether it came
from a chest strap or a watch when the source says so.

## 5. Field tests and lab tests

### 5.1 What they are

- **Lab graded exercise test.** The athlete runs on a treadmill or rides a cycle
  machine. The effort rises every minute or two until the athlete cannot go on. Heart
  rate is usually read from an electrical chest sensor. Breathing gas is often
  measured, which shows whether the effort was truly maximal.
- **Field graded test.** The same idea on a track or a smart trainer: speed or power
  rises in steps until the athlete stops.
- **All-out field effort.** After a full warm-up, a hard climb or track effort of two
  to four minutes, often repeated, with an all-out final 30–60 seconds.
- **Race.** A hard race of 5–10 km in running, or a hard rowing or cycling time trial,
  often reaches near-maximum at the finish.

### 5.2 Accuracy

A test with a chest strap that ends in a true all-out effort is the best estimate
available. It is still a single day. Sleep, heat, illness, and motivation move it by
a few bpm. Lab and field can differ. One study found the field maximum higher by less
than 2 bpm, which the authors called negligible. Another found training and race
values 13 bpm higher than the lab value. A test that stopped early because of leg
fatigue, boredom, or a poor protocol gives a value that is too low.

### 5.3 Safety, in plain words (not medical advice)

An all-out effort briefly raises the chance of a heart problem in people who are at
risk. The risk is highest in people who rarely exercise hard and then do something
much harder than usual. Before any all-out test, a person should have a doctor's
advice if they have chest pain, fainting, or unusual shortness of breath with
exercise, or known heart, metabolic, or kidney disease. The same applies if they are
inactive and want to start with hard efforts.

So `ath` and its skills never prescribe a maximum test. The follow-up questions may
mention that a test exists. They say that a person who rarely trains hard, or who has
any of the warning signs above, should ask a doctor first. Age formulas also do not
apply to a person who takes a medicine that slows the heart. That person should ask
their doctor what heart rates to use.

## 6. Differences between sports

Maximum heart rate depends on how much muscle the sport uses and on body position.

- **Cycling against running.** In 143 triathletes tested both ways, the treadmill
  maximum was higher by 6 bpm in men (183 against 177) and 4 bpm in women (183
  against 179). Some smaller studies found no difference.
- **Rowing against running.** In 11 university rowers, the maximum was lower on the
  rowing machine than on the treadmill, even though they were trained rowers.
- **Swimming** is commonly reported lower again. This study did not check a source
  for a number.

What this means for 3.0.0:

- The main maximum has no `sport`. It is the highest across sports, which is usually
  running. Section 4.3 of the spec already makes `sport` optional for
  `maximum_heart_rate`.
- A sport-specific maximum is allowed when the athlete has a test or a recorded
  all-out effort in that sport. It is never made by subtracting a fixed number. The
  published gaps vary too much between people.
- The new zone and load operations look for a maximum with the workout's sport first.
  If there is none, they use the maximum with no sport. The result says which one it
  used. Using a running maximum for a ride puts the ride's zone boundaries a few bpm
  too high, so the ride looks a little easier than it was. The skill says so.
- `highest_heart_rate_held_5_s` reads all sports by default and reports the sport of
  the workout it found. It can be limited to one sport.

## 7. How each value is labelled

Every `maximum_heart_rate` value is an `intensity_reference`. Its `basis` says what
kind of value it is. Its `method` names exactly how it was found. Its evidence names
the records it came from.

### 7.1 Basis

The spec lists four bases: `test`, `model`, `device`, `set`. A recorded peak from
ordinary training fits none of them well. It is not a test, because nobody planned
it as one. It is not a model, because no formula produced it. This study proposes a
fifth basis, `recorded`: the value was found in the athlete's own recordings by a
named method. See question 1.

| Basis | Use it for | Evidence |
|---|---|---|
| `test` | A planned test or a race | The workout and the heart-rate recording, with their revisions |
| `recorded` (proposed) | The held value found across training data, after the athlete confirms it was a near all-out effort | The workout and recording where it was found, and the `calculation_result` if one was saved |
| `device` | The maximum heart rate setting a device uses for zones (FIT `zones_target`) | The source and the import |
| `set` | A number the athlete or coach states, including a number moved off an old workout's `maximum_heart_rate_bpm` (D301) | The old workout revision, when there is one |
| `model` | An age formula | The `athlete_profile` revision that holds `birth_year` |

### 7.2 Method names

All names describe the method. None uses a brand or a person's name. Only the first
two have arithmetic in `ath` 3.0.0. The rest are names for values that people or
other tools supply, so the same method has the same name everywhere.

| `method` | Basis | Meaning |
|---|---|---|
| `highest_heart_rate_held_5_s` | `recorded` or `test` | The highest value held for 5 s, as in section 8.2 |
| `age_formula_208_minus_0_7_age` | `model` | 208 − 0.7 × age, as in section 8.1 |
| `age_formula_220_minus_age` | `model` | 220 − age |
| `age_formula_207_minus_0_7_age` | `model` | 207 − 0.7 × age |
| `age_formula_211_minus_0_64_age` | `model` | 211 − 0.64 × age |
| `age_formula_192_minus_0_007_age_squared` | `model` | 192 − 0.007 × age² |
| `age_formula_women_206_minus_0_88_age` | `model` | 206 − 0.88 × age, built from women's clinical stress tests |
| `laboratory_graded_exercise_test` | `test` | A rising-effort test to exhaustion in a lab |
| `field_graded_exercise_test` | `test` | A rising-effort test to exhaustion outside a lab |
| `field_all_out_effort` | `test` | A planned hard effort with an all-out finish |
| `race` | `test` | The highest held value in a race |
| `device_setting` | `device` | The maximum a device uses for its zones |
| `stated_value` | `set` | A number the athlete or coach gave |

For a test, the method names the test. The `note` says the value is the highest held
5 s value from the test's recording, when `ath` worked it out.

A device setting is often an age formula. Many watches start with 220 − age until the
user changes it. The record cannot tell which. So a `device` value ranks below
`recorded` and above `model` only.

### 7.3 Which value is used

Keep the rule in D294: among values known at the time, the latest `effective_date`
wins, and a tie is refused. Ranking by basis inside that rule would make the answer
depend on a table that apps must copy. Instead, protect good values when saving:

1. A formula estimate is never saved over a `test`, `recorded`, or `set` value
   without the athlete saying yes to replacing it. With `ask_none`, it is not saved.
2. When `highest_heart_rate_held_5_s` finds a value higher than the maximum in
   effect, the maximum in effect is too low, unless the reading is an error. `ath`
   offers the new value and shows where it came from.
3. A device setting is written under D303. See question 4 for how it should treat a
   tested or set maximum.

### 7.4 What an app shows

Show the number, the date, and how it was found, in words:

| Basis | Example wording |
|---|---|
| `test` | "192 bpm, from your hill test on 12 October." |
| `recorded` | "At least 188 bpm, from your 5 km race on 3 November." |
| `device` | "190 bpm, your watch's setting. Your watch may have set it from your age." |
| `set` | "191 bpm, set by you on 1 September." |
| `model` | "Estimated at 183 bpm from your age. Most people's true maximum is within about 10 bpm of this. A hard effort you record will replace it." |

When zones use a `model` value, the zone answer says so in the same sentence. An app
never shows a formula estimate as "your maximum heart rate" without the word
"estimated".

## 8. Exact arithmetic

### 8.1 `age_formula_208_minus_0_7_age`

Inputs: the date of the estimate, and `birth_year` from the latest `athlete_profile`
revision known on that date.

1. Age in whole years is the year of the date minus `birth_year`. The record holds
   only the birth year, so this can be one year too high. One year is 0.7 bpm.
2. Work in tenths of a bpm with whole numbers, so no rounding error from decimals
   creeps in: `tenths = 2080 − 7 × age`.
3. Round to the nearest whole bpm, with halves rounded up:
   `bpm = (tenths + 5) div 10`.
4. Report `typical_error_bpm: 10`, from the source study.

Refusals:

- No `birth_year`: the result lists `missing: ["birth_year"]`. Nothing is guessed.
- Age below 18 or above 80: refused with reason `age_outside_source_range`. The
  source studies tested adults, and few people over 80.

Result fields: `maximum_heart_rate_bpm`, `age_years`, `typical_error_bpm`.

### 8.2 `highest_heart_rate_held_5_s`

Inputs: the date of the estimate, an optional `sport`, and every heart-rate recording
(and every older workout's `heart_rate_samples`) from workouts that start in the 365
days up to and including that date. With the date 2026-11-27, that is workouts
starting from 2025-11-27 through 2026-11-27.

Fixed settings: hold 5 s, largest gap 5 s, readings counted only from 30 to 250 bpm,
step-rate match within 2.

For each workout:

1. Sort readings by time. Drop readings below 30 or above 250 bpm.
2. For each reading k, find the first later reading m whose time is at least 5 s
   after reading k. If no such reading exists, or any gap between neighbouring
   readings from k to m is over 5 s, reading k starts no run.
3. Otherwise readings k to m are a run. Its held value is the lowest reading in it.
4. For a running workout with a step-rate recording: for each reading in the run,
   take the step-rate reading nearest in time, within 2 s. If every reading in the
   run has one, and every one is within 2 of the heart rate, leave the run out and
   list it under `excluded`.
5. The workout's held value is the highest held value of its runs that are left.

The answer is the highest held value across workouts. A tie goes to the latest
workout. If no workout has a run, the result lists
`missing: ["held_heart_rate_readings"]`.

Result fields: `maximum_heart_rate_bpm` (the held value), `lower_bound: true`,
`found_in` (workout record ID and revision, recording record ID and revision, time
into the workout in seconds, sport), `highest_single_reading_bpm`,
`workouts_read`, `workouts_with_runs`, `excluded` (each with the workout, time,
value, and reason `matches_step_rate`), `period_start`, `period_end`.

## 9. Worked examples

These are written so a test can check them. The exact command shape for calculations
that read many records is set during the build.

### 9.1 Age formula

| Case | `birth_year` | Date | Age | Tenths | Result |
|---|---:|---|---:|---:|---|
| A | 1990 | 2026-11-27 | 36 | 2080 − 252 = 1828 | `maximum_heart_rate_bpm: 183`, `age_years: 36`, `typical_error_bpm: 10` |
| B (half rounds up) | 1991 | 2026-11-27 | 35 | 2080 − 245 = 1835 | `maximum_heart_rate_bpm: 184`, `age_years: 35` |
| C | none | 2026-11-27 | | | `missing: ["birth_year"]` |
| D | 2009 | 2026-11-27 | 17 | | refused, `age_outside_source_range` |
| E | 1946 | 2026-11-27 | 80 | 2080 − 560 = 1520 | `maximum_heart_rate_bpm: 152` |
| F | 1945 | 2026-11-27 | 81 | | refused, `age_outside_source_range` |

### 9.2 Highest heart rate held for 5 seconds

Date 2026-11-27. All workouts are running. Times are seconds into the workout.

**Workout 1**, 2026-10-01, one reading a second, no step-rate recording:

| Time | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| bpm | 170 | 172 | 175 | 201 | 176 | 178 | 180 | 181 | 182 | 182 | 181 | 179 | 177 |

Runs are 6 readings long (0–5, 1–6, and so on). Their held values are 170, 172, 175,
176, 176, 178, 179, 177. The reading of 201 at 3 s is a spike. It never lasts
5 seconds. Workout 1's held value is **179**, from the run starting at 6 s.

**Workout 2**, 2026-11-10, no step-rate recording:

| Time | 0 | 1 | 2 | 3 | 10 | 11 | 12 | 13 | 14 | 15 |
|---|---|---|---|---|---|---|---|---|---|---|
| bpm | 190 | 190 | 190 | 190 | 185 | 185 | 185 | 185 | 185 | 185 |

Runs starting at 0–3 s would cross the 7-second gap from 3 s to 10 s, so they are not
runs. The run from 10 s to 15 s holds 185. Workout 2's held value is **185**, from
the run starting at 10 s.

**Workout 3**, 2026-11-20, one heart-rate reading and one step-rate reading a second:

| Time | 0 | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|---|
| bpm | 188 | 188 | 188 | 188 | 188 | 188 |
| steps/min | 188 | 187 | 188 | 189 | 188 | 188 |

The only run (0–5 s) holds 188, but every reading is within 2 of the step rate. It is
left out and listed. Workout 3 has no run left.

**Workout 4**, 2025-06-01, 10 readings of 195 bpm a second apart. It starts before
2025-11-27, so it is not read.

Expected result:

```json
{
  "maximum_heart_rate_bpm": 185,
  "lower_bound": true,
  "found_in": { "workout": "workout-2", "time_s": 10, "sport": "running" },
  "highest_single_reading_bpm": 201,
  "workouts_read": 3,
  "workouts_with_runs": 2,
  "excluded": [ { "workout": "workout-3", "time_s": 0, "value_bpm": 188, "reason": "matches_step_rate" } ],
  "period_start": "2025-11-27",
  "period_end": "2026-11-27"
}
```

A test with Workout 2 removed returns 179 from Workout 1. A test with only Workout 3
and Workout 4 returns `missing: ["held_heart_rate_readings"]` and still lists the
excluded run.

## 10. Follow-up questions

The tool skill asks these when a maximum heart rate is needed and none is in effect,
one at a time, and each can be skipped (D298).

1. "Do you know your maximum heart rate from a test or a race? If so, what was it,
   and when?" A number with a test or race in the record is saved with `basis: test`.
   A number alone is saved with `basis: set` and `method: stated_value`.
2. If not, and the athlete has heart-rate recordings: `ath` runs
   `highest_heart_rate_held_5_s` and asks: "The highest heart rate you held for 5
   seconds in the last year was 185 bpm, 10 seconds into your run on 10 November. Was
   that a near all-out effort, such as a race finish or a very hard interval?" Yes
   saves it with `basis: recorded`. No or skipped saves nothing. The answer still
   says "your maximum is at least 185 bpm".
3. If neither: "I can estimate your maximum from your age. It is often about 10 bpm
   off, which moves every zone. Do you want an estimate for now?" Yes saves it with
   `basis: model`. No or skipped leaves the maximum empty, and the zone answer says it
   is missing.

With `ask_none`, an agent may save question 1's stated number if the athlete gave it
in the conversation. It does not save a recorded value or a formula estimate without
a yes, because either would set every zone from an unconfirmed number.

## 11. What changes in D172 and related decisions

A new decision in the 3.0.0 decisions file would say:

- `ath` may work out a maximum heart rate from age with
  `age_formula_208_minus_0_7_age`, only when the athlete asks or agrees. It is saved
  as an `intensity_reference` with `basis: model`. This amends D172.
- Zone and load calculations read the maximum only from `intensity_reference`. They
  never fall back to a formula. A missing maximum is reported as missing. This keeps
  D172's rule.
- A workout's peak is still not the athlete's maximum (D172, D301). The new
  `highest_heart_rate_held_5_s` method finds a held value across a year of workouts.
  It becomes a maximum only after the athlete confirms the effort.
- The existing heart-rate zones skill says "never estimates it from age". The new
  operation's skill says the maximum may be a labelled age estimate, and that the
  answer then says so. The old operation and its skill text stay as they are (D230).

## 12. Sources

- Robergs RA, Landwehr R. The surprising history of the "HRmax = 220 − age"
  equation. *Journal of Exercise Physiology Online* 2002;5(2):1–10.
  <https://www.asep.org/asep/asep/May2002JEPonline.html>
- Tanaka H, Monahan KD, Seals DR. Age-predicted maximal heart rate revisited.
  *Journal of the American College of Cardiology* 2001;37(1):153–156.
  <https://pubmed.ncbi.nlm.nih.gov/11153730/>
- Gellish RL, Goslin BR, Olson RE, et al. Longitudinal modeling of the relationship
  between age and maximal heart rate. *Medicine & Science in Sports & Exercise*
  2007;39(5):822–829. <https://pubmed.ncbi.nlm.nih.gov/17468581/>
- Nes BM, Janszky I, Wisløff U, et al. Age-predicted maximal heart rate in healthy
  subjects: the HUNT Fitness Study. *Scandinavian Journal of Medicine & Science in
  Sports* 2013;23(6):697–704. <https://pubmed.ncbi.nlm.nih.gov/22376273/>
- Gulati M, Shaw LJ, Thisted RA, et al. Heart rate response to exercise stress
  testing in asymptomatic women: the St. James Women Take Heart Project.
  *Circulation* 2010;122(2):130–137. <https://pubmed.ncbi.nlm.nih.gov/20585008/>
- Shookster D, Lindsey B, Cortes N, Martin JR. Accuracy of commonly used
  age-predicted maximal heart rate equations. *International Journal of Exercise
  Science* 2020;13(7):1242–1250. <https://pmc.ncbi.nlm.nih.gov/articles/PMC7523886/>
- Whyte GP, George K, Shave R, Middleton N, Nevill AM. Training induced changes in
  maximum heart rate. *International Journal of Sports Medicine* 2008;29(2):129–133.
  <https://doi.org/10.1055/s-2007-965783>
- Semin K, Stahlnecker AC, Heelan K, et al. Discrepancy between training,
  competition and laboratory measures of maximum heart rate in NCAA division 2
  distance runners. *Journal of Sports Science and Medicine* 2008;7:455–460.
  <https://www.jssm.org/jssm-07-455.xml-Fulltext>
- Meyer T, Welter JP, Scharhag J, et al. Maximal oxygen uptake during field running
  does not exceed that measured during treadmill exercise. *European Journal of
  Applied Physiology* 2003;88:387–389. <https://doi.org/10.1007/s00421-002-0718-x>
- Price S, Wiecha S, Cieśliński I, et al. Differences between treadmill and cycle
  ergometer cardiopulmonary exercise testing results in triathletes and their
  association with body composition and body mass index. *International Journal of
  Environmental Research and Public Health* 2022;19(6).
  <https://pmc.ncbi.nlm.nih.gov/articles/PMC8955092/>
- Brahler CJ, Blank SE. VersaClimbing elicits higher VO2max than does treadmill
  running or rowing ergometry. *Medicine & Science in Sports & Exercise*
  1995;27(2):249–254. <https://pubmed.ncbi.nlm.nih.gov/7723649/>
- Bent B, Goldstein BA, Kibbe WA, Dunn JP. Investigating sources of inaccuracy in
  wearable optical heart rate sensors. *npj Digital Medicine* 2020;3:18.
  <https://pubmed.ncbi.nlm.nih.gov/32047863/>
- Gillinov S, Etiwy M, Wang R, et al. Variable accuracy of wearable heart rate
  monitors during aerobic exercise. *Medicine & Science in Sports & Exercise*
  2017;49(8):1697–1703. <https://pubmed.ncbi.nlm.nih.gov/28709155/>
- Thompson PD, Franklin BA, Balady GJ, et al. Exercise and acute cardiovascular
  events: placing the risks into perspective. *Circulation* 2007;115(17):2358–2368.
  <https://pubmed.ncbi.nlm.nih.gov/17468391/>
- Riebe D, Franklin BA, Thompson PD, et al. Updating ACSM's recommendations for
  exercise preparticipation health screening. *Medicine & Science in Sports &
  Exercise* 2015;47(11):2473–2479. <https://doi.org/10.1249/MSS.0000000000000664>

Limits of this study: most papers were read from their abstracts and published
tables, not full texts. The 1971 origin of 220 − age is described from the 2002
review. The 209.3 − 0.72 × age line and its errors come from the 2020 comparison.
No source was found that says how many workouts make a recorded peak reliable, or
that measures dry-strap false highs. The swimming difference was not checked.

## 13. Questions for the maintainer

1. **What basis does a held value from training data get?**
   - (a) A new basis, `recorded`. Pick: it says plainly that the value came from the
     athlete's own recordings and was not a planned test.
   - (b) `test`, with the workout as evidence. Simpler, but it calls an ordinary run
     a test.
   - (c) `model`. Wrong: no formula produced it.
2. **Which age formulas does `ath` ship arithmetic for?**
   - (a) Only 208 − 0.7 × age. Pick: largest source population, as good as any in
     outside testing, one estimate to explain.
   - (b) Also 220 − age, for people who expect it. It has no research basis.
   - (c) None. Keeps D172 as it is, but leaves athletes with no labelled starting
     value.
3. **With `ask_none`, may an agent save a formula estimate or a recorded value
   without a yes?**
   - (a) No. Pick: every zone would rest on an unconfirmed number, and the zone answer
     already says when the maximum is missing.
   - (b) Yes, labelled by its basis and method, as D298 allows for assumptions.
4. **Should a device's maximum heart rate setting take effect over a tested or set
   maximum?** D303 writes a device value when it changes, and the newest value wins.
   Devices often set the maximum from 220 − age.
   - (a) Write the device value only when no `test`, `recorded`, or `set` maximum is in
     effect. Otherwise report the difference. Pick: it stops a factory default
     replacing a lab test.
   - (b) Keep D303 as it is: newest wins.
5. **How long must a value be held?**
   - (a) 5 seconds. Pick: rejects one-to-three-reading spikes and keeps most of the
     true peak.
   - (b) 10 or 30 seconds. Fewer errors, lower values.
   - (c) The single highest reading. Too easily an error.
6. **Should `highest_heart_rate_held_5_s` leave out runs that match the running step
   rate?**
   - (a) Yes, and list each one in `excluded`. Pick: cadence lock is a known optical
     error, and listing keeps nothing hidden.
   - (b) No. Simpler, but a locked sensor can become the maximum.
7. **When a workout's sport has no maximum of its own, may the new zone and load
   operations use the maximum with no sport?**
   - (a) Yes, and say which one was used. Pick: most athletes have one maximum, and a
     cycling-only value is rare.
   - (b) No, refuse. Strict, but most rides would get no zones.
8. **What age range does the age formula accept?**
   - (a) 18 to 80. Pick: matches the adults the source studies tested.
   - (b) Any age, with a warning.
