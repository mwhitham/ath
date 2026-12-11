#!/bin/bash
# Start a real `ath-host` and the test sign-in provider for the phone host
# client tests (D330).
#
#   mobile/scripts/host-test-env.sh start <folder>
#     Builds both programs, starts the provider and a host in native directory
#     mode that trusts it, and writes <folder>/env with ATH_TEST_HOST_URL and
#     ATH_TEST_ISSUER. Both listen on 127.0.0.1 only.
#   mobile/scripts/host-test-env.sh stop <folder>
#
# The provider signs with a fixed, test-only key. No real account is used.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# Cargo builds into CARGO_TARGET_DIR when it is set.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
COMMAND="${1:-}"
FOLDER="${2:-}"
if [ -z "$FOLDER" ]; then
  echo "usage: $0 start|stop <folder>" >&2
  exit 2
fi
if ! command -v cargo > /dev/null && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

stop() {
  for name in host provider; do
    if [ -f "$FOLDER/$name.pid" ]; then
      kill "$(cat "$FOLDER/$name.pid")" 2> /dev/null || true
      rm -f "$FOLDER/$name.pid"
    fi
  done
}

free_port() {
  python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()'
}

case "$COMMAND" in
  start)
    mkdir -p "$FOLDER"
    FOLDER="$(cd "$FOLDER" && pwd -P)"
    stop
    rm -rf "$FOLDER/data"
    cargo build --locked -p athleticstandard-host --bin ath-host --example test-sign-in-provider \
      --manifest-path "$ROOT/Cargo.toml"
    provider_port="$(free_port)"
    "$TARGET_DIR/debug/examples/test-sign-in-provider" --listen "127.0.0.1:$provider_port" \
      > "$FOLDER/provider.log" 2>&1 &
    echo $! > "$FOLDER/provider.pid"
    issuer="http://127.0.0.1:$provider_port"
    host_port="$(free_port)"
    host_url="http://127.0.0.1:$host_port"
    cat > "$FOLDER/host-config.json" <<CONFIG
{
  "listen": "127.0.0.1:$host_port",
  "public_url": "$host_url",
  "data_directory": "$FOLDER/data",
  "storage": { "kind": "directory" },
  "sign_in": {
    "issuer": "$issuer", "audience": "$host_url", "jwks_uri": "$issuer/oauth2/jwks",
    "service_clients": ["sync-service"]
  },
  "operator_disclosure": "Test host for the phone host client tests, storing synthetic records on this machine.",
  "open_enrollment": true
}
CONFIG
    "$TARGET_DIR/debug/ath-host" serve --config "$FOLDER/host-config.json" > "$FOLDER/host.log" 2>&1 &
    echo $! > "$FOLDER/host.pid"
    for _ in $(seq 1 100); do
      if curl -fsS "$host_url/v1/capabilities" > /dev/null 2>&1 &&
        curl -fsS "$issuer/.well-known/openid-configuration" > /dev/null 2>&1; then
        printf 'ATH_TEST_HOST_URL=%s\nATH_TEST_ISSUER=%s\nATH_TEST_HOST_PORT=%s\nATH_TEST_ISSUER_PORT=%s\n' \
          "$host_url" "$issuer" "$host_port" "$provider_port" > "$FOLDER/env"
        echo "host $host_url, sign-in provider $issuer"
        exit 0
      fi
      sleep 0.2
    done
    echo "the host or the provider did not start; see $FOLDER/host.log and $FOLDER/provider.log" >&2
    stop
    exit 1
    ;;
  stop)
    FOLDER="$(cd "$FOLDER" && pwd -P)"
    stop
    ;;
  *)
    echo "usage: $0 start|stop <folder>" >&2
    exit 2
    ;;
esac
