#!/usr/bin/env bash
# Check one platform's ath-host container image from the archive a release
# ships (D385). The image must print the release version, run as its own user,
# start with its settings in ATH_HOST_SETTINGS, answer /v1/capabilities, and
# stop cleanly when `docker stop` sends it SIGTERM. It must also start with
# its settings file mounted at /config/ath-host.json and no command, as images
# before 3.3.0 did, and print its usage with status 2 when it has no settings.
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
trap 'docker rm --force --volumes "$name" "$name-file" > /dev/null 2>&1 || true' EXIT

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

# The settings as a file in a folder mounted at /config, which the host's own
# user can read.
mkdir -p "$work/config"
printf '%s\n' "$settings" > "$work/config/ath-host.json"
chmod 755 "$work/config"
chmod 644 "$work/config/ath-host.json"

echo "== serve, with the settings file mounted at /config and no command"
docker run --detach --name "$name-file" --volume "$work/config:/config:ro" --publish 127.0.0.1::8080 "$image" > /dev/null
file_address="$(docker port "$name-file" 8080/tcp | head -n 1)"
answered=false
for _ in $(seq 1 100); do
  if curl -fsS "http://$file_address/v1/capabilities" > "$work/capabilities-file.json" 2> /dev/null; then
    answered=true
    break
  fi
  sleep 0.1
done
[ "$answered" = true ] || { docker logs "$name-file" >&2; fail "no answer from /v1/capabilities with the mounted file"; }
grep -qF "\"operator_disclosure\":\"$disclosure\"" "$work/capabilities-file.json" ||
  fail "/v1/capabilities does not show the mounted settings: $(cat "$work/capabilities-file.json")"
# Save the log first: grep -q stops at the first line it matches, and with
# pipefail docker logs would then fail on the next line it writes.
docker logs "$name-file" > "$work/file-log.txt" 2>&1
grep -qx 'ath-host: reading settings from /config/ath-host.json' "$work/file-log.txt" ||
  fail "ath-host did not say which settings file it read: $(cat "$work/file-log.txt")"
docker rm --force --volumes "$name-file" > /dev/null
echo "/v1/capabilities answered with the mounted file"

echo "== serve, with no settings"
set +e
docker run --rm "$image" > "$work/no-settings.txt" 2>&1
code=$?
set -e
[ "$code" = 2 ] || fail "with no settings the image exited with code $code, not 2: $(cat "$work/no-settings.txt")"
grep -qF "from the ATH_HOST_SETTINGS environment variable" "$work/no-settings.txt" ||
  fail "with no settings the image did not print its usage: $(cat "$work/no-settings.txt")"
echo "with no settings, it printed its usage"

# docker stop sends the image's stop signal, SIGTERM, and waits 10 seconds before
# it ends the container with SIGKILL, which would give exit code 137.
echo "== docker stop"
docker stop "$name" > /dev/null
code="$(docker inspect --format '{{.State.ExitCode}}' "$name")"
[ "$code" = 0 ] || fail "the container exited with code $code after docker stop"
docker logs "$name" 2>&1 | grep -qx 'ath-host stopped' || fail "ath-host did not say it stopped"
echo "ath-host stopped cleanly"

echo "container-smoke: every step passed"
