#!/usr/bin/env bash
# Check one platform's ath-host container image from the archive a release
# ships (D385). The image must print the release version, run as its own user,
# start with its settings in ATH_HOST_SETTINGS, answer /v1/capabilities, and
# stop cleanly when `docker stop` sends it SIGTERM.
#
# Usage: tools/container-smoke.sh <OCI archive> <version>
#
# The archive is the output of `docker buildx build --output type=oci`. skopeo
# copies it into Docker without changing it, so the image checked here is the
# one in the archive. Run it on a machine of the image's platform.
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <OCI archive> <version>" >&2
  exit 2
fi

archive="$1"
version="$2"
image="ath-host-smoke:$version"
name="ath-host-smoke-$$"
work="$(mktemp -d "${TMPDIR:-/tmp}/ath-host-container-smoke.XXXXXX")"

fail() {
  echo "container-smoke: $*" >&2
  docker logs "$name" > /dev/null 2>&1 && docker logs "$name" >&2
  exit 1
}
trap 'docker rm --force --volumes "$name" > /dev/null 2>&1 || true' EXIT

echo "== load $archive"
skopeo copy --quiet "oci-archive:$archive" "docker-daemon:$image"

echo "== ath-host --version"
found="$(docker run --rm "$image" --version)"
[ "$found" = "ath-host $version" ] || fail "the image printed '$found', not 'ath-host $version'"
echo "$found"

found="$(docker run --rm --entrypoint id "$image" -u)"
[ "$found" = 10001 ] || fail "the image runs as user $found, not the ath-host user 10001"
echo "runs as user $found"

disclosure="Smoke test of a release image, keeping records in the container's volume."
settings="{
  \"listen\": \"0.0.0.0:8080\",
  \"public_url\": \"https://records.example.org\",
  \"data_directory\": \"/data\",
  \"operator_disclosure\": \"$disclosure\",
  \"storage\": { \"kind\": \"directory\" },
  \"sign_in\": { \"issuer\": \"https://sign-in.example.org\", \"audience\": \"https://records.example.org\" }
}"

echo "== serve, with the settings in ATH_HOST_SETTINGS"
docker run --detach --name "$name" --env ATH_HOST_SETTINGS="$settings" --publish 127.0.0.1::8080 "$image" > /dev/null
address="$(docker port "$name" 8080/tcp | head -n 1)"
answered=false
for _ in $(seq 1 100); do
  if curl -fsS "http://$address/v1/capabilities" > "$work/capabilities.json" 2> /dev/null; then
    answered=true
    break
  fi
  sleep 0.1
done
[ "$answered" = true ] || fail "no answer from /v1/capabilities within 10 seconds"
grep -qF "\"operator_disclosure\":\"$disclosure\"" "$work/capabilities.json" ||
  fail "/v1/capabilities does not show the settings: $(cat "$work/capabilities.json")"
echo "/v1/capabilities answered"

# docker stop sends the image's stop signal, SIGTERM, and waits 10 seconds before
# it ends the container with SIGKILL, which would give exit code 137.
echo "== docker stop"
docker stop "$name" > /dev/null
code="$(docker inspect --format '{{.State.ExitCode}}' "$name")"
[ "$code" = 0 ] || fail "the container exited with code $code after docker stop"
docker logs "$name" 2>&1 | grep -qx 'ath-host stopped' || fail "ath-host did not say it stopped"
echo "ath-host stopped cleanly"

echo "container-smoke: every step passed"
