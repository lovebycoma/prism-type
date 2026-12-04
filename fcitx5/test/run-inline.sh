#!/bin/sh
# Runs the panel test against a mock provider. Usage: run-inline.sh TEST_BINARY BIN_DIR
set -eu
port=18493
config="$XDG_CONFIG_HOME/prism-type"
mkdir -p "$config" "$XDG_RUNTIME_DIR"
cat > "$config/config.toml" <<TOML
[[models]]
name = "Mock"
kind = "openai"
api_key = "test"
base_url = "http://127.0.0.1:$port/v1"
model = "mock-chat"
[[profiles]]
name = "Default"
[profiles.assistant]
enabled = true
default_route = "Mock"
TOML
python3 -I "$(dirname "$0")/mock_provider.py" "$port" &
mock=$!
cleanup() {
    PATH="$2:$PATH" prism-type stop > /dev/null 2>&1 || true
    kill "$mock" 2> /dev/null || true
    rm -rf "$config"
}
trap 'cleanup "$@"' EXIT
sleep 0.3
PATH="$2:$PATH" "$1" inline
