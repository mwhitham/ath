#!/bin/bash
# Test the Android library on a connected phone or a running emulator: the
# fixture bundle, then the instrumented tests (D333).
#
# Usage: mobile/scripts/test-android.sh [debug|release]
#
# ANDROID_HOME names the SDK and JAVA_HOME a JDK 17 or later. ANDROID_SERIAL
# picks the device when more than one is connected.

set -euo pipefail

PROFILE="${1:-debug}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIXTURES="$ROOT/target/mobile-fixtures"

if ! command -v cargo > /dev/null && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

rm -rf "$FIXTURES"
ATH_MOBILE_FIXTURES="$FIXTURES" cargo test --locked -p athleticstandard-mobile --test fixtures \
  --manifest-path "$ROOT/Cargo.toml"
# The desktop half of the round trip: the desktop `ath` creates the file.
cargo build --locked --bin ath --manifest-path "$ROOT/Cargo.toml"
"$ROOT/mobile/scripts/roundtrip.sh" create "$FIXTURES/roundtrip"

# A real ath-host and the test sign-in provider on this computer, forwarded to
# each device's own 127.0.0.1 so the same addresses work on both sides.
HOST_ENV="$ROOT/target/host-test"
"$ROOT/mobile/scripts/host-test-env.sh" start "$HOST_ENV"
trap '"$ROOT/mobile/scripts/host-test-env.sh" stop "$HOST_ENV"' EXIT
# shellcheck disable=SC1091
source "$HOST_ENV/env"
for device in $(adb devices | awk 'NR > 1 && $2 == "device" { print $1 }'); do
  adb -s "$device" reverse "tcp:$ATH_TEST_HOST_PORT" "tcp:$ATH_TEST_HOST_PORT" > /dev/null
  adb -s "$device" reverse "tcp:$ATH_TEST_ISSUER_PORT" "tcp:$ATH_TEST_ISSUER_PORT" > /dev/null
done

cd "$ROOT/mobile/android"
rm -rf athleticstandard/build/outputs/connected_android_test_additional_output
./gradlew --no-daemon :athleticstandard:connectedDebugAndroidTest \
  -Pathleticstandard.rustProfile="$PROFILE" -Pathleticstandard.fixtures="$FIXTURES" \
  -Pandroid.testInstrumentationRunnerArguments.hostUrl="$ATH_TEST_HOST_URL" \
  -Pandroid.testInstrumentationRunnerArguments.issuer="$ATH_TEST_ISSUER"
for report in athleticstandard/build/outputs/androidTest-results/connected/debug/TEST-*.xml; do
  grep -o '<testsuites [^>]*>' "$report"
done
# The desktop `ath` checks the file each device saved. The Gradle run copies the
# tests' additional output folder back from the device.
found=0
while IFS= read -r -d '' phone_file; do
  "$ROOT/mobile/scripts/roundtrip.sh" verify "$FIXTURES/roundtrip" "$phone_file"
  found=$((found + 1))
done < <(find athleticstandard/build/outputs/connected_android_test_additional_output -name phone-edited.ath.sqlite -print0)
if [ "$found" -eq 0 ]; then
  echo "no device saved phone-edited.ath.sqlite" >&2
  exit 1
fi
