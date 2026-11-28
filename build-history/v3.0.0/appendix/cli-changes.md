# Command-line changes in 3.0.0

This file lists every deliberate difference between the 2.1.3 command line and
3.0.0. Anything not listed here keeps its 2.1.3 words, output, and exit status.
The 2.1.2 changes are in [the 2.1.2 list](../../v2.1.2/appendix/cli-changes.md).

## 1. `ath log` asks follow-up questions (spec section 8, D297, D298)

`ath log` reads two more kinds of plain text: a lift with a one-rep maximum, such
as `405 lb back squat one-rep max`, and an injury or illness, such as `left knee pain
since Tuesday`. A structured workout that names a sport and no machine is filled from
the athlete's saved default, or asked. Each open question appears in the `--json`
preview under `questions`, with `question_count`; answered and assumed ones appear
under `answered`, and ones the athlete's preference leaves out under `not_asked`.
The text preview lists them after the records. At a terminal, `ath log` says how
many questions there are and asks each one; Enter skips it.

Two repeatable options answer them: `--answer <question>=<answer>`, and, for an
assumable question when the athlete chose `ask_none`, `--assume
<question>=<answer>`. An answer to a question that does not exist, or a value it does
not accept, is refused and nothing is written. Every other plain-text entry and every
2.1.0 log case keeps its output: `tests/log_golden.rs` and `tests/cli_golden.rs`.
Tests: `tests/log_follow_up.rs`, `tests/cli_terminal.rs`, and `tests/cli_inventory.rs`.

## 2. `ath correct` drops two retired workout fields (D301)

A correction of a workout that holds `maximum_heart_rate_bpm` or
`resting_heart_rate_bpm` drops them. The preview lists them under `dropped_fields`
and offers the maximum as an intensity reference. Test: `tests/cli_edit.rs`.

## 3. Lists of every record type name the five 3.0.0 types

A message that lists every record type, such as the refusal of an unknown type in
`ath records list --type`, ends with `intensity_reference`, `event`, `approval`,
`calculation_result`, and `device_recording`. The export manifest counts all 29
types. `ath records list` gives each of the five a short summary, such as
`threshold_power 250W` or `power from 2026-08-10T17:25:00.000Z, 139 readings`.

## 4. `ath recordings` reads device recordings (spec section 4.7, D305)

`ath recordings <recording-id>` prints a recording's readings, each at its instant:
the recording's `start_at` plus the reading's offset. `--from` and `--to` keep the
readings inside a range, and `--revision` reads an earlier revision, so the readings
before a correction can still be read. Without a recording ID, `--quantity`,
`--from`, and `--to` read one quantity across every current recording with the
documented range query, which reads only the blocks that touch the range. `--limit`
caps the readings (default 100,000), and the output says when it stopped early.
`--json` gives the same readings as structured output. The root help lists the
command after `ath series`; every other help text and probe keeps its words. Tests:
`tests/recordings.rs`, `tests/cli_inventory.rs`, and `tests/cli_executable.rs`.
