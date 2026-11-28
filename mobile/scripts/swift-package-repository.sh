#!/bin/bash
# Write the Swift package repository's files for one release (D332).
#
# Usage: mobile/scripts/swift-package-repository.sh <folder> <version> <commit> <checksum> <binary target>
#
# <binary target> is the manifest's binary target line, such as
# `.binaryTarget(name: "AthleticStandardFFI", url: "...", checksum: "...")`.
# stage-apple.sh and release-mobile-packages.yml both call this, so the staged and
# the released repositories are written the same way.

set -euo pipefail

FOLDER="${1:?folder}"
VERSION="${2:?version}"
COMMIT="${3:?commit}"
CHECKSUM="${4:?checksum}"
BINARY="${5:?binary target line}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"

render() {
  sed -e "s|@VERSION@|$VERSION|g" -e "s|@COMMIT@|$COMMIT|g" -e "s|@CHECKSUM@|$CHECKSUM|g" \
    -e "s|@BINARY_TARGET@|$BINARY|" "$1"
}

mkdir -p "$FOLDER"
rm -rf "${FOLDER:?}/Sources"
mkdir -p "$FOLDER/Sources"
cp -R "$ROOT/mobile/swift/Sources/AthleticStandard" "$ROOT/mobile/swift/Sources/AthleticStandardHost" "$FOLDER/Sources/"
render "$ROOT/mobile/swift/release/Package.swift.in" > "$FOLDER/Package.swift"
render "$ROOT/mobile/swift/release/README.md.in" > "$FOLDER/README.md"
cp "$ROOT/LICENSE" "$FOLDER/LICENSE"
