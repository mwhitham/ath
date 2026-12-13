# v3.2.1 progress

Status: **built; not released.** The plan is [spec.md](spec.md), and the
decisions are D364–D367 in [decisions.md](decisions.md).

| Step | What | Status |
|---|---|---|
| 0 | Plan and decisions D366 and D367; D364, D365, and the docs study moved here from `v3.2.0/` | done |
| 1 | Two version constants: the software version and the record format version (D366) | done |
| 2 | Software version 3.2.1 in every crate, the npm package, and the Gradle files, with the install lines in the guides; record format 3.2.0 (D366) | done |
| 3 | The developers in the Android POM, and the POM check in `stage-android.sh` (D367) | done; Gradle not run here |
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

## Step 2: software version 3.2.1

- Every crate, `Cargo.lock`, `packages/npm/package.json` and its lock file,
  `ATH_PACKAGE_VERSION`, and both `gradle.properties` files name 3.2.1. The record
  format version, `schema/3.2.0/`, and the SQL migrations are unchanged. The
  regenerated files differ only in the npm `SOFTWARE_VERSION` constant.
- The Swift and Android install lines name 3.2.1. `mobile/README.md` says once that
  3.2.1 is a packaging fix and that the Android library was never published at 3.2.0.
  A test in `mobile/tests/guides.rs` checks every Android install line.
- `SPEC.md` section 13 and the README say that 3.2.1 keeps the 3.2.0 database.
- `docs/hosting.md` still says `ath-host version` prints 3.2.0. The docs rebuild owns
  that file.

## Step 3: the Android POM

- The POM names one developer, `ATH.FIT contributors`, with no email address.
- The check in `stage-android.sh` ran against a POM written from the Gradle
  publication settings, and against six copies, each missing one required field: the
  name, the description, the `url`, the licenses, the developers, or the `scm`. The
  complete POM passed. Each copy failed and named the missing field. An empty license
  list, an empty developer list, and a blank description failed too.
- The machine that made these changes has no Android SDK and no Java, so Gradle did
  not write the real POM here. The next branch run of Release cross-platform writes
  it and runs the check.

## Maintainer checks

- [ ] A branch run of Release cross-platform passes the Android job with the POM
  check.
- [ ] Release 3.2.1 from `main` with `/release` on the merged pull request.
- [ ] Publish the Maven deployment on central.sonatype.com, then run
  `release-mobile-packages.yml` for `v3.2.1`.
