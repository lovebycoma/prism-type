#!/bin/sh
# Runs a test that runs automations, with a mock CLI tool as the model.
# Usage: run-inline.sh TEST_BINARY BIN_DIR [inline|automations]
set -eu
config="$XDG_CONFIG_HOME/prism-type"
tool="$(cd "$(dirname "$0")" && pwd)/mock_tool.py"
mkdir -p "$config" "$XDG_RUNTIME_DIR"
rm -f "$XDG_RUNTIME_DIR/prism-type/instructions.txt" "$XDG_RUNTIME_DIR/ping"
cat > "$config/config.toml" <<TOML
[[models]]
name = "Mock"
kind = "command"
command = "python3 -I $tool {prompt}"
[[profiles]]
name = "Default"
[profiles.assistant]
enabled = true
default_route = "Mock"
[profiles.conversion]
enabled = true
TOML
cleanup() {
    PATH="$2:$PATH" prism-type stop > /dev/null 2>&1 || true
    rm -rf "$config"
}
trap 'cleanup "$@"' EXIT
PATH="$2:$PATH" "$1" "${3:-inline}"
