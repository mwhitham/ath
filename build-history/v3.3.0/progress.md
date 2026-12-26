# MCP connector progress

The [build plan](spec.md) is in progress. The build runs in a private lab.
No release or deployment is part of these checks.

| Step | Working in the lab | Remaining checks |
| --- | --- | --- |
| 1 | Two clients, separate permissions, paged reads and offline refusal | Independent host implementation and client sign-in |
| 2 | Shared field correction and owner rename preserve linked position readings and history | More record types and field combinations |
| 3 | Lost replies, repeated inputs, changed access, replacement files, cancellation and competing edits | Restart and interruption at each write boundary |
| 4 | Separate Polar logins, matching provider IDs, reviewed pages, scheduled commands, shared login revocation and service-grant checks | Real operating system schedulers, all provider sign-in paths and token rotation on real devices |
| 5 | Rust command inventory and trusted forms, native help, prediction evidence, local and hosted reads, owner writes, export and restore, and an optional workout view | Verify each command and option with its resulting state on every supported platform |

The compatibility test uses a second HTTP address with a path prefix in front
of the same test host. It checks the API path only. The MCP client in the
suite uses the SDK. ChatGPT and Claude remain unverified.

## What the lab checked

The connector suite passed 34 tests. It compared all 57 task forms with
the Rust command definitions and compared the native help text on each
of the three paths. Help text alone does not prove a task works.

On each path, the owner installed two calculation skills, ran a calculation,
checked the database, logged a report with a photo, corrected it and erased
a separate report. The owner exported the record and restored it into an
empty file. The second export matched the first byte for byte, including
the photo, recordings, history and erasure marker. Cancelling an import
preview left earlier conflict choices in place. The restored record needed
fresh approval.

The provider tests used an isolated scheduler folder and invented Polar
logins. They ran the saved job arguments through the paired job handler.
Replacing a schedule for the same file invalidated a pending request to
stop all jobs. Confirming the new list removed both jobs and withdrew
both approvals.

These tests cover the Rust operations separately from the MCP screens.
The browser check covered the private rename, the statistics screen at
phone width and filtering the workout chart.

## Connector documentation

Three athlete guides cover connecting an app, reviewing a workout change,
and syncing one record. Two developer pages cover setup and the nine MCP
tools. The coach example keeps its original address.

The examples ran on macOS with the 3.2.1 executable from this branch, a
copy of the demo record, and a test sign-in service. The checks used all
nine tools, saved the example workout correction, and read two pages from
a test host. They used no live provider accounts.

## Shared queries and completed command checks

The connector now offers 15 tools. Six read access, counts, measurements,
calculations, revision history and device recordings. The shared query
route checks access to each input. All eight range calculations matched
the command line on the test records. Withdrawing access blocked the
next read. The optional views now show readings, results and requests.

The command inventory has 52 actions and five help groups. The test runner
requires a successful call to each tool and a successful result beyond
help for each action on each of the three paths. The local SQLite file,
the test host and its second address use invented records. The second
address still runs the same host implementation.

The tests exercised all six sign-in flows against local provider responses.
They ran installed job arguments, checked the saved workouts and stopped
a job when a service grant conflicted. They also checked prediction
evidence, the saved prediction and grade, the backtest report, import
and host conflicts, a named mapping and a filtered export. Separate local
tests migrated an older copy, repaired a damaged table and checked both
backups. The host test kit now uses the real path of the temporary folder
on macOS.

These checks cover the lab build. They do not cover every combination of
options or every interruption during a write. Live provider accounts,
system schedulers, independent hosting services, ChatGPT and Claude remain
unverified. A launcher test checks the global update handoff without
installing software. The source build still refuses to update itself.

## Tool reference and examples

The five connector pages cover the 15 tools, the eight range calculations
and all 52 command actions. The shared data guide explains the host query.
A test compares the published names and links with the command inventory.
It runs the setup examples on a copy of the demo record and checks what
happens when the athlete withdraws access.

On macOS, 65 connector tests, 1,132 Rust tests, 109 JavaScript client tests
and seven coach example tests passed. The Rust suite ignored 18 tests and
the JavaScript client skipped two. Formatting, Clippy, type checking,
generated files, the public data check and the docs checks passed. The
browser checks covered workout and measurement charts, a calculation, a
private rename and cancelling an import with invented records.

## Install from a local agent

The installer registers Athletic Standard with Codex or Claude Code for
the current computer account. It prepares a separate demo copy for each
agent. The first tool call opens a browser page where the person chooses
a file and grants access. Only workout summaries start checked. Selecting
a different file, disconnecting or closing the connector ends that grant.

On macOS the packed installer registered both agents in temporary settings.
Claude Code reported a connected server. A second Codex install started
with no Rust tools on the search path and built the connector with a
private copy of Rust. The 70 connector tests passed. They cover repeated
installation, refusing an unrelated registration, private file selection,
one-use browser links, a confirmed edit and withdrawal of access. Chrome
checked both a new tab and a reused tab with invented records.

These checks used a local MCP client for tool calls. They did not send
a chat to either agent, change a real user profile or test a live account.

## Test the command in both setup guides

The athlete and developer guides use the same command. It selects the
tested installer in commit `2dbeed4bb`. In separate temporary profiles on
macOS, the command downloaded the installer from GitHub, chose the agent
and registered the connector. Codex listed 15 tools and three views.
Claude Code reported a connected server. Neither check sent a chat.

Both guides displayed the entire command at widths of 390 and 1,440
pixels. The copy buttons returned the tested command. The developer
guide keeps the separate HTTP instructions under an expandable heading.

## Named tools for chat

The 52 command actions each have a named tool. Five command groups still
provide help only. The 15 earlier tools remain available. The test runner
now checks which tool started each completed action. The relay and
installer use the same inventory as the native program.

The paired computer shows pending requests from chats on other devices.
The local access page offers the data categories open to apps. Only
workout summaries start checked. Sharing provider schedules is separate.

On macOS the tests checked saved sets, weights, units, a score, a linked
photo note, the original image bytes and retries. They also checked
cancellation and refusal of a changed file. A browser test at 390 pixels
used the file picker, saved a workout, edited another preview and cancelled
it. The tests used invented records and an MCP client. They did not test
a live chat reading an image, a public deployment or directory installation.

## Install the named tools

Both setup guides use `npx -y mwhitham/ath#16ddc015d`. The command
installed the connector from GitHub with npm 11 in two temporary macOS
profiles. Both installers verified 67 tools. Codex listed all 67 tools
and three views. Claude Code reported a connected server.

All 86 connector tests passed. Each of the three test paths completed
all 52 actions through their named tools. The two host addresses use the
same test server. The tests include previews and read-only checks.

The Codex app server called `ath_log` with two sets and a synthetic PNG.
The test opened the review in a temporary browser instead of the system
browser. The demo still had one workout before confirmation. After
confirmation, Codex read two workouts and a receipt for one attachment.
The test supplied the workout details. It did not ask a model to read the image.

## Choose the client in the installation command

The short GitHub command in the earlier guides failed with `EALLOWGIT`
on npm 12. With npm 11 it could also stop when both clients were installed
and the command ran outside either client. The guides now share a single
set of commands. Each names the client and uses `--allow-git=root` for
that command only.

The commands installed revision `16ddc015d` in four temporary macOS
profiles. Tests used Node.js 24.24.0 with npm 11.20.0 and 12.2.3. For
each npm version, Codex listed 67 tools and three views. Claude Code
reported a connected server. The tests used the installed Rust toolchain
and a shared build cache. They did not change the user's agent settings.

## Test the tool reference

The MCP tools page now has an entry for each of the 67 tools. Each entry
lists the inputs, shows a JSON example, and explains the reply. A test
compares required and optional fields with the running HTTP server and
calls each example on a copy of the demo. It cancels pending requests.
Separate tests check confirmed actions. All 88 connector tests passed.

The local browser check opened all 67 entries at widths of 390 and 1,440
pixels. It checked the example JSON and reply text. The copy buttons
returned the tested install commands in both guides at both widths.

## Install from the npm package (D379)

Both setup guides and both READMEs now use
`npx -y athleticstandard@latest mcp install`. The command needs a new
npm release. Public version 3.2.0 does not contain the installer.

The test packed the macOS arm64 files and served that package as
`latest` from a temporary registry on the same computer. The command
installed the connector in four fresh profiles with Node.js 24.24.0.
Codex and Claude Code each passed with npm 11.20.0 and 12.2.3. Each
install verified 67 tools. After the test moved the npm caches away,
Codex listed 67 tools and three views and Claude Code reported a
connected server. The package passed all 20 checks without build tools
on the search path. The Linux pull request job now checks installation
from a packed Linux build. No package was published.
