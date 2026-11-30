#!/bin/bash
# Build the native library and Kotlin bindings for the Android library (D331).
#
# Builds libathleticstandard_mobile.so for arm64-v8a and x86_64 with the Android
# NDK, aligned for 16 KB memory pages, and generates the Kotlin bindings with the
# locked UniFFI version. The Gradle build runs this script; it can also run alone.
#
# Usage: mobile/scripts/build-android.sh [debug|release] [output directory]
#
# The output directory gets jniLibs/<abi>/libathleticstandard_mobile.so,
# kotlin/ai/athleticstandard/athleticstandard_mobile.kt (the phone library), and
# kotlin/ai/athleticstandard/core/athleticstandard_core.kt (the core's record and
# result types, D329). None is committed (D327). ANDROID_NDK_HOME names the NDK;
# otherwise ANDROID_HOME/ndk/<version>.

set -euo pipefail

PROFILE="${1:-release}"
case "$PROFILE" in
  debug) CARGO_PROFILE=dev; PROFILE_DIR=debug ;;
  release) CARGO_PROFILE=release; PROFILE_DIR=release ;;
  *) echo "usage: $0 [debug|release] [output directory]" >&2; exit 2 ;;
esac

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# Cargo builds into CARGO_TARGET_DIR when it is set.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT="${2:-$ROOT/mobile/android/athleticstandard/build/rust}"
NDK_VERSION=29.0.14206865
API=24

if ! command -v cargo > /dev/null && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

NDK="${ANDROID_NDK_HOME:-${ANDROID_HOME:-}/ndk/$NDK_VERSION}"
if [ ! -d "$NDK/toolchains/llvm/prebuilt" ]; then
  echo "no Android NDK at $NDK; set ANDROID_NDK_HOME or ANDROID_HOME" >&2
  exit 1
fi
case "$(uname -s)" in
  Darwin) HOST_TAG=darwin-x86_64 ;;
  Linux) HOST_TAG=linux-x86_64 ;;
  *) echo "unsupported build machine $(uname -s)" >&2; exit 1 ;;
esac
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG/bin"

build_abi() {
  local target="$1" abi="$2" clang="$3"
  local variable
  variable="$(echo "$target" | tr '[:lower:]-' '[:upper:]_')"
  echo "building $target for $abi"
  export "CARGO_TARGET_${variable}_LINKER=$TOOLCHAIN/$clang"
  export "CC_${target//-/_}=$TOOLCHAIN/$clang"
  export "AR_${target//-/_}=$TOOLCHAIN/llvm-ar"
  # 16 KB pages: NDK r29 links this way by default; the flag keeps it explicit.
  RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384" \
    cargo rustc --locked -p athleticstandard-mobile --lib --crate-type cdylib \
    --target "$target" --profile "$CARGO_PROFILE" --manifest-path "$ROOT/Cargo.toml"
  mkdir -p "$OUT/jniLibs/$abi"
  cp "$TARGET_DIR/$target/$PROFILE_DIR/libathleticstandard_mobile.so" "$OUT/jniLibs/$abi/"
  if [ "$PROFILE" = release ]; then
    "$TOOLCHAIN/llvm-strip" --strip-debug "$OUT/jniLibs/$abi/libathleticstandard_mobile.so"
  fi
  # Every loadable segment must allow 16 KB pages.
  if "$TOOLCHAIN/llvm-readelf" -lW "$OUT/jniLibs/$abi/libathleticstandard_mobile.so" \
    | awk '$1 == "LOAD" && $NF != "0x4000" && $NF != "0x10000" { bad = 1 } END { exit bad }'; then
    echo "$abi: every LOAD segment is aligned for 16 KB pages"
  else
    echo "$abi: a LOAD segment is not aligned for 16 KB pages" >&2
    exit 1
  fi
}

cd "$ROOT"
rm -rf "$OUT/jniLibs" "$OUT/kotlin"
build_abi aarch64-linux-android arm64-v8a "aarch64-linux-android$API-clang"
build_abi x86_64-linux-android x86_64 "x86_64-linux-android$API-clang"

# The bindings come from the metadata in a library built for this machine.
cargo build --locked -p athleticstandard-mobile --profile "$CARGO_PROFILE"
cargo build --locked -p athleticstandard-uniffi-bindgen
case "$(uname -s)" in
  Darwin) HOST_LIBRARY="$TARGET_DIR/$PROFILE_DIR/libathleticstandard_mobile.dylib" ;;
  *) HOST_LIBRARY="$TARGET_DIR/$PROFILE_DIR/libathleticstandard_mobile.so" ;;
esac
"$TARGET_DIR/debug/uniffi-bindgen" generate --no-format --language kotlin \
  --library "$HOST_LIBRARY" --out-dir "$OUT/kotlin"
echo "wrote $OUT"
