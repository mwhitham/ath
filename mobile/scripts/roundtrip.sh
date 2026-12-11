#!/bin/bash
# The desktop half of the phone round trip (D328).
#
#   mobile/scripts/roundtrip.sh create <folder>
#     The desktop `ath` creates <folder>/desktop.ath.sqlite with one manual RMSSD
#     reading of 61 ms, and writes <folder>/desktop.json naming its database ID and
#     the reading's record ID. The phone tests read both.
#
#   mobile/scripts/roundtrip.sh verify <folder> <phone file>
#     The desktop `ath` checks the file the phone saved: the same database ID, the
#     reading at revision 2 with 63 ms, its first revision kept, and every rule of
#     the format.
#
# ATH names the executable (default: target/debug/ath). The data is synthetic.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# Cargo builds into CARGO_TARGET_DIR when it is set.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
ATH="${ATH:-$TARGET_DIR/debug/ath}"
COMMAND="${1:-}"
FOLDER="${2:-}"
if [ -z "$FOLDER" ]; then
  echo "usage: $0 create <folder> | verify <folder> <phone file>" >&2
  exit 2
fi
mkdir -p "$FOLDER"
FOLDER="$(cd "$FOLDER" && pwd -P)"
DATABASE="$FOLDER/desktop.ath.sqlite"

json_field() {
  python3 -I -c 'import json, sys
value = json.load(sys.stdin)
for key in sys.argv[1:]:
    value = value[int(key)] if isinstance(value, list) else value[key]
print(value if not isinstance(value, bool) else str(value).lower())' "$@"
}

case "$COMMAND" in
  create)
    chmod 700 "$FOLDER"
    rm -f "$DATABASE" "$DATABASE-wal" "$DATABASE-shm" "$FOLDER/desktop.json"
    "$ATH" init --yes --name "Synthetic athlete" --timezone UTC --no-skill --file "$DATABASE" > /dev/null
    "$ATH" log RMSSD 61 ms --at 2026-11-01T07:00:00.000Z --file "$DATABASE" --yes > /dev/null
    database_id="$("$ATH" stats --file "$DATABASE" --json | json_field database_id)"
    record_id="$("$ATH" records list --file "$DATABASE" --type point_measurement --json | json_field records 0 record_id)"
    printf '{"database_id":"%s","record_id":"%s"}\n' "$database_id" "$record_id" > "$FOLDER/desktop.json"
    echo "desktop created $DATABASE with reading $record_id"
    ;;
  verify)
    PHONE_FILE="${3:?the phone file}"
    database_id="$(json_field database_id < "$FOLDER/desktop.json")"
    record_id="$(json_field record_id < "$FOLDER/desktop.json")"
    check="$("$ATH" check "$PHONE_FILE" --json)"
    [ "$(echo "$check" | json_field valid)" = true ] || { echo "ath check failed: $check" >&2; exit 1; }
    [ "$(echo "$check" | json_field metadata database_id)" = "$database_id" ] || {
      echo "the phone file has another database ID" >&2
      exit 1
    }
    shown="$("$ATH" records show "$record_id" --file "$PHONE_FILE" --history --json)"
    revision="$(echo "$shown" | json_field record current_revision)"
    value="$(echo "$shown" | json_field record data value standard_value)"
    first="$("$ATH" records show "$record_id" --file "$PHONE_FILE" --revision 1 --json |
      json_field shown_revision data value standard_value)"
    [ "$revision" = 2 ] || { echo "expected revision 2, found $revision" >&2; exit 1; }
    [ "$value" = 63 ] || { echo "expected 63 ms, found $value" >&2; exit 1; }
    [ "$first" = 61 ] || { echo "expected revision 1 to keep 61 ms, found $first" >&2; exit 1; }
    echo "desktop verified $PHONE_FILE: database $database_id, reading $record_id at revision 2 with 63 ms, revision 1 kept with 61 ms, ath check passed"
    ;;
  *)
    echo "usage: $0 create <folder> | verify <folder> <phone file>" >&2
    exit 2
    ;;
esac
