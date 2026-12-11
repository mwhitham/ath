#!/bin/bash
# Build the native library for the Swift package (D331, D332).
#
# Builds static libraries for iPhone (arm64), the iPhone simulator (arm64 and
# x86_64), and macOS (arm64 and x86_64), generates the Swift bindings with the
# locked UniFFI version, and assembles them as
# mobile/swift/build/AthleticStandardFFI.xcframework. The generated Swift goes to
# mobile/swift/Sources/AthleticStandard/Generated/. Neither is committed (D327).
#
# UniFFI writes one Swift file and one C header for each crate: the phone
# library (AthleticStandard.swift) and the core's record and result types
# (AthleticStandardCore.swift, D329). Both Swift files compile into the one
# AthleticStandard module, and one C module lists both headers.
#
# Usage: mobile/scripts/build-apple.sh [debug|release]
#
# The XCFramework is assembled directly rather than with
# `xcodebuild -create-xcframework`, so the same files give the same bytes and the
# build does not need Xcode's command-line license. The iPhone SDKs come from the
# Xcode installation named by DEVELOPER_DIR, or from /Applications/Xcode.app.

set -euo pipefail

PROFILE="${1:-release}"
case "$PROFILE" in
  debug) CARGO_PROFILE=dev; PROFILE_DIR=debug ;;
  release) CARGO_PROFILE=release; PROFILE_DIR=release ;;
  *) echo "usage: $0 [debug|release]" >&2; exit 2 ;;
esac

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# Cargo builds into CARGO_TARGET_DIR when it is set.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
SWIFT_DIR="$ROOT/mobile/swift"
OUT="$SWIFT_DIR/build"
FRAMEWORK="$OUT/AthleticStandardFFI.xcframework"
GENERATED="$SWIFT_DIR/Sources/AthleticStandard/Generated"
LIB=libathleticstandard_mobile.a
IOS_FLOOR=17.0
MACOS_FLOOR=14.0

# The Xcode installation that holds the iPhone SDKs.
if [ -z "${DEVELOPER_DIR:-}" ]; then
  selected="$(xcode-select -p 2>/dev/null || true)"
  if [ -d "$selected/Platforms/iPhoneOS.platform" ]; then
    DEVELOPER_DIR="$selected"
  else
    DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
  fi
fi

sdk_path() {
  local sdk="$1" platform="$2"
  local found
  if found="$(DEVELOPER_DIR="$DEVELOPER_DIR" xcrun --sdk "$sdk" --show-sdk-path 2>/dev/null)" && [ -d "$found" ]; then
    echo "$found"
    return
  fi
  found="$DEVELOPER_DIR/Platforms/$platform.platform/Developer/SDKs/$platform.sdk"
  if [ ! -d "$found" ]; then
    echo "no $platform SDK at $found; set DEVELOPER_DIR to an Xcode installation" >&2
    exit 1
  fi
  echo "$found"
}

IPHONEOS_SDK="$(sdk_path iphoneos iPhoneOS)"
SIMULATOR_SDK="$(sdk_path iphonesimulator iPhoneSimulator)"
MACOS_SDK="$(xcrun --sdk macosx --show-sdk-path)"

build_static() {
  local target="$1" sdk="$2"
  echo "building $target"
  SDKROOT="$sdk" IPHONEOS_DEPLOYMENT_TARGET="$IOS_FLOOR" MACOSX_DEPLOYMENT_TARGET="$MACOS_FLOOR" \
    cargo rustc --locked -p athleticstandard-mobile --lib --crate-type staticlib \
    --target "$target" --profile "$CARGO_PROFILE" --manifest-path "$ROOT/Cargo.toml"
}

cd "$ROOT"
build_static aarch64-apple-ios "$IPHONEOS_SDK"
build_static aarch64-apple-ios-sim "$SIMULATOR_SDK"
build_static x86_64-apple-ios "$SIMULATOR_SDK"
build_static aarch64-apple-darwin "$MACOS_SDK"
build_static x86_64-apple-darwin "$MACOS_SDK"

# The bindings come from the metadata in a library built for this Mac. They do
# not depend on the target, so one copy serves every slice.
cargo build --locked -p athleticstandard-mobile --profile "$CARGO_PROFILE"
cargo build --locked -p athleticstandard-uniffi-bindgen
BINDINGS="$OUT/bindings"
rm -rf "$BINDINGS"
mkdir -p "$BINDINGS"
"$TARGET_DIR/debug/uniffi-bindgen" generate --no-format --language swift \
  --library "$TARGET_DIR/$PROFILE_DIR/libathleticstandard_mobile.dylib" --out-dir "$BINDINGS"

rm -rf "$FRAMEWORK" "$GENERATED"
mkdir -p "$FRAMEWORK" "$GENERATED"
cp "$BINDINGS/AthleticStandard.swift" "$BINDINGS/AthleticStandardCore.swift" "$GENERATED/"

# The C module for both headers. UniFFI writes one module map for each crate,
# each naming only its own header.
MODULE_MAP="$BINDINGS/module.modulemap"
cat > "$MODULE_MAP" <<'MAP'
module AthleticStandardFFI {
    header "AthleticStandardFFI.h"
    header "AthleticStandardCoreFFI.h"
    export *
    use "Darwin"
    use "_Builtin_stdbool"
    use "_Builtin_stdint"
}
MAP

slice() {
  local identifier="$1"
  shift
  local dir="$FRAMEWORK/$identifier"
  mkdir -p "$dir/Headers"
  cp "$BINDINGS/AthleticStandardFFI.h" "$BINDINGS/AthleticStandardCoreFFI.h" "$dir/Headers/"
  cp "$MODULE_MAP" "$dir/Headers/module.modulemap"
  if [ "$#" -eq 1 ]; then
    cp "$TARGET_DIR/$1/$PROFILE_DIR/$LIB" "$dir/$LIB"
  else
    local inputs=()
    for target in "$@"; do inputs+=("$TARGET_DIR/$target/$PROFILE_DIR/$LIB"); done
    lipo -create "${inputs[@]}" -output "$dir/$LIB"
  fi
}

slice ios-arm64 aarch64-apple-ios
slice ios-arm64_x86_64-simulator aarch64-apple-ios-sim x86_64-apple-ios
slice macos-arm64_x86_64 aarch64-apple-darwin x86_64-apple-darwin

library_entry() {
  local identifier="$1" platform="$2" variant="$3"
  shift 3
  echo "		<dict>"
  echo "			<key>BinaryPath</key>"
  echo "			<string>$LIB</string>"
  echo "			<key>HeadersPath</key>"
  echo "			<string>Headers</string>"
  echo "			<key>LibraryIdentifier</key>"
  echo "			<string>$identifier</string>"
  echo "			<key>LibraryPath</key>"
  echo "			<string>$LIB</string>"
  echo "			<key>SupportedArchitectures</key>"
  echo "			<array>"
  for architecture in "$@"; do echo "				<string>$architecture</string>"; done
  echo "			</array>"
  echo "			<key>SupportedPlatform</key>"
  echo "			<string>$platform</string>"
  if [ -n "$variant" ]; then
    echo "			<key>SupportedPlatformVariant</key>"
    echo "			<string>$variant</string>"
  fi
  echo "		</dict>"
}

{
  echo '<?xml version="1.0" encoding="UTF-8"?>'
  echo '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">'
  echo '<plist version="1.0">'
  echo '<dict>'
  echo '	<key>AvailableLibraries</key>'
  echo '	<array>'
  library_entry ios-arm64 ios "" arm64
  library_entry ios-arm64_x86_64-simulator ios simulator arm64 x86_64
  library_entry macos-arm64_x86_64 macos "" arm64 x86_64
  echo '	</array>'
  echo '	<key>CFBundlePackageType</key>'
  echo '	<string>XFWK</string>'
  echo '	<key>XCFrameworkFormatVersion</key>'
  echo '	<string>1.0</string>'
  echo '</dict>'
  echo '</plist>'
} > "$FRAMEWORK/Info.plist"
plutil -lint "$FRAMEWORK/Info.plist" > /dev/null

for identifier in ios-arm64 ios-arm64_x86_64-simulator macos-arm64_x86_64; do
  echo "$identifier: $(lipo -archs "$FRAMEWORK/$identifier/$LIB")"
done
echo "wrote $FRAMEWORK"
echo "wrote $GENERATED/AthleticStandard.swift and $GENERATED/AthleticStandardCore.swift"
