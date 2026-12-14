# Command-line changes in 3.2.1

This file lists every deliberate difference between the 3.2.0 command line and
3.2.1. Anything not listed here keeps its 3.2.0 words, output, and exit status.
The 3.2.0 changes are in [the 3.2.0 list](../../v3.2.0/appendix/cli-changes.md).

## 1. The help is written in plain English (D368)

Every command's, argument's, and option's description in `src/cli/spec.rs`, and
every examples file in `src/cli/examples/`, is rewritten for a reader who has never
used Athletic Standard, under the writing rules of D364. `ath pull` was rewritten
first and set the style. Only words change. Every command, argument, option flag, default,
required option, and behavior stays as it was.

- The root description names the project Athletic Standard, under the naming rule of
  D364.
- The built-in `-h, --help` option says "show this help", and the implicit
  `help [command]` says "show the help for a command". Both said "display help for
  command".
- The help explains the words a reader meets in it, such as revision, source,
  package, provider, AI gateway, and benchmark.
- `ath key set <gateway>` names `garmin`, which it already accepted and which saves
  the Garmin Personal API key that `ath pull garmin --date` reads. Its help named
  only `vercel` and `openrouter`.
- `ath init --empty` and `ath import` said "v1 package". They now name what the
  code reads: a package that `ath export` wrote. `ath import` restores a package
  from version 2.0.0 or later (`IMPORTABLE_PACKAGE_VERSIONS` in
  `core/src/model/package.rs`), and its help says so.
- Every `--file` option outside `ath pull` names a "record file", so it cannot be
  read as one record.

Error messages, refusals, previews, reports, and the guide that `ath` prints with no
command keep their 3.2.0 words. The generated `skills/athletic-standard/references/cli.md`
and the command pages in `docs/cli/` follow the new words. Tests:
`tests/generated.rs`, `tests/cli_inventory.rs`, and `tests/cli_executable.rs`.

## 2. The help groups follow the docs menu (D365, D368)

`ath --help` lists the commands under six groups, in this order, and the docs menu
uses the same groups and order:

| Group | Commands |
|---|---|
| Set up | `init`, `skill`, `key`, `models` |
| Add your data | `import`, `connect`, `disconnect`, `pull`, `sync`, `log`, `link` |
| Look at your data | `stats`, `series`, `recordings`, `records`, `lookup`, `check` |
| Calculate and predict | `apply`, `calculate`, `predict`, `grade`, `backtest`, `share` |
| Fix your data | `correct`, `delete`, `erase`, `conflicts` |
| Share and back up | `export`, `host`, `migrate`, `repair` |

3.2.0 had four groups: Set up, Get your data in, Read your data, and Predict and
grade. The sections of `references/cli.md` follow the new order. No command is added
or removed.

## 3. Help text is checked by its shape (D368)

`tests/cli_inventory.rs` and `tests/cli_executable.rs` compared each help text byte
for byte with the 2.1.0 inventory, with each later change patched into the expected
text. They now check each help text's shape, through `tests/inventory_support/mod.rs`:

- For the root and each of the 32 commands in the inventory, the usage line, the
  argument names, the option flags, and the subcommand names must be the 2.1.0 ones
  plus the recorded later changes. Options and subcommands are compared as sorted
  lists, so the help groups can change their order.
- The recorded later changes are: `ath skill install [name...]` (2.1.2, change 1);
  `ath log --answer` and `--assume` (3.0.0, change 1); `ath apply --set`, `--save`,
  and `-y, --yes` (3.0.0, change 7); `ath recordings`, `ath lookup`, and `ath host`
  (3.0.0, changes 4, 8, and 9); `ath export --share` (3.2.0, change 1); and
  `ath pull [provider]` with `--all`, `--from`, `--to`, and `-y, --yes`, beside
  `ath connect`, `ath disconnect`, and `ath sync` (3.2.0, change 5).
- A test checks that the shape reader reads each 2.1.0 help text in the inventory
  as the inventory's own fields describe it.
- Seven of the 31 probes print help: `--help`, `-h`, `conflicts`, `records`,
  `conflicts help`, `conflicts help show`, and `records help list`. Each keeps its
  exit status and its other stream byte for byte, and its help must have the
  expected shape and match what `ath <command> --help` prints now. The other 24
  probes keep their 2.1.0 output byte for byte, with the new version, apart from
  `ath pull garmin` (3.2.0, change 5).
- `tests/cli_inventory.rs` follows a terminal width with the `--birth-year` line of
  `ath init --help`, which fits in 120 columns and wraps at 80.

The full words stay checked: `tests/generated.rs` fails when
`references/cli.md` or a page in `docs/cli/` differs from the command table.
