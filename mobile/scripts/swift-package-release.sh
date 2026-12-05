#!/bin/bash
# Write the files a Swift package release commit adds or changes (D332).
#
# Usage: mobile/scripts/swift-package-release.sh <folder> <binary target line>
#
# <binary target line> replaces the binary target in the root Package.swift, such as
# `.binaryTarget(name: "AthleticStandardFFI", url: "...", checksum: "...")`. The
# folder gets that Package.swift and the generated Swift that
# mobile/scripts/build-apple.sh wrote, at their paths in the repository. The
# script checks that the manifest differs from the root one in that line only.
# stage-apple.sh and the release use it, so the staged and released commits hold
# the same files.

set -euo pipefail

FOLDER="${1:?folder}"
BINARY="${2:?binary target line}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
GENERATED=mobile/swift/Sources/AthleticStandard/Generated
DEVELOPMENT='        .binaryTarget(name: "AthleticStandardFFI", path: "mobile/swift/build/AthleticStandardFFI.xcframework"),'

[ "$(grep -cxF "$DEVELOPMENT" "$ROOT/Package.swift")" = 1 ] ||
  { echo "Package.swift does not have the development binary target line" >&2; exit 1; }
for file in AthleticStandard.swift AthleticStandardCore.swift; do
  [ -f "$ROOT/$GENERATED/$file" ] || { echo "no $GENERATED/$file; run build-apple.sh first" >&2; exit 1; }
done

mkdir -p "$FOLDER/$GENERATED"
awk -v development="$DEVELOPMENT" -v binary="        $BINARY," '$0 == development { print binary; next } { print }' \
  "$ROOT/Package.swift" > "$FOLDER/Package.swift"
changed="$(diff "$ROOT/Package.swift" "$FOLDER/Package.swift" | grep -c '^[<>]' || true)"
[ "$changed" = 2 ] || { echo "the release manifest differs in more than the binary target line" >&2; exit 1; }
cp "$ROOT/$GENERATED/AthleticStandard.swift" "$ROOT/$GENERATED/AthleticStandardCore.swift" "$FOLDER/$GENERATED/"
