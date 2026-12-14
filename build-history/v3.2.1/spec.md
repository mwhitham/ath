# Athletic Standard 3.2.1 — a packaging fix for the Android library, a fix for the hidden key prompt, and plain-English command help

Status: **built; not released.** The decisions are D364–D368 in
[decisions.md](decisions.md). Progress is in [progress.md](progress.md).

Version 3.2.1 is a packaging fix. 3.2.0 was released on 8 December 2026, but its
Android library was never published. No Maven Central credential was set at the time.
When the upload ran later, Maven Central refused the library's POM, the file that
describes it to Maven, because the POM named no developers (D367).

3.2.1 also fixes the hidden key prompt on macOS and Linux. In 3.2.0 the prompt froze
in a real terminal. The section [The hidden key prompt](#the-hidden-key-prompt) says
why and what changed.

3.2.1 rewrites the help of every `ath` command in plain English, for the new docs
site (D368). Only words change.

## What 3.2.1 is

- The Android library's POM names its developers. The Maven name stays
  `ai.athleticstandard:athleticstandard`, and 3.2.1 is its first published version
  (D367).
- `mobile/scripts/stage-android.sh` fails when the POM lacks a field Maven Central
  requires. A branch run of the release workflow runs it, so the error that 3.2.0 met
  after its release now fails before one (D367).
- The software version is 3.2.1 in every program and package: `ath`, `ath-host`, the
  crates, the npm package, the Swift package, and the Android library (D366).
- The guides install the Swift package and the Android library at 3.2.1.
- The hidden key prompt works on macOS and Linux. It reads the standard input the
  command already holds, Ctrl-C ends it, and the terminal settings always come back.
- The help of every `ath` command is written in plain English, for a reader who has
  never used Athletic Standard. `ath --help` lists the commands in the six groups of
  the docs menu (D368). [appendix/cli-changes.md](appendix/cli-changes.md) lists each
  change.

## What 3.2.1 is not

- It is not a format change. The record format version stays 3.2.0. New records,
  packages, and databases declare `athleticstandard_version` 3.2.0, and the JSON
  Schemas stay in `schema/3.2.0/` (D366).
- It has no migration step. A 3.2.0 database opens in 3.2.1 with no upgrade, and a
  database that 3.2.1 creates opens in 3.2.0.
- It adds no command, option, record type, field, calculation, skill, or host API
  operation. Apart from the hidden key prompt fix, it changes no command's options or
  behavior. The help rewrite changes only the help's words and the order of its
  groups. Error messages, previews, and reports keep their 3.2.0 words (D368). Two
  texts that named the removed `docs/hosting.md` now name the guide's address on the
  docs site: the `ath-host restore` refusal in remote mode, and the description in
  `schema/3.2.0/host-api.json`.
- The hidden key prompt fix changes no message: the prompt, its refusal
  `nothing was saved.`, and its exit status are the ones 3.2.0 described. A host
  still reports record format 3.2.0.

D366 lists which version each program, package, and file reports.

The docs decisions D364 and D365 are recorded in this folder too, because they were
made after 3.2.0 was released. Their study is
[appendix/docs-study.md](appendix/docs-study.md). They change no program except the
command help, which D368 rewrites under their rules, because the command pages of
the docs site are built from it.

## The hidden key prompt

In 3.2.0 every hidden key prompt froze in a real terminal on macOS and Linux. Typing
did not show, Ctrl-C did nothing, and the person had to close the window. The prompt
asks for a key in these commands:

- `ath key set`;
- `ath connect garmin`, when `GARMIN_PERSONAL_API_KEY` is not set;
- `ath connect` for each provider that asks for a client secret: Polar, WHOOP,
  Withings, Ultrahuman, and Google Health.

The cause was a second lock of standard input. `ath` locks standard input once, for
the whole command. The prompt then called `std::io::stdin().lock()` again on the same
thread. Rust's standard input lock cannot be taken twice by one thread, so the
prompt waited for itself. It had already run `stty raw -echo`, which turns off echo
and the terminal's Ctrl-C signal, so nothing the person typed could end the wait. The
tests did not find it, because they replace the prompt with a function that returns a
key.

In 3.2.1 the prompt reads the standard input that the command already holds. Every
other question reads that input when it is a terminal, and its terminal is the one
whose echo the prompt turns off. The controlling terminal, `/dev/tty`, was not used.
It can be a different terminal from standard input. In most pseudoterminal tests
`ath` has no controlling terminal of its own, so `/dev/tty` would open the terminal
the tests were started from.

On macOS and Linux the prompt now works like this:

- It turns off echo and line editing before it writes the question, so nothing typed
  after the question shows. It leaves the terminal's Ctrl-C signal on.
- Ctrl-C, Ctrl-Backslash, a closed terminal window, and a request to stop end the
  prompt.
  The terminal settings are put back first. Then the command refuses with
  `nothing was saved.` and exit status 1. A signal that was ignored when `ath`
  started stays ignored.
- A second such signal puts the settings back and ends the program with that signal.
  This covers a read that did not return.
- Ctrl-Z does nothing while the prompt waits, because a stopped program would leave
  echo off.
- The settings come back on every path: a typed key, an error, or a signal.

`ath` reads and sets the terminal settings and catches the signals with the system
calls, through the `libc` crate, instead of running `stty`. Only the command line
uses it, on macOS and Linux. The Windows prompt is unchanged: PowerShell reads the key
from the console with masked echo.

Two tests in `tests/cli_terminal.rs` run the real `ath` on a pseudoterminal, a
terminal that a test controls. A shell owns it as its controlling terminal, as a
person's shell does, so the terminal turns Ctrl-C into a signal.

- One types an invented Garmin key at `ath connect garmin`. It checks that echo is off
  while the prompt waits, that the key reaches a fake Garmin and never shows, that the
  command finishes, and that the terminal settings match those from before.
- One types part of a key at `ath key set vercel`, then presses Ctrl-C. It checks that
  the terminal turns Ctrl-C into a signal while the prompt waits, that the command
  refuses with `nothing was saved.`, and that the terminal settings match those from
  before.

Both tests time out when the second lock is put back.

## Release

3.2.1 is released from `main` after this branch merges, through the usual process:
`release-commands.yml` and `release-cross-platform.yml` (D225, D251, D252, D332). The
maintainer then publishes the Maven deployment and runs `release-mobile-packages.yml`
to check both public installs.
