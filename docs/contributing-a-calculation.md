# Contributing a calculation

A calculation turns records into numbers. It ships in four parts, and each part is
required (D309):

1. **Arithmetic** in `src/calculate/`, under an operation name that says what it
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
  result, as `src/calculate/thresholds.rs` and `workout_ops.rs` do. Reading the
  database is separate (`recorded_inputs.rs`, `window.rs`). This keeps the
  arithmetic testable without a database, and lets the WebAssembly build run it
  (D312).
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

## 3. The skill file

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

## 4. The worked example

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

## 5. Results a person may save

`ath apply --save` previews the `calculation_result` a run would save, and `--save
--yes` saves it. Every number in the result becomes a `{name, value, unit}`, with
the unit read from its name in `src/calculate/mod.rs` (`unit_of`). Give a new
result field a name whose unit that function knows, or add it there. A method that
offers intensity references lists them in `references_to_save`, with what a person
must confirm first.

## 6. Checks

The four checks in [AGENTS.md](../AGENTS.md) must pass. Run
`ATH_WRITE_GENERATED=1 cargo test --test generated` when a command changes. Use
invented data only.
