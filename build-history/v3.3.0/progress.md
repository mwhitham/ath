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
