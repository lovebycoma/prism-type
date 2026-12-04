#!/bin/sh
# Copies this checkout's files, committed or not (ignored files excluded), into
# DEST. Used by the Debian and Fedora build scripts.
set -eu
dest="$1"
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$dest"
cd "$root"
git ls-files -co --exclude-standard -z | xargs -0 sh -c '
    dest="$0"
    for f in "$@"; do
        [ -e "$f" ] && mkdir -p "$dest/$(dirname "$f")" && cp -p "$f" "$dest/$f"
    done' "$dest"
