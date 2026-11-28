# What goes in the record

Use this guide when someone asks for a new kind of data. It turns earlier
decisions into an ordered set of questions. The decisions stay the source of
truth, and each rule names its D-number. A rule marked **proposed** has no
D-number yet. It needs one before it binds.

The short version: the record holds facts and plain shapes that many people need
to read the same way. Methods, coaching judgment, and one sport's details live in
skills and extensions.

## 1. Is it a measurement, the athlete's own words, or advice?

Decide this first. It fixes who can write the data and what it must carry.

| Class | What it is | It must carry | Who writes it |
|---|---|---|---|
| Measured | A value from a device, file, or service | A `source` | Imports and the athlete, through a source |
| Athlete report | What the athlete says about themselves | No source. It cannot claim one. | The athlete |
| Authored | Advice, plans, goals, estimates, and calculation results | An author and the exact evidence it used | The athlete, a coach, an agent, or a tool |

This is the two-tier wall: measured records and athlete reports never mix. A
coach or agent writes authored records only (D228, D255). A value that a model or
a person estimates is authored, even when it looks like a measurement.

## 2. Do athletes in different sports need it, with the same meaning?

The record serves functional fitness, CrossFit, HYROX, running, cycling, rowing,
swimming, and strength athletes. A field belongs in the record only when its
meaning holds across those sports.

- Sport is a field on a record. It is never its own record type.
- When an idea is general but some of its details are not, split it. The general
  part goes in the record. The sport's details go in an extension (D245).

Example: "a value that training intensity is set against" is general. It is
threshold power for a cyclist, threshold pace for a runner, and a one-rep max for
a lifter. A model's name for one point on a cyclist's power curve is not general.

## 3. Is it a fact, or a method?

The record stores facts and the names of methods. Arithmetic lives in
calculation skills, and coaching judgment lives in coaching skills (D228). The
record is not a coach, so it never requires one method: no single load model,
threshold test, or zone system.

- A number that came from a test or a model says which method produced it, as
  text from an open list.
- A changed method gets a new name. The old name keeps its old arithmetic (D230).

A quick test: if two good coaches would work the number out differently, the
working-out is a method. Store the result and the method's name, not the
formula.

Method-specific values and targets are welcome when they name their method.
Several methods can sit side by side in one record. Skills supply the
arithmetic: `ath` runs the methods built into it, and an outside tool runs its
own and saves the result under its method's name. An app that does not know a
method shows the value as written and does not act on it.

Accuracy comes before convenience. **Proposed** (amends D158): a calculation
reads every record it needs, not only the one it was run on. For example,
heart-rate zones need the workout and the athlete's maximum heart rate on that
date. The result lists each record and revision it read, so anyone can check it
and repeat it. Put a value where it belongs, not where one calculation can reach
it most easily. That shortcut is how an athlete-level maximum heart rate ended
up on each workout (D172).

## 4. Is its meaning already settled?

An extension becomes an official field only after repeated use, stable meaning
across builders, clear tier rules, and a separately approved format change
(D118). One builder's proposal is not enough on its own.

**Proposed:** independent tools and file formats count as evidence of settled
meaning. If Garmin's FIT format, Apple's workout format, and other training
platforms already store an idea the same way, its meaning is settled even before
several Athletic Standard builders use it. An idea only one product or method
uses stays an extension until others adopt it.

## 5. Can it extend a record that already exists?

Add optional fields to an existing record when the meaning fits.

**Proposed:** add a new record type only when the thing has its own identity and
history: it is created, corrected, withdrawn, or erased on its own. A new record
type costs more, because the `records` table lists every record type in a CHECK
constraint, and changing that list rebuilds the table in a migration.

## 6. Point at other records. Don't copy them.

A record that depends on another names the exact revision it used: a
`record_id` and a `revision`. A copied value goes stale and hides where it came
from. Erasure follows these references, so erasing a record also erases what was
built from it (D107).

Copy a value only when the copy is itself the fact, such as the number of watts
a device was told to hold.

## 7. One unit for each quantity

Each quantity has one standard unit: watts, beats per minute, metres per second,
kilograms, metres. How a value is displayed is the app's choice. Pace is a way to
display speed.

Different statistics stay separate, even when they share a name. SDNN and RMSSD
are both heart-rate variability, and they never share a baseline (D22).

## 8. What does it cost to carry?

- **Size.** Second-by-second recordings are kept, not dropped or averaged away
  (D25). Choose a storage form that fits their size: one database record for
  each reading costs about 1.9 KB in the current schema. Original files are
  attachments named by SHA-256, never database values (D259).
- **Privacy.** Location, health conditions, and device details are sensitive.
  Every new field must work with export and erasure (D107).
- **Every copy of the program.** A new field must be validated in Rust, written
  to JSON Schema, and mirrored in the JavaScript compatibility schemas (D209,
  D219).

## 9. Which version does it need?

A minor version only adds optional fields. A patch adds none (SPEC.md section
13, D96). The exceptions are recorded (D227, D254).

**Proposed:** a new record type or a new value in an existing list also counts
as a minor change. A new migration step is named in the decision record, so
people who run their own databases know to upgrade.

## 10. What must we ask the athlete?

A record is only as good as its inputs. For every field, decide where the value
comes from:

- **Measured data shows it.** Fill it in from the record, and say so in the
  preview. Examples: today's date, a unit conversion, the workout logged today.
- **The athlete's saved preferences answer it.** Use the default they chose,
  such as "when I row, it's on a rowing machine", and label the value as coming
  from that default.
- **Nothing in the record shows it.** Ask the athlete. Ask one question at a
  time, in plain words. A maximum heart rate is not guessed from age (D172).

Never guess silently. **Proposed:** if the athlete chose not to be asked, an
agent may assume from context, and the value is labelled as assumed. Anyone
reading the record can then tell an assumption from a fact. `unknown` is the
last resort, used only when nothing else applies.

Keep the questions few. Ask only for answers that change what gets saved.

- Say how many questions there are before asking the first one.
- Let the athlete skip any question, or all of them. A skipped answer leaves the
  field empty. It is never filled with a guess.
- Later, a preference learned from the conversation, such as "don't ask me about
  equipment", can turn a question off.

The athlete sees a preview before anything is saved (the `ath log --json`, then
`--yes`, pattern).

**Proposed:** each new record type lists its follow-up questions in the tool
skill (`skills/athletic-standard/`). Example: "I just did a 405 lb back squat
one-rep max" needs two answers that no measurement shows. Was it one full rep?
Should it be the value that percentages are planned from?

## 11. What is it called?

A name is part of the format. Readers match on it, so a careless name is a bug.

1. **One idea, one name, everywhere.** Before naming a field, search the record
   for an existing name for the same idea, and reuse it.
2. **Different ideas get different names, even when they look alike.** A
   planned session's `blocks` nest and repeat. A workout's `segments` are flat
   pieces measured by a device. They are different shapes, so they have
   different names. Garmin's FIT format also separates workout steps from
   activity laps.
3. **A plan and its result share names when they describe the same pieces.**
   An event's `segments` and its result's `segments` use the same `label`
   values, so the two can be matched.
4. **Prefixes say how sure the value is.** `planned_` is what the athlete is
   told to do. `expected_` is a forecast that nobody controls. No prefix means a
   fact.
5. **Authored records use `title`.** `label` is a key that software matches on.
   `name` is a name that a source or a person supplied, such as a device's
   workout name.
6. **Every number field ends in its unit**, such as `_s`, `_m`, `_kg`, `_kj`,
   `_c`, or `_pct`.
7. **No brand names.** Field names, value lists, and the method names `ath`
   ships describe what a thing is, not whose product made it popular. Write
   `work_capacity_above_threshold`, not a product's trade name for it. A value a
   source supplies keeps the source's own label where the record already stores
   source labels.

## Before it is in the record: extensions

Builders can write their own data now without waiting for a release (D118).

- The key is a reverse-DNS name the builder owns, such as
  `org.example/threshold`. There is nothing to register.
- An extension sits on an existing record and has that record's class. It cannot
  add a source to an athlete report.
- Size limits apply: 16 KB per value, 64 KB per record, 32 keys, 256 items in an
  array, and 8 levels of nesting (`core/src/model/extensions.rs`).
- Use the field names planned for the record, so that switching over later only
  copies values. Earlier records keep their extension values in their history.
