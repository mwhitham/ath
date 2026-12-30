#!/usr/bin/env bash
# Join one-platform ath-host image archives into one multi-platform archive
# (D385). Each platform's image is built and checked on its own runner. This
# script copies their files unchanged and adds an image index, the list that
# names each platform's image, so every platform image keeps the digest that was
# checked. The index is tagged with the version inside the archive.
#
# Usage: tools/container-index.sh <version> <output archive> <OCI archive>...
#
# Each input is the output of `docker buildx build --output type=oci` with
# provenance and SBOM records turned off, so it names one image manifest. The
# script prints a JSON report: the index digest and each platform's digest. The
# release copies the archive with `skopeo copy --all --preserve-digests`, so
# the registry serves the image under the same digests.
set -euo pipefail

if [ "$#" -lt 3 ]; then
  echo "usage: $0 <version> <output archive> <OCI archive>..." >&2
  exit 2
fi
version="$1"
output="$2"
shift 2

fail() {
  echo "container-index: $*" >&2
  exit 1
}

sha256() {
  if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

work="$(mktemp -d "${TMPDIR:-/tmp}/ath-host-index.XXXXXX")"
trap 'rm -rf "$work"' EXIT
joined="$work/joined"
mkdir -p "$joined/blobs/sha256"
: > "$work/descriptors"
labels='{}'

for archive in "$@"; do
  part="$work/part"
  rm -rf "$part"
  mkdir "$part"
  tar -C "$part" -xf "$archive"
  [ "$(jq '.manifests | length' "$part/index.json")" = 1 ] || fail "$archive does not name exactly one image"
  descriptor="$(jq -c '.manifests[0] | {mediaType, digest, size}' "$part/index.json")"
  [ "$(jq -r .mediaType <<< "$descriptor")" = application/vnd.oci.image.manifest.v1+json ] ||
    fail "$archive names a $(jq -r .mediaType <<< "$descriptor"), not one image manifest"
  manifest="$part/blobs/sha256/$(jq -r '.digest | sub("^sha256:"; "")' <<< "$descriptor")"
  config="$part/blobs/sha256/$(jq -r '.config.digest | sub("^sha256:"; "")' "$manifest")"
  # The image's own configuration says which platform it is for.
  platform="$(jq -c '{architecture, os} + (if .variant then {variant} else {} end)' "$config")"
  if jq -e --argjson platform "$platform" 'select(.platform == $platform)' "$work/descriptors" > /dev/null; then
    fail "two archives are for the platform $platform"
  fi
  labels="$(jq -c '.config.Labels // {} | with_entries(select(.key | startswith("org.opencontainers.image.")))' "$config")"
  # Both platform images can hold the same file, such as a layer of plain
  # files. A file's name is its digest, so one copy serves both images.
  for blob in "$part"/blobs/sha256/*; do
    copy="$joined/blobs/sha256/${blob##*/}"
    if [ -e "$copy" ]; then
      cmp -s "$blob" "$copy" || fail "$archive holds a different file under the digest ${blob##*/}"
    else
      cp "$blob" "$copy"
    fi
  done
  jq -c --argjson platform "$platform" '. + {platform: $platform}' <<< "$descriptor" >> "$work/descriptors"
done

# The index carries the image's labels as annotations, because the GitHub
# Container Registry shows a multi-platform image's description from its index.
index="$work/index.json"
jq -cjs --argjson labels "$labels" --arg version "$version" '{
  schemaVersion: 2,
  mediaType: "application/vnd.oci.image.index.v1+json",
  manifests: .,
  annotations: ($labels + {"org.opencontainers.image.version": $version})
}' "$work/descriptors" > "$index"
digest="sha256:$(sha256 "$index")"
size="$(wc -c < "$index" | tr -d ' ')"
mv "$index" "$joined/blobs/sha256/${digest#sha256:}"
jq -n --arg digest "$digest" --argjson size "$size" --arg version "$version" '{
  schemaVersion: 2,
  mediaType: "application/vnd.oci.image.index.v1+json",
  manifests: [{
    mediaType: "application/vnd.oci.image.index.v1+json",
    digest: $digest,
    size: $size,
    annotations: {"org.opencontainers.image.ref.name": $version}
  }]
}' > "$joined/index.json"
printf '{"imageLayoutVersion":"1.0.0"}' > "$joined/oci-layout"
tar -C "$joined" -cf "$output" oci-layout index.json blobs

jq -s --arg version "$version" --arg digest "$digest" '{
  version: $version,
  digest: $digest,
  platforms: map({platform: (.platform | "\(.os)/\(.architecture)" + (if .variant then "/\(.variant)" else "" end)), digest})
}' "$work/descriptors"
