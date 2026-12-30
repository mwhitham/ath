# Command-line changes in 3.3.0

This file lists every deliberate difference between the 3.2.1 command line and
3.3.0. Anything not listed here keeps its 3.2.1 words, output, and exit status.
The 3.2.0 changes are in [the 3.2.0 list](../../v3.2.0/appendix/cli-changes.md).

## 1. `ath mcp` runs the MCP connector (D376, D377)

The new command group `ath mcp` sets up and runs the MCP connector, which lets an
AI app call every `ath` command as a tool (spec Part B).

- `ath mcp serve [--app <name>] [--file <path>]` is the connector. An AI app
  starts it and talks to it over standard input and output. It runs as its own
  process before the command line takes the standard streams, so MCP messages are
  the only thing on standard output. Run through the command line in any other way,
  it refuses with a message that names `ath mcp install`.
- `ath mcp access [app] [--access <level>] [--share <category>]... [--changes]
  [--json]` shows or changes what one app, or every app, may see: `full`,
  `read-only`, or `choose` with the shared data categories. `--changes` lets the
  apps also add and change records of those kinds. At a terminal with no
  `--access`, it asks. A category that is never shared with an app is refused.
  The settings are in `mcp.json` in the Athletic Standard settings folder.

Tests: `src/mcp/catalog.rs`, `src/mcp/run.rs`, `tests/mcp_serve.rs`, and
`tests/cli_inventory.rs`.

## 2. Saving commands report what they saved

`log`, `link`, `correct`, `delete`, `grade`, `import`, `erase`, `migrate`,
`repair`, and `predict` hand what they saved to the MCP connector as JSON, beside
the text they print. The text on the terminal is unchanged. `ath log --agent` and
`ath correct --agent` record the AI app's version when the connector knows it.

## 3. `ath mcp install`, `status`, and `remove` set the connector up (D379)

- `ath mcp install [app...] [--file <path>] [--access <level>] [--share
  <category>]... [--changes] [-y, --yes] [--json]` sets the connector up in AI
  apps, and saves each app's record and access. At a terminal it asks; with no
  terminal it starts a page on this computer, prints its address, and ends; with
  `--yes` it asks nothing and needs `--access`.
- `ath mcp status [--json]` reports every app it knows.
- `ath mcp remove [app...] [-y, --yes] [--json]` takes Athletic Standard's entries
  out of the apps.
- `ath --update` also points apps whose entry starts a missing `ath` program at the
  installed program, and prints a line for each. On Windows, when an update is
  planned and an app is set up, it asks the athlete to close their AI apps first.
- `ATH_NO_BROWSER`, when set, stops any `ath` command from opening a browser. Host
  sign-in already printed its address, so it is unchanged otherwise.

Tests: `src/mcp/apps.rs`, `src/mcp/page.rs`, and `tests/mcp_install.rs`.

## 4. Secrets and sign-ins through the connector

- `ath key set`, `ath connect`, `ath host connect`, `ath host sign-in`, and
  `ath host test-kit` ask through pages and links when the MCP connector runs them
  (spec section 12.6). On the terminal they ask as before.
- `ath host connect` refuses an existing target file before it signs in, with the
  same message it gave after the sign-in.

Tests: `src/mcp/person.rs`, `connect/tests/fake_provider.rs`, and `tests/mcp_serve.rs`.

## 5. Settings for an app set up by hand

- `ath mcp access <name> --access <level> [--file <path>]` saves a record and an
  access for an app that `ath mcp install` does not know, so it no longer has full
  access. At a terminal with no `--access`, it asks. A name of an app `ath mcp
  install` knows still needs `ath mcp install`, which writes the app's entry too.
- `ath mcp remove <name>` clears such an app's settings, and says that the athlete
  takes the entry out of that app.

Tests: `tests/mcp_install.rs`.

## 6. Settings files and removed apps

- `ath mcp access <name> --file <path>` changes the record of an app set up by hand.
  For an app `ath mcp install` knows, it refuses and names `ath mcp install <app>
  --file <path>`.
- `ath mcp remove <name>` for an app set up by hand also stops `ath mcp serve --app
  <name>` from starting, until `ath mcp access <name> --access <level>` sets it up
  again (D392).
- `ath mcp status` lists apps set up by hand, with their record and access, and
  `--json` marks them `"by_hand": true`.

Tests: `tests/mcp_install.rs` and `src/mcp/settings.rs`.

## 7. Final review fixes

- `ath mcp access` says a running app uses a change from its next request, because
  `ath mcp serve` now reads its settings again before each request.
- A wrong `--share` name names the page that lists the data categories.
- `ath mcp install` opens the record in this folder before it uses it, as it does a
  typed path.
- A saved `ath import --mapping` hands what it saved to the MCP connector.
- An update of Claude Code's entry that holds keys of the athlete's own, such as
  `env`, uses `claude mcp add-json`, so the keys stay.

Tests: `tests/mcp_serve.rs`, `tests/mcp_install.rs`, and `tests/mcp_files.rs`.

## 8. `ath predict` names the agent that asks

`ath predict` takes `--agent <name>`, as `ath log` and `ath correct` do. The saved
prediction names that agent, with the version the connector gives, as its author
and in its revision. Without it, the author is `ath-terminal`, as before. The
connector gives every saving tool the AI app's name (spec section 12.8), so a
prediction saved from chat names the app; its tool does not offer `agent` as an
input.

Tests: `tests/prediction.rs` and `src/mcp/run.rs`.

## 9. Removed apps, Claude Code's entry, and what changes allow (D399, D400)

- `ath mcp remove` marks every app whose settings it clears or whose entry it takes
  out, not only apps set up by hand. `ath mcp serve --app <name>` then refuses that
  name, also in a chat that still runs the connector. For an app `ath mcp install`
  knows, the refusal names `ath mcp install <app>`. `ath mcp install` takes the mark
  off once it has written the app's entry.
- `ath mcp remove` with no names covers apps set up by hand too: with `--yes`, in
  the question at a terminal, and in the refusal with no terminal.
- `ath mcp remove <name>`, for an app set up by hand whose settings were cleared
  before, prints `<name>: its saved settings were cleared before, so nothing was
  changed` and exits 0. Before, it refused with "is not an app ath can set up".
- An entry named `ath` that starts another program is shown by its program alone,
  without its arguments: at the terminal, on the install page, and in the `left`
  outcome and its JSON. `ath mcp status --json` gives such an entry as `{ "command":
  "<program>" }`, with no `args`, and an entry that is not a program as `{
  "command": null }`.
- A failed `claude` command is shown as `claude mcp add-json -s user ath <entry>`,
  and each value from the entry is shown as `<hidden>` in what `claude` printed.
- When Claude Code's new entry cannot be added, the old entry is put back, and the
  message says "the new entry could not be added, so the old one was put back".
  Before, it said the old entry was taken out. When the old entry cannot be put back
  either, the message says so and names `ath mcp install claude-code`.
- The `--changes` help of `ath mcp install` and `ath mcp access`, the question at a
  terminal, and the install page say that the apps may add, change, and delete
  records of the chosen kinds.

Tests: `tests/mcp_install.rs` and `src/mcp/apps.rs`.

## 10. Erase and repair take the list the person confirmed (D403)

- `ath erase` takes `--expect-erasure <code>`: the code of the list of records and
  files the person agreed to erase. With it, `ath erase` makes its list again and
  refuses when the code differs. It erases nothing and prints no preview. The
  message says how many records and files the list holds now.
- `ath repair` takes `--expect-revision-align <code>`: the code of the list of
  records the person agreed to rebuild from their saved versions. With it, `ath
  repair` refuses when the code differs, before it makes a backup, and says how many
  records the list holds now.
- Without the options, both commands work as before, and their `--json` previews are
  unchanged.
- The MCP connector's form for `erase` says how many records and files go, and its
  form for `repair` with `from_revision` says how many records it rebuilds. When the
  list changed after the athlete saw the form, the connector changes nothing and asks
  the app to call the tool again.
- The connector passes each option with the ID the athlete typed in its form. No tool
  offers either one as an input. A linked computer refuses a call of `erase`, or of
  `repair` with `from_revision`, that brings the typed ID without the code.

Tests: `tests/cli_confirmed_list.rs`, `tests/mcp_serve.rs`, `tests/mcp_link.rs`,
`host/tests/connector.rs`, `src/mcp/run.rs`, and `src/store/fingerprint.rs`.

## 11. `ath sync on --json --yes` switches scheduled pulls on (D406)

- `ath sync on <provider> --json` adds nothing and prints the entry it would add:
  `provider`, `sync_on: false`, `database`, `every_hours`, `scheduler`, `command`,
  and `write_confirmed: false`. 3.2.1 printed only `provider`, `sync_on`, and
  `write_confirmed`.
- `ath sync on <provider> --json --yes` adds the entry and prints only JSON: the same
  fields, with `sync_on: true` and `write_confirmed: true`. 3.2.1 printed the
  sentence about the entry, then `sync_on: false`, and added nothing.
- When the entry is already there, `--json` prints the same fields with
  `sync_on: true` and `already_on: true`, with or without `--yes`. 3.2.1 printed the
  sentence.
- Without `--json`, `ath sync on` is unchanged.
- The MCP connector's summary line of a save says "Nothing was saved" when the result
  says `write_confirmed` or `sync_on` is false, and "Nothing changed" when it says
  `already_on`. Every other save still says "Done".

Tests: `tests/sync_on.rs`, `tests/cli_connect.rs`, and `tests/mcp_tools.rs`.

## 12. `ath mcp link` names the computer, and `ath mcp unlink` says goodbye (D407, D408)

- Each `ath mcp link` saves a new link identity, `computer_id`, with the link
  settings in `mcp.json`. Its check tells the host `new_link: true`, so the computer
  that last ran `ath mcp link` for a record keeps the link.
- `ath mcp unlink` sends a `goodbye` message in place of a `hello`. It no longer
  opens a link, so it never ends another computer's link. It prints what the host
  did, and `--json` gives the host's answer as `host_said`. When the saved state
  shows that another computer took the link, it does not reach the host, and
  `host_told` is `null`. A host that answers with code 4001 had unlinked the
  computer already, and the command says so.
- `ath mcp link --run` stops for good when the host refuses its hello with code 4003,
  because another computer ran `ath mcp link` for the record later, or with code
  4002, because the host holds no link of the record for this computer.

Tests: `tests/mcp_link.rs` and `host/tests/connector.rs`.

## 13. `ath link` and `ath delete` name the agent that makes the change (D416)

- `ath link` and `ath delete` take `--agent <name>`, as `ath log` and `ath correct`
  do. The result's new revision, or the deletion, names that agent, with the
  version the connector gives. Without it, they name the athlete, as before.
- The MCP connector gives both tools the AI app's name, on the athlete's computer
  and on a copy on the host (spec section 12.8). Neither tool offers `agent` as an
  input.

Tests: `tests/mcp_serve.rs`, `host/tests/connector.rs`, and `src/mcp/run.rs`.

## 14. `ath records list` says when more records exist, and `--newest` lists the most recently saved first (D417)

- `ath records list --json` ends with a new field, `more`, after `records`. It is
  `true` when more records match past `--limit`, and `false` when the list holds
  every match. `file` and `records` keep their places. The table printed without
  `--json` is unchanged.
- `ath records list` takes `--newest`, which lists the most recently saved records
  first. The order is by when each record was added, not when it happened. Without
  it, the list keeps the 2.1.0 order, the first saved first.
- The `records_list` tool returns the same result and takes `newest`. With chosen
  data, a record the app cannot see takes no room in the list and is not counted in
  `more`.
- `tests/cli_golden.rs` takes `more` out of the 2.1.0 comparison.

Tests: `tests/lists_records.rs`, `tests/mcp_chosen_data.rs`, and `tests/cli_golden.rs`.
