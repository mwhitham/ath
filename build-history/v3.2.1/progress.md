# v3.2.1 progress

Status: **being built; not released.** The plan is [spec.md](spec.md), and the
decisions are D364–D367 in [decisions.md](decisions.md).

| Step | What | Status |
|---|---|---|
| 0 | Plan and decisions D366 and D367; D364, D365, and the docs study moved here from `v3.2.0/` | done |
| 1 | Two version constants: the software version and the record format version (D366) | done |
| 2 | Software version 3.2.1 in every crate, the npm package, and the Gradle files, with the install lines in the guides; record format 3.2.0 (D366) | not started |
| 3 | The developers in the Android POM, and the POM check in `stage-android.sh` (D367) | not started |
| 4 | Release from `main`, publish the Maven deployment, and run `release-mobile-packages.yml` | not started |

## Step 1: two version constants

- `SOFTWARE_VERSION` and `ATHLETIC_STANDARD_VERSION` sit side by side in
  `core/src/model/package.rs`. `ath --version`, `ath-host --version`,
  `libraryVersion()`, and the `tool_version` and `agent_version` of records `ath`
  writes use the first. Everything that names the data uses the second (D366).
- The WebAssembly `version` answer gains `software_version`, and the npm package's
  generated native constants gain `SOFTWARE_VERSION`. An npm test checks that
  `ATH_PACKAGE_VERSION` equals it.
- The skills name the record format version, so `tests/assets_skill.rs` compares the
  shipped skill's version with it.
