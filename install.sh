#!/bin/sh
# Installs Prism Type for the current user only, or removes it again.
# Nothing outside your home directory is touched, and no fcitx5 or system
# setting is changed. Every installed file is listed in a manifest so
# `./install.sh uninstall` removes exactly what was added.
set -eu

PREFIX="${PREFIX:-$HOME/.local}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
LIBDIR="$PREFIX/lib/prism-type"
MANIFEST="$LIBDIR/install-manifest"
cd "$(dirname "$0")"

usage() {
    cat <<USAGE
Usage: ./install.sh [install|uninstall] [--purge]

  install     Build and install into $PREFIX (default)
  uninstall   Remove every installed file
  --purge     With uninstall: also delete settings, learned words, and models

Set PREFIX to install elsewhere, e.g. PREFIX=~/apps ./install.sh
USAGE
}

put() { # put MODE SOURCE DEST
    install -Dm"$1" "$2" "$3"
    echo "$3" >> "$MANIFEST.new"
}

do_install() {
    command -v cargo >/dev/null || { echo "cargo is required (pacman -S rust)"; exit 1; }
    command -v cmake >/dev/null || { echo "cmake is required (pacman -S cmake)"; exit 1; }
    cargo build --release --locked -p prism-type -p prism-gui -p prism-fcitx
    cmake -S fcitx5 -B build/fcitx5 -DCMAKE_BUILD_TYPE=Release \
        -DPRISM_ADDON_DIR="$LIBDIR" \
        -DPRISM_ADDON_CONF_DIR="$DATA_HOME/fcitx5/addon" >/dev/null
    cmake --build build/fcitx5

    mkdir -p "$LIBDIR"
    : > "$MANIFEST.new"
    put 755 target/release/prism-type "$PREFIX/bin/prism-type"
    put 755 target/release/prism-type-gui "$PREFIX/bin/prism-type-gui"
    put 755 build/fcitx5/libprismtype.so "$LIBDIR/libprismtype.so"
    put 644 build/fcitx5/prismtype.conf "$DATA_HOME/fcitx5/addon/prismtype.conf"
    sed "s|@BINDIR@|$PREFIX/bin|" packaging/prism-type.desktop.in > build/prism-type.desktop
    put 644 build/prism-type.desktop "$DATA_HOME/applications/prism-type.desktop"
    mv "$MANIFEST.new" "$MANIFEST"

    echo
    echo "Installed into $PREFIX. Files are listed in $MANIFEST."
    echo "Restart fcitx5 to load the addon, e.g. log out and back in, or run: fcitx5 -rd"
    case ":$PATH:" in
        *":$PREFIX/bin:"*) ;;
        *) echo "Note: $PREFIX/bin is not in your PATH." ;;
    esac
}

do_uninstall() {
    purge="$1"
    if [ -S "${XDG_RUNTIME_DIR:-/nonexistent}/prism-type/daemon.sock" ] && [ -x "$PREFIX/bin/prism-type" ]; then
        "$PREFIX/bin/prism-type" stop >/dev/null 2>&1 || true
    fi
    if [ -f "$MANIFEST" ]; then
        while IFS= read -r file; do
            [ -n "$file" ] && rm -f "$file" && echo "removed $file"
        done < "$MANIFEST"
        rm -f "$MANIFEST"
        rmdir "$LIBDIR" "$DATA_HOME/fcitx5/addon" 2>/dev/null || true
    else
        echo "No install found in $PREFIX."
    fi
    if [ "$purge" = 1 ]; then
        for dir in "${XDG_CONFIG_HOME:-$HOME/.config}/prism-type" "$DATA_HOME/prism-type" \
                   "${XDG_RUNTIME_DIR:-/nonexistent}/prism-type"; do
            [ -e "$dir" ] && rm -rf "$dir" && echo "removed $dir"
        done
    else
        echo "Settings and models were kept. Remove them too with: ./install.sh uninstall --purge"
    fi
    echo "Restart fcitx5 to unload the addon."
}

action=install
purge=0
for arg in "$@"; do
    case "$arg" in
        install|uninstall) action="$arg" ;;
        --purge) purge=1 ;;
        -h|--help) usage; exit 0 ;;
        *) usage; exit 1 ;;
    esac
done

case "$action" in
    install) do_install ;;
    uninstall) do_uninstall "$purge" ;;
esac
