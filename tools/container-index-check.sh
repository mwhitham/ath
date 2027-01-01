#!/usr/bin/env bash
# Check tools/container-index.sh on small invented image archives, so a fault
# in it shows on a pull request and not first in the release check.
#
# Each archive holds one image for one platform. Both images share one
# read-only layer, as two real platform images do when a layer holds only
# plain files. The check joins them and expects each file once, then expects
# the script to refuse two archives for one platform and a different file
# under one digest.
#
# Usage: tools/container-index-check.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/ath-host-index-check.XXXXXX")"
trap 'chmod -R u+w "$work"; rm -rf "$work"' EXIT

fail() {
  echo "container-index-check: $*" >&2
  exit 1
}

sha256() {
  if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

# Move a file into the archive's blobs under its digest and print the digest.
put() {
  local digest
  digest="$(sha256 "$2")"
  mv "$2" "$1/blobs/sha256/$digest"
  echo "$digest"
}

# archive <output> <architecture> <shared layer text>
archive() {
  local dir="$work/build-$2" layer own config config_size manifest manifest_size
  rm -rf "$dir"
  mkdir -p "$dir/blobs/sha256"
  printf '%s' "$3" > "$dir/layer"
  layer="$(put "$dir" "$dir/layer")"
  printf 'files for %s' "$2" > "$dir/own"
  own="$(put "$dir" "$dir/own")"
  jq -n --arg arch "$2" \
    '{architecture: $arch, os: "linux", config: {Labels: {"org.opencontainers.image.title": "ath-host"}}}' \
    > "$dir/config"
  config_size="$(wc -c < "$dir/config" | tr -d ' ')"
  config="$(put "$dir" "$dir/config")"
  jq -n --arg config "$config" --argjson config_size "$config_size" --arg layer "$layer" --arg own "$own" '{
    schemaVersion: 2,
    mediaType: "application/vnd.oci.image.manifest.v1+json",
    config: {mediaType: "application/vnd.oci.image.config.v1+json", digest: ("sha256:" + $config), size: $config_size},
    layers: [{digest: ("sha256:" + $layer)}, {digest: ("sha256:" + $own)}]
  }' > "$dir/manifest"
  manifest_size="$(wc -c < "$dir/manifest" | tr -d ' ')"
  manifest="$(put "$dir" "$dir/manifest")"
  jq -n --arg manifest "$manifest" --argjson size "$manifest_size" '{
    schemaVersion: 2,
    manifests: [{mediaType: "application/vnd.oci.image.manifest.v1+json", digest: ("sha256:" + $manifest), size: $size}]
  }' > "$dir/index.json"
  printf '{"imageLayoutVersion":"1.0.0"}' > "$dir/oci-layout"
  # docker buildx writes its blobs read-only.
  chmod 0444 "$dir"/blobs/sha256/*
  tar -C "$dir" -cf "$1" oci-layout index.json blobs
}

archive "$work/amd64.tar" amd64 'a shared layer'
archive "$work/arm64.tar" arm64 'a shared layer'
report="$("$root/tools/container-index.sh" 3.3.0 "$work/joined.tar" "$work/amd64.tar" "$work/arm64.tar")" ||
  fail "the script did not join two images that share a layer"
[ "$(jq -r '.platforms | map(.platform) | join(" ")' <<< "$report")" = "linux/amd64 linux/arm64" ] ||
  fail "the report does not name both platforms: $report"
# One shared layer, two own layers, two configurations, two manifests, and the index.
blobs="$(tar -tf "$work/joined.tar" | grep -c '^blobs/sha256/.')"
[ "$blobs" = 8 ] || fail "the joined archive holds $blobs files, not 8"
[ -z "$(tar -tf "$work/joined.tar" | sort | uniq -d)" ] || fail "the joined archive holds a file twice"

if "$root/tools/container-index.sh" 3.3.0 "$work/twice.tar" "$work/amd64.tar" "$work/amd64.tar" 2> /dev/null; then
  fail "the script joined two archives for one platform"
fi

# A second archive whose shared layer has the first one's digest but other
# content: a damaged archive, which the join must refuse.
archive "$work/damaged.tar" arm64 'a shared layer'
mkdir "$work/damaged"
tar -C "$work/damaged" -xf "$work/damaged.tar"
shared="$(sha256 <(printf '%s' 'a shared layer'))"
chmod u+w "$work/damaged/blobs/sha256/$shared"
printf 'changed' > "$work/damaged/blobs/sha256/$shared"
tar -C "$work/damaged" -cf "$work/damaged.tar" oci-layout index.json blobs
if "$root/tools/container-index.sh" 3.3.0 "$work/bad.tar" "$work/amd64.tar" "$work/damaged.tar" 2> /dev/null; then
  fail "the script joined an archive with a different file under one digest"
fi

echo "container-index-check: joined two invented images and refused two bad inputs"
