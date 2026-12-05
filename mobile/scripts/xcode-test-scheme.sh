#!/bin/bash
# Print the Xcode scheme that runs every test of the Swift package in a folder.
#
# Usage: mobile/scripts/xcode-test-scheme.sh <package folder> <package name>
#
# Xcode makes a package's schemes itself: a `<name>-Package` scheme with every
# target when the package has several products, otherwise a scheme named after
# the package. The script prefers the first, then the second, then the only
# scheme there is. It writes the list to standard error, for the log.

set -euo pipefail

FOLDER="${1:?usage: $0 <package folder> <package name>}"
NAME="${2:?usage: $0 <package folder> <package name>}"
LIST="$(cd "$FOLDER" && xcodebuild -list -json)"
echo "$LIST" >&2
python3 - "$LIST" "$NAME" <<'CHOOSE'
import json
import sys

listing = json.loads(sys.argv[1])
container = listing.get("workspace") or listing.get("project") or {}
schemes = container.get("schemes", [])
name = sys.argv[2]
for wanted in (f"{name}-Package", name):
    if wanted in schemes:
        print(wanted)
        sys.exit(0)
if len(schemes) == 1:
    print(schemes[0])
    sys.exit(0)
sys.exit(f"no scheme runs every test of {name}; Xcode lists: {', '.join(schemes) or 'none'}")
CHOOSE
