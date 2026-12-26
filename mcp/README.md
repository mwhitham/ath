# Athletic Standard MCP connector

The connector lets an AI app read the workouts an athlete shares and ask
the athlete to review a change. Follow [MCP setup](../docs/developers/ai/mcp-setup.mdx)
to try it with the demo record. You can still run `ath` offline.

## Install for a local agent

The next npm release includes the connector for Apple silicon Macs and
x64 Linux. Version 3.2.0 on npm does not include it.

Ask Codex or Claude Code to run this command on your computer.

```sh
npx -y athleticstandard@latest mcp install
```

Use Node.js 22.15 or newer, npm and the agent's command line program.
If the installer cannot tell which agent you use, add `codex` or `claude`
after `install`.

The npm package includes `ath-bridge`. The installer adds the required
Node packages, copies the demo once and checks all 67 tool names over
standard input and output. It registers `athletic-standard` with the agent
for your user account. The program and demo stay under
`~/.athleticstandard/mcp/`. Run the command again to update. Older
programs stay available to active sessions and scheduled jobs.

To test **from this checkout** before release, run `node mcp/install.mjs codex`
or `node mcp/install.mjs claude`. This builds `ath-bridge` from source and
needs a C compiler. If Cargo is missing, the source installer uses curl to
download a verified copy of rustup into the private connector folder.

Start a new chat and ask “What workouts can you see?” In the browser,
choose **Demo record** or use **My training record** to pick an existing
`.ath.sqlite` file. Check the boxes and select **Approve this record**.
Ask again. The demo has one 23-minute CrossFit workout.

The approval page listens only on this computer. The agent receives no
login key. Call `get_access` with `{"open":true}` to reopen it. An edit
or task opens its own review. Only the person in the browser can confirm
it. Select **Disconnect** to end access. A new connector process needs a
new approval. Separate permission to run shell commands can also give
the agent access to files outside the connector.

To remove the registration, use `codex mcp remove athletic-standard`
or `claude mcp remove athletic-standard --scope user`. This leaves the
files and approved schedules in place.

## Run the tests

Use the Rust toolchain pinned by the repository and Node.js 24. From the
repository root, run the following commands.

```sh
cargo build --locked -p athleticstandard -p athleticstandard-host
cd mcp
npm ci
DISABLE_TELEMETRY=1 DO_NOT_TRACK=1 npm test
```

The tests start an in-memory signing service, an HTTP connector, a local
companion, two SDK clients and a real `ath-host`. They use temporary
directories. A second HTTP address forwards the host API under a path
prefix. That checks a compatible address, without claiming results for
an independent service. The tests build `ath-bridge-lab` separately. It
runs the companion's native handlers with an in-memory password store,
a temporary schedule folder and local servers for sign-in, providers and
model requests. The production executable has no switch for these services.
Run `cargo test --test cli_connect` for the separate provider checks.

## What each process sees

| Process | Information it needs |
| --- | --- |
| `stdio.mjs` | The local agent name. The browser supplies the record and permissions after startup. |
| `relay.mjs` | The public connector address, issuer and signing key addresses, the subject and client for each pairing, and its random pairing secret |
| `companion.mjs` | One pairing, a separate local owner key, local access rules, the records to offer, and any host token file locations |
| `ath-bridge` | One local request through standard input, or the fixed arguments installed by an approved schedule |
| `ath-host` | A host token for the limited app, or a separate authorized session for the owner |

For HTTP connections the companion makes an outbound request and waits for a tool call. The
relay has no queue for an offline device. It sees permitted results on
their way to the AI client. Keep request bodies and authorization headers
out of proxy logs. Do not expose the companion, its approval page, or
the native program to the network.

## Connect an app over HTTP

Store both settings files outside the repository. Give only the account
running each process permission to read its file. On macOS and Linux,
use mode `0600` for settings and token files. Generate two independent
random values for each pairing, for example by running
`openssl rand -hex 32` twice. The pairing secret goes on both sides.
The owner key stays on this computer. Replace the example values below.

The relay accepts a signed access token from the configured issuer. It
checks the signature, issuer, expiry, subject, client and audience. The
audience must be the exact external address ending in `/mcp`. The issuer
must identify the client in `azp` or `client_id`. Register each AI client
separately with the issuer. The relay advertises protected resource metadata
and relies on the issuer for sign-in and token issuance.

```json
{
  "url": "http://127.0.0.1:8787",
  "port": 8787,
  "issuer": "https://issuer.example",
  "jwks": "https://issuer.example/keys",
  "pairs": [
    {
      "subject": "invented-athlete",
      "client": "app-one",
      "secret": "REPLACE_WITH_THE_PAIRING_SECRET"
    }
  ]
}
```

Use the matching subject, client and secret for one companion. Each client
has its own port, owner key and list of records. Use absolute file paths
that contain no symbolic links. The following example offers one file and
one hosted record.

```json
{
  "relay": "http://127.0.0.1:8787",
  "port": 8788,
  "subject": "invented-athlete",
  "client": "app-one",
  "secret": "REPLACE_WITH_THE_PAIRING_SECRET",
  "ownerKey": "REPLACE_WITH_THE_LOCAL_OWNER_KEY",
  "sources": [
    {
      "label": "Local record",
      "path": "/private/example/athlete.ath.sqlite",
      "access": {
        "recipient_kind": "app",
        "permissions": [
          {
            "category": "completed_workouts",
            "detail": "summary",
            "operations": ["read", "change"]
          }
        ]
      }
    },
    {
      "label": "Hosted record",
      "host": "https://host.example",
      "athlete": "ath_example",
      "subject": "invented-athlete",
      "client": "app-one",
      "ownerClient": "owner-app",
      "tokenFile": "/private/example/app.token",
      "ownerTokenFile": "/private/example/owner.token",
      "copy": "/private/example/hosted.ath.sqlite"
    }
  ]
}
```

The local rule can also live in a separate JSON file named by
`accessFile`. The companion reads that file again on each request.
The owner can deselect categories before approving a local record.

For a hosted record, use tokens issued for the host. Each file contains
one token. Replace expired tokens through the issuer. The owner signs in
separately. The app must already have a limited grant. The host checks its
own rules, including guardian control. Owner tasks that use the CLI need
an existing working copy made by `ath host connect` with the matching host,
athlete and owner client. Direct reads and workout edits use the host API.
Sync a stale copy and resolve any held changes before using it for other
tasks. A failed host sync can leave a local change to resolve.

Run the two processes from the `mcp` folder in separate terminals.

```sh
npm run relay -- /private/example/relay.json
npm run companion -- /private/example/companion.json
```

The native program defaults to `target/debug/ath-bridge`. Set
`ATH_BRIDGE_EXECUTABLE` to an absolute path to choose another build.
Both HTTP listeners bind to loopback. The example connector address is
`http://127.0.0.1:8787/mcp`. Use HTTPS for a non-loopback address. Browser
origins other than the relay's origin need an exact entry in `origins`.

For an existing global npm install, set `updatePackage` in the private
companion settings to the full path of the trusted `athleticstandard`
package directory. An owner who selects `--update` reviews that path and
the current version before the installed launcher runs. A source checkout
cannot update itself. Leave the setting out to keep the lab separate.

## Use the connection

1. Open the local address printed by the companion on the paired computer.
   Enter the owner key. Check the client, record and permissions. Select
   **Approve this record**. Every restart requires a new selection.
2. Ask for `list_workout_summaries`. Pass `next` back as `after` without
   changing the requested limit. A supported client can display the chart.
   Other clients receive text and structured data. `list_records` and
   `get_record` return the fields this client may read. Check `get_access`
   before using `get_record_counts`, `get_record_history`, `get_recording`,
   `list_measurements` or `calculate`. The [tool reference](../docs/developers/api/mcp-tools.mdx)
   gives inputs and examples for all 67 tools. A host needs the shared query
   route for counts, measurement pages and calculations.
3. Use `correct_workout` for explicit workout fields. Use `rename_workout`
   for a private name. Both need a new request ID, workout ID and expected
   revision. Open the returned review address on the paired computer.
   Only the owner types the name. Confirm or cancel within five minutes.
   A lost reply can be checked with `request_status` in the same session.
4. Each command action has its own tool. For example, send
   `{"request_id":"result-01","entry":"Fran in 4:41 rx"}` to `ath_log`.
   The athlete checks the filled-in preview and confirms or cancels. Use
   **Check requests** on the paired computer if chat runs on another device.
   The client can check the status and read permitted saved records.
   `start_workflow` still opens a blank form for a private task. Check the destination before retrying an unknown
   outcome. General command requests cannot be recovered across restarts.
5. Select **Disconnect** to stop this client's access. An approved provider
   schedule continues separately. Stop it through the **ath sync off** task.

## Provider logins and schedules

An owner can sign in to a provider, name another configured record whose
login they want to reuse, or explicitly enter `computer` to reuse a saved
login on this computer. There is no automatic fallback to an environment
key or a different record. A manual pull compares the fetched pages with
the approved preview. A changed page stops the pull. Earlier approved
pages may already have been written. Review the result before trying again.

The **ath sync on** task asks for an end date. It covers the data kinds
that provider supplies, every six hours, for that connection and file.
A legacy job must be stopped before a paired job can be installed. The
paired program checks the file, login, schedule and host service grants.
A missing or conflicting grant check stops the run. The device does the
fetching, including for Garmin.

**ath sync off** defaults to the selected record. The computer-wide
option lists the affected jobs for separate confirmation. **ath disconnect**
unlinks the selected record. It leaves other destinations' logins intact.
To revoke a shared login, select the separate option on the disconnect
form. Review every listed destination and job. The action stops if that
list changes. When a provider does not offer remote cancellation, remove
access at the provider too. Sign in and approve each replacement link
before turning its schedule back on. The existing computer-wide `ath`
commands retain their scope.

## Keep the tools in sync

After a CLI change, rebuild `ath-bridge` and run `node mcp/generate-commands.mjs`
from the repository root. The relay uses this copy of the command definitions
without installing the CLI. The installer and tests compare it with Rust.
Classify new inputs in `commands.mjs`. The app can propose typed inputs.
The owner supplies local paths, credentials and confirmation.

## Verification limits

This build has no production deployment or live provider credentials.
The test runner checks successful calls against the tool list and confirmed
command results against the Rust inventory. Help calls count separately.
The 52 actions include read-only commands and commands that create files.
Five more entries show help for command groups. These checks do not cover
every option combination or prove compatibility with a particular AI app.
See [build progress](../build-history/v3.3.0/progress.md).
