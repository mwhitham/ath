#!/bin/bash
# Stage the Android library for a release and install it as an app would (D332).
#
# Usage: mobile/scripts/stage-android.sh <output folder>
#
# Publishes `ai.athleticstandard:athleticstandard` to a local Maven repository,
# copies it to <output folder>/maven, and checks that its POM declares the JNA
# runtime and every field Maven Central requires. Then the example app in
# mobile/android/example resolves the library by its coordinate from that
# repository and:
#   - builds a shrunk release APK and checks that every native library in it is
#     aligned for 16 KB pages;
#   - runs the library's instrumented tests against the installed copy, in a debug
#     build and in the shrunk release build, on every connected device;
#   - saves the desktop round-trip file, which the desktop `ath` then checks.
# Writes <output folder>/android-report.json. Nothing is published.
#
# ANDROID_HOME names the SDK, JAVA_HOME a JDK 17 or later. A running emulator or a
# connected phone is needed for the tests.

set -euo pipefail

OUT="${1:?usage: $0 <output folder>}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
if ! command -v cargo > /dev/null && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/mobile/Cargo.toml" | head -n 1)"
gradle_version="$(sed -n 's/^athleticstandard.version=//p' "$ROOT/mobile/android/gradle.properties")"
[ "$gradle_version" = "$VERSION" ] || { echo "Gradle names $gradle_version, Cargo names $VERSION" >&2; exit 1; }
COMMIT="$(git -C "$ROOT" rev-parse HEAD)"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd -P)"
ANDROID="$ROOT/mobile/android"
BUILD_TOOLS="$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -n 1)"
NDK_BIN="$(ls -d "$ANDROID_HOME"/ndk/29.0.14206865/toolchains/llvm/prebuilt/*/bin | head -n 1)"

# 1. Publish to the staging repository and copy it out.
rm -rf "${ANDROID:?}/build/repository"
(cd "$ANDROID" && ./gradlew --no-daemon -q :athleticstandard:publishReleasePublicationToStagingRepository)
ARTIFACTS="$ANDROID/build/repository/ai/athleticstandard/athleticstandard/$VERSION"
rm -rf "${OUT:?}/maven"
cp -R "$ANDROID/build/repository" "$OUT/maven"
POM="$ARTIFACTS/athleticstandard-$VERSION.pom"
grep -q '<artifactId>jna</artifactId>' "$POM" || { echo "the POM does not declare JNA" >&2; exit 1; }
grep -A3 '<artifactId>jna</artifactId>' "$POM" | grep -q '<type>aar</type>' ||
  { echo "the POM does not declare JNA's Android archive" >&2; exit 1; }
# Maven Central refuses a POM that lacks one of these fields, but says so only
# after a release has uploaded it. 3.2.0's upload failed that way, so a branch
# run checks them here (D367).
python3 - "$POM" <<'MAVEN_CENTRAL' || { echo "the POM is not ready for Maven Central" >&2; exit 1; }
import sys
import xml.etree.ElementTree as ElementTree

project = ElementTree.parse(sys.argv[1]).getroot()
# Gradle writes the POM in Maven's namespace. Read it with or without one.
space = project.tag[: project.tag.index("}") + 1] if project.tag.startswith("{") else ""


def path(*names):
    return "/".join(space + name for name in names)


def text(parent, *names):
    found = parent.find(path(*names))
    return "" if found is None or found.text is None else found.text.strip()


missing = [name for name in ("name", "description", "url") if not text(project, name)]
if not any(text(entry, "name") for entry in project.findall(path("licenses", "license"))):
    missing.append("license with a name")
if not any(text(entry, "name") for entry in project.findall(path("developers", "developer"))):
    missing.append("developer with a name")
if not text(project, "scm", "url"):
    missing.append("scm url")
for name in missing:
    print(f"the POM has no {name}, which Maven Central requires", file=sys.stderr)
sys.exit(1 if missing else 0)
MAVEN_CENTRAL
for file in "athleticstandard-$VERSION.aar" "athleticstandard-$VERSION-sources.jar" "athleticstandard-$VERSION-javadoc.jar"; do
  [ -f "$ARTIFACTS/$file" ] || { echo "the staged repository lacks $file" >&2; exit 1; }
done

# 2. The test inputs, the host, and the device forwarding.
FIXTURES="$ROOT/target/mobile-fixtures"
rm -rf "${FIXTURES:?}"
ATH_MOBILE_FIXTURES="$FIXTURES" cargo test --locked -p athleticstandard-mobile --test fixtures \
  --manifest-path "$ROOT/Cargo.toml"
cargo build --locked --bin ath --manifest-path "$ROOT/Cargo.toml"
"$ROOT/mobile/scripts/roundtrip.sh" create "$FIXTURES/roundtrip"
HOST_ENV="$ROOT/target/host-test"
"$ROOT/mobile/scripts/host-test-env.sh" start "$HOST_ENV"
trap '"$ROOT/mobile/scripts/host-test-env.sh" stop "$HOST_ENV"' EXIT
# shellcheck disable=SC1091
source "$HOST_ENV/env"
devices="$(adb devices | awk 'NR > 1 && $2 == "device" { print $1 }')"
[ -n "$devices" ] || { echo "no device or emulator is connected" >&2; exit 1; }
for device in $devices; do
  adb -s "$device" reverse "tcp:$ATH_TEST_HOST_PORT" "tcp:$ATH_TEST_HOST_PORT" > /dev/null
  adb -s "$device" reverse "tcp:$ATH_TEST_ISSUER_PORT" "tcp:$ATH_TEST_ISSUER_PORT" > /dev/null
done

example() {
  (cd "$ANDROID" && ./gradlew --no-daemon -q -p example "$@" \
    -Pathleticstandard.repository="$OUT/maven" -Pathleticstandard.fixtures="$FIXTURES" \
    -Pandroid.testInstrumentationRunnerArguments.hostUrl="$ATH_TEST_HOST_URL" \
    -Pandroid.testInstrumentationRunnerArguments.issuer="$ATH_TEST_ISSUER")
}

# 3. A shrunk release APK, and 16 KB alignment of every native library in it.
example :app:assembleRelease
APK="$ANDROID/example/app/build/outputs/apk/release/app-release.apk"
"$BUILD_TOOLS/zipalign" -c -P 16 4 "$APK" || { echo "the APK is not aligned for 16 KB pages" >&2; exit 1; }
UNPACKED="$OUT/apk-libraries"
rm -rf "${UNPACKED:?}"
mkdir -p "$UNPACKED"
(cd "$UNPACKED" && unzip -q "$APK" 'lib/*')
alignment_report=""
while IFS= read -r library; do
  relative="${library#"$UNPACKED"/}"
  aligned=true
  if ! "$NDK_BIN/llvm-readelf" -lW "$library" | awk '$1 == "LOAD" && $NF != "0x4000" && $NF != "0x10000" { bad = 1 } END { exit bad }'; then
    aligned=false
  fi
  alignment_report="$alignment_report{\"library\":\"$relative\",\"aligned_16k\":$aligned},"
  echo "$relative: aligned for 16 KB pages: $aligned"
done < <(find "$UNPACKED/lib" -name '*.so' | sort)
if echo "$alignment_report" | grep -q '"aligned_16k":false'; then
  echo "a native library in the APK is not aligned for 16 KB pages" >&2
  exit 1
fi

# 4. The library's tests through the installed copy: debug, then the shrunk release build.
results=""
for build in debug release; do
  rm -rf "${ANDROID:?}/example/app/build/outputs/connected_android_test_additional_output"
  task="connectedDebugAndroidTest"
  [ "$build" = release ] && task="connectedReleaseAndroidTest"
  example ":app:$task" -Pexample.testBuildType="$build"
  for report in "$ANDROID"/example/app/build/outputs/androidTest-results/connected/"$build"/TEST-*.xml; do
    summary="$(grep -o '<testsuites [^>]*>' "$report" | grep -o 'tests="[0-9]*" failures="[0-9]*" errors="[0-9]*" skipped="[0-9]*"')"
    device="$(basename "$report" .xml)"
    echo "$build $device: $summary"
    if ! echo "$summary" | grep -q 'failures="0" errors="0" skipped="0"'; then
      echo "the $build tests failed on ${device#TEST-}; see $report" >&2
      exit 1
    fi
    results="$results{\"build\":\"$build\",\"device\":\"${device#TEST-}\",\"result\":\"${summary//\"/}\"},"
  done
  while IFS= read -r -d '' phone_file; do
    "$ROOT/mobile/scripts/roundtrip.sh" verify "$FIXTURES/roundtrip" "$phone_file"
  done < <(find "$ANDROID/example/app/build/outputs/connected_android_test_additional_output" -name phone-edited.ath.sqlite -print0)
done

sha() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
cat > "$OUT/android-report.json" <<REPORT
{
  "version": "$VERSION",
  "commit": "$COMMIT",
  "coordinate": "ai.athleticstandard:athleticstandard:$VERSION",
  "aar_sha256": "$(sha "$ARTIFACTS/athleticstandard-$VERSION.aar")",
  "pom_sha256": "$(sha "$POM")",
  "abis": ["arm64-v8a", "x86_64"],
  "min_sdk": 24,
  "ndk": "29.0.14206865",
  "rust": "$(rustc --version)",
  "uniffi": "$(sed -n 's/^uniffi = "=\(.*\)"/\1/p' "$ROOT/mobile/Cargo.toml")",
  "apk_native_libraries": [${alignment_report%,}],
  "installed_tests": [${results%,}]
}
REPORT
echo "staged ai.athleticstandard:athleticstandard:$VERSION in $OUT/maven"
