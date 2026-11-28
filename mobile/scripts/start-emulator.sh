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
echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" create avd --force -n "$NAME" -k "$IMAGE" -d pixel_7 > /dev/null
nohup "$ANDROID_HOME/emulator/emulator" -avd "$NAME" -no-window -no-audio -no-boot-anim -no-snapshot \
  -gpu swiftshader_indirect > "${RUNNER_TEMP:-/tmp}/emulator-$NAME.log" 2>&1 &
"$ANDROID_HOME/platform-tools/adb" wait-for-device
for _ in $(seq 1 120); do
  if [ "$("$ANDROID_HOME/platform-tools/adb" shell getprop sys.boot_completed 2> /dev/null | tr -d '\r')" = 1 ]; then
    echo "emulator $NAME booted ($IMAGE)"
    exit 0
  fi
  sleep 5
done
echo "the emulator did not boot; see ${RUNNER_TEMP:-/tmp}/emulator-$NAME.log" >&2
exit 1
