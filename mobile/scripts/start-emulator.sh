#!/bin/bash
# Create and start a headless Android emulator, and wait until it has booted.
#
# Usage: mobile/scripts/start-emulator.sh <system image> [name]
#   such as "system-images;android-36;google_apis;x86_64"
#
# The image must already be installed with sdkmanager. ANDROID_HOME names the SDK.
# Used by the CI job; locally, any running emulator or connected phone will do.

set -euo pipefail

IMAGE="${1:?usage: $0 <system image> [name]}"
NAME="${2:-athleticstandard-test}"
LOG="${RUNNER_TEMP:-/tmp}/emulator-$NAME.log"
# avdmanager and the emulator can default to different folders for virtual
# devices, so both are told the same one.
export ANDROID_USER_HOME="${ANDROID_USER_HOME:-$HOME/.android}"
export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-$ANDROID_USER_HOME/avd}"
mkdir -p "$ANDROID_AVD_HOME"
ADB="$ANDROID_HOME/platform-tools/adb"
EMULATOR="$ANDROID_HOME/emulator/emulator"

# Whether this machine can run an emulator with hardware acceleration.
"$EMULATOR" -accel-check 2>&1 | tail -n 3 || true
echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" create avd --force -n "$NAME" -k "$IMAGE" -d pixel_7 > /dev/null
"$EMULATOR" -list-avds | grep -qx "$NAME" || { echo "avdmanager made no device named $NAME in $ANDROID_AVD_HOME" >&2; exit 1; }
nohup "$EMULATOR" -avd "$NAME" -no-window -no-audio -no-boot-anim -no-snapshot \
  -gpu swiftshader_indirect > "$LOG" 2>&1 &
EMULATOR_PID=$!

fail() {
  echo "$1; the end of $LOG follows" >&2
  tail -n 60 "$LOG" >&2 || true
  exit 1
}

# Wait at most 10 minutes for the emulator to boot, and stop at once if it exits.
for _ in $(seq 1 120); do
  kill -0 "$EMULATOR_PID" 2> /dev/null || fail "the emulator stopped"
  if [ "$("$ADB" shell getprop sys.boot_completed 2> /dev/null | tr -d '\r')" = 1 ]; then
    echo "emulator $NAME booted ($IMAGE)"
    exit 0
  fi
  sleep 5
done
fail "the emulator did not boot in 10 minutes"
