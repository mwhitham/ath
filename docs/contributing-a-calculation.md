# Contributing a calculation

A calculation turns records into numbers. It ships in four parts, and each part is
required (D309):

1. **Arithmetic** in `core/` or `src/calculate/` (section 2), under an operation name that says what it
   does and names no brand, such as `critical_power_linear_work_time`.
2. **A skill file**, `skills/<name>/SKILL.md`, with `metadata.kind: calculation` and
   an `ath-calculation` block that names the operation and its settings.
3. **Tests**, including a worked example the skill file prints and
   `tests/skill_examples.rs` runs.
4. **A decision** in the current version's `build-history/*/decisions.md` with the
   method's published sources. A long study goes in `appendix/` and is linked from
   the decision.

The rest of this guide says how to write each part.

## 1. Before writing code

- Read [what goes in the record](what-goes-in-the-record.md). A calculation reads
  records; it never adds a field so it can reach a value. If a value belongs to the
  athlete, such as a threshold or a maximum heart rate, it is an
  `intensity_reference`, and the calculation reads the one in effect (D302).
- Find the published method and its exact arithmetic. Write the arithmetic down
  with a worked example before any code, as the studies in
  `build-history/v3.0.0/appendix/` do. If the arithmetic needs a judgement the
  source does not make, such as how to treat a gap in the readings, state the rule
  in the study.
- Name what a person must confirm before a result is used, such as that efforts
  were maximal.

## 2. The arithmetic

- Put pure arithmetic in a function that takes plain values and returns a typed
  result. Reading the database is separate (`src/calculate/recorded_inputs.rs`,
  `src/calculate/window.rs`). This keeps the arithmetic testable without a
  database.
- Arithmetic that apps should run without `ath` goes in `core/`, as the threshold
  methods in `core/src/thresholds.rs` do. Only `core/` is in the WebAssembly build
  (D312); `wasm/` depends on nothing else. Arithmetic that reads one workout's
  recordings, such as `src/calculate/workout_ops.rs`, stays in `src/calculate/`
  and runs only in `ath`.
- Read every record the method needs, and list each record and revision read. A
  saved result cites all of them (D302, D308).
- Never guess an input. A missing input is listed in `missing`, and the result is
  null. An age formula or any other estimate is its own labelled operation.
- Recordings are read with the gap rule in `src/calculate/recorded.rs`: a reading
  holds until the next for at most `max_gap_s` seconds, a timer stop ends the hold,
  and a stored zero is a value.
- Round only the reported values. Keep percentages and comparisons on unrounded
  values.
- A changed method gets a new operation name. The old name keeps its arithmetic, so
  an edited skill file still gives the answer it gave before (D230).

## 3. Making `ath` know the operation

The skill file names an operation, and `ath apply` refuses a name it does not
know. Connect the name in these places.

A method on one record, such as `power-zones`:

- `src/calculate/definition.rs`: a variant of `OneRecordCalculation`, its name,
  and how its `use:` line and settings are read.
- `src/calculate/record.rs`: a variant of `OneRecordResult`, and the method in
  the lists that run and render each result.
- `src/calculate/recorded_inputs.rs`: which intensity references and recordings
  the method reads, which inputs it requires, and the call to the arithmetic.

A threshold method over a window of workouts, such as `critical-power`:

- `core/src/thresholds.rs`: the operation's name as a constant, in
  `THRESHOLD_OPERATIONS`, in the sport check and the parameter checks, and its
  function.
- `core/src/engine.rs`: the request the WebAssembly build answers for it, in
  `threshold`.
- `src/calculate/window.rs`: the list it belongs to (`FITS_POWER`, `FITS_SPEED`,
  or `TESTS`) and how its efforts or readings are read.

Skills are built into the program by `build.rs`, so run `cargo build` before
`ath apply <skill>` sees a new or changed skill.

## 4. The skill file

Copy the shape of an existing calculation skill, such as `skills/power-zones`. The
test in `tests/skill_examples.rs` checks it:

- Frontmatter: `name` equal to the folder, a `description` of 80 to 1,024
  characters that says when to use the skill and when not to, `license: MIT`, a
  `compatibility` line naming the minimum `ath` version, the `athleticstandard`
  package, and the command, and `metadata.version` and `metadata.kind`.
- The `## Before the first ath command` section, copied unchanged.
- `## Run it`, `## Method`, `## Reading the result`, `## Limits`, `## Worked
  example`, and `## Related`.
- The `ath-calculation` block. Its `name` is the skill name; `use` is the
  operation. A setting a person may change, such as a zone boundary, is a line in
  the block.

Add the skill to one group in `skills.sh.json`.

## 5. The worked example

A worked example is a `json ath-example` block. `tests/skill_examples.rs` writes
its records into a new database and runs the shipped file on them. The short forms
are listed at the top of `tests/calculation_support/mod.rs`: workouts, recordings
(`values`, `readings`, or `steady`), intensity references, planned sessions, and
measurements.

- `apply` names the record to run on. A threshold method that reads a window takes
  `set`, the parameters `ath apply --set` would pass.
- `result` is the whole expected result; `result_includes` names only the fields
  that matter, for a long result.
- Work the expected numbers out by hand or from the study, never by copying the
  program's output.

## 6. Results a person may save

`ath apply --save` previews the `calculation_result` a run would save, and `--save
--yes` saves it. Every number in the result becomes a `{name, value, unit}`, with
the unit read from its name in `src/calculate/mod.rs` (`unit_of`). Give a new
result field a name whose unit that function knows, or add it there. A method that
offers intensity references lists them in `references_to_save`, with what a person
must confirm first.

## 7. Checks

The four checks in [AGENTS.md](https://github.com/mwhitham/ath/blob/main/AGENTS.md) must pass. Run
`ATH_WRITE_GENERATED=1 cargo test --test generated` when a command changes. Use
invented data only.

A new skill is installed by `ath init` and `ath skill install`, so the comparison
with 2.1.0 output in `tests/cli_golden.rs` sees it. Add its name to
`SKILLS_ADDED_AFTER_2_1_0` there.
