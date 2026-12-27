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

Tests: `src/mcp/catalog.rs`, `src/mcp/run.rs`, `tests/mcp_serve.rs`, and
`tests/cli_inventory.rs`.

## 2. Saving commands report what they saved

`log`, `link`, `correct`, `delete`, `grade`, `import`, `erase`, `migrate`,
`repair`, and `predict` hand what they saved to the MCP connector as JSON, beside
the text they print. The text on the terminal is unchanged. `ath log --agent` and
`ath correct --agent` record the AI app's version when the connector knows it.
