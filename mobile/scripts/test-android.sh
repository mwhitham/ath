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

cd "$ROOT/mobile/android"
./gradlew --no-daemon :athleticstandard:connectedDebugAndroidTest \
  -Pathleticstandard.rustProfile="$PROFILE" -Pathleticstandard.fixtures="$FIXTURES"
report="$(ls athleticstandard/build/outputs/androidTest-results/connected/debug/TEST-*.xml | head -n 1)"
grep -o '<testsuites [^>]*>' "$report"
