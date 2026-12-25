# Optional MCP connector for Athletic Standard

This is an unreleased lab build. The proposed software version is 3.3.0.
The connector adds no record fields or SQL migration. Software and record
version constants stay at their current values until release work starts.

An athlete can use one Model Context Protocol (MCP) address to reach a record
on a paired computer or a host. Local use of `ath` still needs no account
or network. The computer makes the connection out. The connector receives
only the results the athlete shares with that client.

## Build order

1. Pair two clients separately. Read a page of workout summaries from the
   selected SQLite file or through the host's shared-record API.
2. Check explicit corrections against both the stored and proposed records.
   Keep private workout names on the owner's screen.
3. Verify a saved receipt after a lost reply. Reject stale revisions, old
   selections and expired or revoked access.
4. Tie a provider login to its destination. Preview manual imports and
   separately approve scheduled pulls. Check the account and host grants on
   every run and before each imported page.
5. Derive task forms from the Rust commands. Test interactive and text
   responses, host compatibility, history, exports and recovery.

Use invented accounts and records. Inspect stored data as well as responses.
A form or help listing alone does not prove that a task can finish.
See [the implementation decisions](decisions.md), [progress](progress.md)
and [the local test guide](../../mcp/README.md).
