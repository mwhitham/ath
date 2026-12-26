# Decisions for the optional connector

## D370. Pair one person and one client with one companion

Verify the issuer, audience, subject and client for each call. Match the
pairing on the computer as well. The person approves the record and local
categories there. A selection lasts for the current companion session.
Changing it invalidates approvals and page tokens, even when returning to
the same file. A copy of a database can have identical record IDs and
revision numbers.

The companion polls out. Keep the database, credentials and private
confirmation page on the owner's computer. Forwarding a host token from
the AI client would confuse the two services' audiences. An offline
queue would allow an old request to run after the person changed records.

## D371. Apply the fields a limited app sent

Check the old and new values with the access filter. Keep omitted fields.
Reject hidden fields and edits to collections with hidden elements. The
owner and other roles keep their existing write rules. Replacing a complete
record with its shared view could remove a name, text or location.

Bind a receipt to the actor, client, operation, target and inputs. Store it
in the same transaction as the revision. Check current access before
returning a saved result. A receipt lookup after a lost reply must fail
when the original write never happened. The directory cache alone cannot
decide what a caller may see after revocation.

## D372. Approve a login and a schedule separately for each destination

A new sign-in has its own password-store entry. A person can explicitly
reuse a login. Check the selected file, database ID, host link and login
before using it. Refresh can rotate tokens. A new sign-in changes the
login's identity. Falling back to a provider-wide key could put another
athlete's data in this record.

Before saving a manual pull, compare each fetched page with the reviewed
page. Keep only its digest and the preview report between calls. A
scheduled pull runs through the paired program and checks approval,
expiry, installed job and service grants. The owner can stop just this
record's job. Keep the existing scope of the computer-wide CLI commands.

## D373. Derive trusted task forms from the Rust command definitions

The AI client can request a task by name. The owner enters values and
confirms on the computer. The companion chooses the database path and
constructs the arguments from the command definition. A shell command or
model-supplied confirmation would let the requester change the operation
after review.

Use the CLI's own handlers for owner tasks and the core access filter for
shared results. Keep owner output and files on the device. Supply readable
text and structured data alongside the optional workout chart.

## D374. Calculate from shared fields at the source

Use the same read filter and range calculator for a local file and a host.
Read the inputs and check their shared values, units, times and sources in
one database snapshot. Use a time zone the caller supplies for calendar
dates. A private profile must not supply a missing time zone. A host checks
the access version again before returning the answer.

Keep private command output and files on the paired device. Running an
owner command and hiding fields in its answer could still reveal a hidden
reading in a mean, a count or a comparison. Apps can ask for counts,
measurements and calculations directly through the shared query route.

## D375. Count successful calls separately from help

Check every tool and every command action against a successful result on
each test path. Check help for every command and group separately. A form
can have the right fields even when the command cannot finish.

Build the provider test program separately. It uses the same command
handlers with invented accounts, local test servers and a temporary
schedule folder. A test setting in the production program could redirect
a real key or a provider request.

## D376. Let a local agent start the connector

A local agent can start its own connector and send requests through the
program's standard input. Return replies on standard output. This removes
the need to run two servers or register an OAuth client on the same
computer. Keep D370 for HTTP connections. They still need a verified
identity and a separate pairing for each client.

Install the connector for the chosen agent only. Check the native command
inventory and the tool list before changing the agent's settings. Use the
repository's locked dependencies. When the computer has no Rust compiler,
check the Rust installer against a pinned digest and keep the tools in the
connector folder. An install must leave other connections and records alone.

Installing gives the agent no record access. A new process starts with no
record selected. The first request opens the approval page in the system
browser using a single-use ticket. Only the person at that page can pick
a file and approve access. Reuse the same access filter and review checks
as the paired companion. A tool reply must never include the ticket, owner
key or file path. These rules govern connector calls. A person who gives
an agent separate shell access also needs to consider what files it can
read through that shell.

## D377. Give each command action a named MCP tool

An assistant can prepare a command from chat. This changes D373, which
only let the assistant open a blank form. Keep that form for a person
who wants to enter the whole request privately.

Generate the inventory with the native command definitions. Check it
when installing and in the tests. Classify each input before offering
it in chat. The companion chooses the selected file. The athlete supplies
local paths, service addresses, credentials and final confirmation.
An app cannot send a shell command, an argument list or a confirmation.

Use the existing access filter for direct reads and when looking up a
newly saved record. Keep private results and complete exports on the
paired computer. Sharing provider names and schedules needs a separate
choice for this record. Never send account identifiers or pairing IDs
in a status reply or write them into an exported record.

Count a named command in the test results only after that tool starts
the request and the native operation succeeds. A receipt from the blank
form cannot stand in for a named call.

## D378. Keep photos with a reviewed workout

Use the log planner for a score, structured batch or manually entered
workout. Resolve the manual source on the athlete's computer. Reuse the
same IDs and timestamp for the preview and the write. Compare the plan
and input files again before saving.

Only an athlete report or nutrition entry can own an attachment. Create
a separate note for a single workout or score when needed. Link a note
to its workout session. A standalone benchmark result has no session, so
the note gives the result ID. Keep both parts in the same write.

Accept original bytes with a plain file name or let the athlete pick
files on their device. The assistant reads the picture. The connector
checks the proposed fields and the files. It never fetches an address
supplied as an attachment.

## D379. Install the connector from the Athletic Standard npm package

Use `npx -y athleticstandard@latest mcp install` for local setup. The npm
launcher handles this one setup command. It detects the agent or accepts
`codex` or `claude` after `install`. This lets a person give either agent
the same command without knowing a Git revision or installing a compiler.
The native command inventory still defines the actions an agent can take
on a record. Installing a connector is a separate step.

Ship the macOS arm64 and Linux x64 builds of `ath-bridge` beside the
connector files, dependency lock and demo. Check the packed files against
their inputs. Run setup only when requested. Keep the verified copy under
the person's home folder so the agent still works after npm clears its
cache. The source installer in D376 remains available for development.
Both paths use the same checks and grant no record access on install.
