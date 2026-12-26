# Athletic Standard

Athletic Standard keeps an athlete's training and recovery data in one open file on
their own computer. It brings workouts, benchmark results, sleep, and device readings
together in that file, and each record says where it came from. An AI agent reads the
record through the `ath` command, and developers build apps on the same record.

Athletic Standard is free and open source. Local use needs no account and no internet
connection. It keeps what a device measured apart from what the athlete reports: a
measured record names the device or service it came from, and an athlete's own report
cannot. Athletic Standard is not an app, not a coach, and not medical advice.

The record holds health data, and `ath` does not encrypt it. Turn on your computer's
disk encryption.

## Install

With Node.js 22 or newer:

```sh
npm install -g athleticstandard
```

`ath` runs on macOS with Apple silicon, and on 64-bit Windows and Linux. To install
without Node.js, download the file for your system from the
[releases page](https://github.com/mwhitham/ath/releases/latest).
[Install Athletic Standard](https://ath.fit/docs/guides/basics/install) gives the
steps for each system.

## Connect an AI agent

The connector needs the next npm release. For now, use the
[preview instructions](https://github.com/mwhitham/ath/pull/96).

Once released, ask Codex or Claude Code to run this command on a Mac with
Apple silicon or an x64 Linux computer.

```sh
npx -y athleticstandard@latest mcp install
```

Start a new chat and ask “What workouts can you see?” Choose the demo or
your own record in your browser. You decide what to share.
[Connect an AI app](https://ath.fit/docs/guides/ai/connect-an-ai-app)
explains what the installer needs and how to stop sharing.

## Start

Open a terminal in a new folder, such as `my-training`. Then create your record, add
an Apple Health export, and see what the record holds:

```sh
ath init
ath import ~/Downloads/export.zip
ath stats
```

`ath init` creates the record, a file called `athlete.ath.sqlite`, and asks three
optional questions. `ath import` shows what it would add and changes nothing. Run it
again with `--yes` to save. The
[quickstart](https://ath.fit/docs/start/quickstart) walks through each step with an
invented export.

## Docs

The docs are at [ath.fit/docs](https://ath.fit/docs). A switch at the top chooses one
of two sides:

- [For athletes](https://ath.fit/docs/start/quickstart): keep your own record with
  `ath` and an AI agent, add data from your devices, and share part of it with a
  coach.
- [For developers](https://ath.fit/docs/developers/start/quickstart): build apps with
  the JavaScript package, the iPhone and Android library, or `ath-host`, the optional
  program that serves records to coaches and apps.

Every command has its own page in the
[command reference](https://ath.fit/docs/cli).

## Contribute

Read [CONTRIBUTING.md](CONTRIBUTING.md) and
[How to contribute](https://ath.fit/docs/project/contribute/how-to-contribute). Never
commit real health data. Tests and examples use invented data only.

## License

MIT License. See [LICENSE](LICENSE). Copyright 2026 Athletic Standard contributors.
