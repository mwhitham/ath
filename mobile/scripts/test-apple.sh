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

cd "$ROOT/mobile/swift"
ATH_MOBILE_FIXTURES="$FIXTURES" swift test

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
# xcodebuild passes TEST_RUNNER_ variables to the test process without the prefix.
TEST_RUNNER_ATH_MOBILE_FIXTURES="$FIXTURES" xcodebuild test -scheme AthleticStandard \
  -destination "platform=iOS Simulator,id=$SIMULATOR" -derivedDataPath "$ROOT/mobile/swift/.build/xcode" \
  | tail -n 40
