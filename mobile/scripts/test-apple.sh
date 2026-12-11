#!/bin/bash
# Test the Swift package: the fixture bundle, then the Swift tests on this Mac and
# on an iPhone simulator (D333).
#
# Usage: mobile/scripts/test-apple.sh [--mac-only] [debug|release]
#
# The simulator run needs a full Xcode whose license has been accepted
# (`sudo xcodebuild -license accept`). `--mac-only` leaves it out and says so.
# SIMULATOR names the simulator device (default: the first available iPhone).

set -euo pipefail

MAC_ONLY=0
if [ "${1:-}" = "--mac-only" ]; then
  MAC_ONLY=1
  shift
fi
PROFILE="${1:-debug}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIXTURES="$ROOT/target/mobile-fixtures"

if ! command -v cargo > /dev/null && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

"$ROOT/mobile/scripts/build-apple.sh" "$PROFILE"
rm -rf "$FIXTURES"
ATH_MOBILE_FIXTURES="$FIXTURES" cargo test --locked -p athleticstandard-mobile --test fixtures \
  --manifest-path "$ROOT/Cargo.toml"
# The desktop half of the round trip: the desktop `ath` creates the file.
cargo build --locked --bin ath --manifest-path "$ROOT/Cargo.toml"
"$ROOT/mobile/scripts/roundtrip.sh" create "$FIXTURES/roundtrip"
ROUNDTRIP_OUT="$ROOT/target/mobile-roundtrip"
rm -rf "$ROUNDTRIP_OUT"
mkdir -p "$ROUNDTRIP_OUT"

# A real ath-host and the test sign-in provider for the host client tests.
HOST_ENV="$ROOT/target/host-test"
"$ROOT/mobile/scripts/host-test-env.sh" start "$HOST_ENV"
trap '"$ROOT/mobile/scripts/host-test-env.sh" stop "$HOST_ENV"' EXIT
set -a
# shellcheck disable=SC1091
source "$HOST_ENV/env"
set +a

cd "$ROOT"
# Some Command Line Tools releases leave the Swift Testing macro plugin out of
# the search path; naming its folder is harmless when it is already found.
# Expanded as ${SWIFT_TEST_FLAGS[@]+...}: macOS bash 3.2 calls an empty list unset under set -u.
SWIFT_TEST_FLAGS=()
PLUGINS="$(xcode-select -p)/usr/lib/swift/host/plugins/testing"
if [ -d "$PLUGINS" ]; then
  SWIFT_TEST_FLAGS=(-Xswiftc -plugin-path -Xswiftc "$PLUGINS")
fi
ATH_MOBILE_FIXTURES="$FIXTURES" ATH_MOBILE_ROUNDTRIP_OUT="$ROUNDTRIP_OUT/mac" swift test ${SWIFT_TEST_FLAGS[@]+"${SWIFT_TEST_FLAGS[@]}"}
# The desktop `ath` checks the file the phone library saved.
"$ROOT/mobile/scripts/roundtrip.sh" verify "$FIXTURES/roundtrip" "$ROUNDTRIP_OUT/mac/phone-edited.ath.sqlite"

if [ "$MAC_ONLY" = 1 ]; then
  echo "iPhone simulator tests not run (--mac-only)"
  exit 0
fi
if ! xcodebuild -version > /dev/null 2>&1; then
  echo "iPhone simulator tests cannot run: xcodebuild is not usable here." >&2
  echo "Select Xcode (sudo xcode-select -s /Applications/Xcode.app) and accept its license" >&2
  echo "(sudo xcodebuild -license accept), or pass --mac-only." >&2
  exit 1
fi
SIMULATOR="${SIMULATOR:-$(xcrun simctl list devices available | awk -F'[()]' '/iPhone/ { print $2; exit }')}"
if [ -z "$SIMULATOR" ]; then
  echo "no available iPhone simulator" >&2
  exit 1
fi
SCHEME="$("$ROOT/mobile/scripts/xcode-test-scheme.sh" "$ROOT" AthleticStandard)"
echo "simulator $SIMULATOR, scheme $SCHEME"
# xcodebuild passes TEST_RUNNER_ variables to the test process without the prefix.
TEST_RUNNER_ATH_MOBILE_FIXTURES="$FIXTURES" TEST_RUNNER_ATH_MOBILE_ROUNDTRIP_OUT="$ROUNDTRIP_OUT/simulator" \
  TEST_RUNNER_ATH_TEST_HOST_URL="$ATH_TEST_HOST_URL" TEST_RUNNER_ATH_TEST_ISSUER="$ATH_TEST_ISSUER" \
  xcodebuild test -scheme "$SCHEME" \
  -destination "platform=iOS Simulator,id=$SIMULATOR" -derivedDataPath "$ROOT/.build/xcode" \
  | tail -n 40
"$ROOT/mobile/scripts/roundtrip.sh" verify "$FIXTURES/roundtrip" "$ROUNDTRIP_OUT/simulator/phone-edited.ath.sqlite"
