#!/usr/bin/env bash
# Use a released `ath-host` executable the way an operator would (D385). It must
# print the release version, start with its settings in ATH_HOST_SETTINGS and
# records in an empty folder, and answer /v1/capabilities. On Linux and macOS it
# must also stop cleanly on SIGTERM, the signal container platforms and service
# managers send. Windows has no SIGTERM, so there the script ends the process.
#
# Usage: tools/host-archive-smoke.sh <ath-host executable> <version>
#
# The host contacts no sign-in provider until a request carries a token, so the
# addresses in the settings below are invented and never reached.
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <ath-host executable> <version>" >&2
  exit 2
fi

host="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
version="$2"
# A private folder with no symbolic link in its path; the host refuses links.
work="$(mktemp -d "${TMPDIR:-/tmp}/ath-host-smoke.XXXXXX")"
work="$(cd "$work" && pwd -P)"
data="$work/data"
windows=false
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*)
    windows=true
    # The Windows program reads Windows paths, not Git Bash's.
    data="$(cygpath -m "$data")"
    ;;
esac

fail() {
  echo "host-archive-smoke: $*" >&2
  [ -f "$work/serve.log" ] && cat "$work/serve.log" >&2
  exit 1
}

echo "== ath-host --version"
found="$("$host" --version)"
[ "$found" = "ath-host $version" ] || fail "ath-host --version printed '$found', not 'ath-host $version'"
echo "$found"

disclosure="Smoke test of a release archive, keeping records in a temporary folder."
export ATH_HOST_SETTINGS="{
  \"listen\": \"127.0.0.1:0\",
  \"public_url\": \"https://records.example.org\",
  \"data_directory\": \"$data\",
  \"operator_disclosure\": \"$disclosure\",
  \"storage\": { \"kind\": \"directory\" },
  \"sign_in\": { \"issuer\": \"https://sign-in.example.org\", \"audience\": \"https://records.example.org\" }
}"

echo "== ath-host serve, with the settings in ATH_HOST_SETTINGS"
"$host" serve 2> "$work/serve.log" &
pid=$!
# The host listens on a free port and names it on standard error.
address=""
for _ in $(seq 1 100); do
  address="$(sed -n 's/^ath-host .* listening on //p' "$work/serve.log" | tr -d '\r')"
  [ -n "$address" ] && break
  kill -0 "$pid" 2> /dev/null || fail "ath-host serve exited before it listened"
  sleep 0.1
done
[ -n "$address" ] || fail "ath-host serve did not listen within 10 seconds"

curl -fsS "http://$address/v1/capabilities" > "$work/capabilities.json" || fail "no answer from /v1/capabilities"
grep -qF "\"operator_disclosure\":\"$disclosure\"" "$work/capabilities.json" ||
  fail "/v1/capabilities does not show the settings: $(cat "$work/capabilities.json")"
grep -qF '"storage":"directory"' "$work/capabilities.json" || fail "/v1/capabilities does not name folder storage"
echo "/v1/capabilities answered from $address"

if [ "$windows" = true ]; then
  kill "$pid"
  wait "$pid" || true
else
  echo "== SIGTERM"
  kill -TERM "$pid"
  status=0
  wait "$pid" || status=$?
  [ "$status" -eq 0 ] || fail "ath-host exited with status $status after SIGTERM"
  grep -qx 'ath-host stopped' "$work/serve.log" || fail "ath-host did not say it stopped"
  echo "ath-host stopped cleanly"
fi

echo "host-archive-smoke: every step passed in $work"
