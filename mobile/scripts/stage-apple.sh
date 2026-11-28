#!/bin/bash
# Stage the Swift package for a release and install it as an app would (D332).
#
# Usage: mobile/scripts/stage-apple.sh <output folder> [--mac-only]
#
# Writes to the output folder:
#   AthleticStandardFFI-<version>.xcframework.zip  the release asset, with fixed file
#                                                   times so equal input gives equal bytes
#   athleticstandard-swift/                         the Swift package repository as
#                                                   released: its manifest names the asset
#                                                   by address and checksum
#   athleticstandard-swift-staged/                  the same repository, its manifest
#                                                   pointing at the zip inside it, tagged
#                                                   with the version
#   consumer/                                       a package that resolves the staged
#                                                   repository by version and runs the
#                                                   package tests against it
#   apple-report.json                               hashes, targets, versions, test results
#
# The two manifests differ only in the binary target line; the script checks that.
# Nothing is published. --mac-only leaves out the iPhone simulator run.

set -euo pipefail

OUT="${1:?usage: $0 <output folder> [--mac-only]}"
MAC_ONLY="${2:-}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
if ! command -v cargo > /dev/null && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/mobile/Cargo.toml" | head -n 1)"
COMMIT="$(git -C "$ROOT" rev-parse HEAD)"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd -P)"

"$ROOT/mobile/scripts/build-apple.sh" release

ZIP="AthleticStandardFFI-$VERSION.xcframework.zip"
rm -f "${OUT:?}/${ZIP:?}"
(
  cd "$ROOT/mobile/swift/build"
  find AthleticStandardFFI.xcframework -exec touch -h -t 202601010000 {} +
  find AthleticStandardFFI.xcframework -type f | LC_ALL=C sort | zip -q -X -D "$OUT/$ZIP" -@
)
CHECKSUM="$(shasum -a 256 "$OUT/$ZIP" | cut -d ' ' -f 1)"
computed="$(cd "$OUT" && swift package compute-checksum "$ZIP")"
[ "$computed" = "$CHECKSUM" ] || { echo "swift computes $computed, not $CHECKSUM" >&2; exit 1; }

package_repository() {
  rm -rf "${1:?}"
  "$ROOT/mobile/scripts/swift-package-repository.sh" "$1" "$VERSION" "$COMMIT" "$CHECKSUM" "$2"
}

ASSET_URL="https://github.com/mwhitham/ath/releases/download/v$VERSION/$ZIP"
package_repository "$OUT/athleticstandard-swift" \
  ".binaryTarget(name: \"AthleticStandardFFI\", url: \"$ASSET_URL\", checksum: \"$CHECKSUM\")"
package_repository "$OUT/athleticstandard-swift-staged" \
  ".binaryTarget(name: \"AthleticStandardFFI\", path: \"$ZIP\")"
cp "$OUT/$ZIP" "$OUT/athleticstandard-swift-staged/$ZIP"
differences="$(diff "$OUT/athleticstandard-swift/Package.swift" "$OUT/athleticstandard-swift-staged/Package.swift" | grep -c '^[<>]' || true)"
[ "$differences" = 2 ] || { echo "the manifests differ in more than the binary target line" >&2; exit 1; }
(
  cd "$OUT/athleticstandard-swift-staged"
  git init -q
  git add -A
  git -c user.name="Athletic Standard staging" -c user.email="staging@localhost" commit -q -m "Athletic Standard $VERSION"
  git tag "$VERSION"
)

# An app's view: a package that depends on the staged repository by version.
CONSUMER="$OUT/consumer"
rm -rf "${CONSUMER:?}"
mkdir -p "$CONSUMER/Tests"
cp -R "$ROOT/mobile/swift/Tests/AthleticStandardTests" "$ROOT/mobile/swift/Tests/AthleticStandardHostTests" "$CONSUMER/Tests/"
cat > "$CONSUMER/Package.swift" <<MANIFEST
// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "AthleticStandardConsumer",
    platforms: [.iOS(.v17), .macOS(.v14)],
    dependencies: [.package(url: "file://$OUT/athleticstandard-swift-staged", exact: "$VERSION")],
    targets: [
        .testTarget(
            name: "AthleticStandardTests",
            dependencies: [.product(name: "AthleticStandard", package: "athleticstandard-swift-staged")]),
        .testTarget(
            name: "AthleticStandardHostTests",
            dependencies: [.product(name: "AthleticStandardHost", package: "athleticstandard-swift-staged")]),
    ]
)
MANIFEST

FIXTURES="$ROOT/target/mobile-fixtures"
rm -rf "${FIXTURES:?}"
ATH_MOBILE_FIXTURES="$FIXTURES" cargo test --locked -p athleticstandard-mobile --test fixtures \
  --manifest-path "$ROOT/Cargo.toml"
cargo build --locked --bin ath --manifest-path "$ROOT/Cargo.toml"
"$ROOT/mobile/scripts/roundtrip.sh" create "$FIXTURES/roundtrip"
ROUNDTRIP_OUT="$ROOT/target/mobile-roundtrip/installed"
rm -rf "${ROUNDTRIP_OUT:?}"
HOST_ENV="$ROOT/target/host-test"
"$ROOT/mobile/scripts/host-test-env.sh" start "$HOST_ENV"
trap '"$ROOT/mobile/scripts/host-test-env.sh" stop "$HOST_ENV"' EXIT
set -a
# shellcheck disable=SC1091
source "$HOST_ENV/env"
set +a
SWIFT_TEST_FLAGS=()
PLUGINS="$(xcode-select -p)/usr/lib/swift/host/plugins/testing"
[ -d "$PLUGINS" ] && SWIFT_TEST_FLAGS=(-Xswiftc -plugin-path -Xswiftc "$PLUGINS")
status=0
(
  cd "$CONSUMER"
  ATH_MOBILE_FIXTURES="$FIXTURES" ATH_MOBILE_ROUNDTRIP_OUT="$ROUNDTRIP_OUT/mac" swift test "${SWIFT_TEST_FLAGS[@]}"
) > "$OUT/consumer-mac.log" 2>&1 || status=$?
grep -E 'Test run with|run,|calculations:' "$OUT/consumer-mac.log" || true
if [ "$status" -ne 0 ]; then
  echo "the installed package tests failed; see $OUT/consumer-mac.log" >&2
  exit 1
fi
"$ROOT/mobile/scripts/roundtrip.sh" verify "$FIXTURES/roundtrip" "$ROUNDTRIP_OUT/mac/phone-edited.ath.sqlite"

SIMULATOR_RESULT="not run (--mac-only)"
if [ "$MAC_ONLY" != "--mac-only" ]; then
  if ! xcodebuild -version > /dev/null 2>&1; then
    echo "iPhone simulator tests cannot run: xcodebuild is not usable. Accept Xcode's license or pass --mac-only." >&2
    exit 1
  fi
  SIMULATOR="${SIMULATOR:-$(xcrun simctl list devices available | awk -F'[()]' '/iPhone/ { print $2; exit }')}"
  (
    cd "$CONSUMER"
    TEST_RUNNER_ATH_MOBILE_FIXTURES="$FIXTURES" TEST_RUNNER_ATH_MOBILE_ROUNDTRIP_OUT="$ROUNDTRIP_OUT/simulator" \
      TEST_RUNNER_ATH_TEST_HOST_URL="$ATH_TEST_HOST_URL" TEST_RUNNER_ATH_TEST_ISSUER="$ATH_TEST_ISSUER" \
      xcodebuild test -scheme AthleticStandardConsumer -destination "platform=iOS Simulator,id=$SIMULATOR" \
      -derivedDataPath "$OUT/consumer-xcode"
  ) > "$OUT/consumer-simulator.log" 2>&1
  "$ROOT/mobile/scripts/roundtrip.sh" verify "$FIXTURES/roundtrip" "$ROUNDTRIP_OUT/simulator/phone-edited.ath.sqlite"
  SIMULATOR_RESULT="passed on simulator $SIMULATOR"
fi

slice_report() {
  local library="$ROOT/mobile/swift/build/AthleticStandardFFI.xcframework/$1/libathleticstandard_mobile.a"
  printf '{"identifier":"%s","architectures":"%s","sha256":"%s"}' "$1" "$(lipo -archs "$library")" \
    "$(shasum -a 256 "$library" | cut -d ' ' -f 1)"
}
GENERATED="$ROOT/mobile/swift/Sources/AthleticStandard/Generated/AthleticStandard.swift"
cat > "$OUT/apple-report.json" <<REPORT
{
  "version": "$VERSION",
  "commit": "$COMMIT",
  "asset": "$ZIP",
  "asset_sha256": "$CHECKSUM",
  "asset_url": "$ASSET_URL",
  "slices": [$(slice_report ios-arm64), $(slice_report ios-arm64_x86_64-simulator), $(slice_report macos-arm64_x86_64)],
  "generated_swift_sha256": "$(shasum -a 256 "$GENERATED" | cut -d ' ' -f 1)",
  "rust": "$(rustc --version)",
  "uniffi": "$(sed -n 's/^uniffi = "=\(.*\)"/\1/p' "$ROOT/mobile/Cargo.toml")",
  "swift": "$(swift --version 2>&1 | head -n 1 | sed 's/"/\\"/g')",
  "installed_mac_tests": "$(grep -E 'Test run with' "$OUT/consumer-mac.log" | tr '\n' ';' | sed 's/"/\\"/g')",
  "installed_simulator_tests": "$SIMULATOR_RESULT"
}
REPORT
echo "staged $VERSION: $OUT/$ZIP ($CHECKSUM)"
