#!/bin/sh
# Installs Prism Type for the current user only, or removes it again.
# Nothing outside your home directory is touched, and no fcitx5 or system
# setting is changed. Every installed file is listed in a manifest so
# uninstalling removes exactly what was added.
#
# Run it from a checkout, or straight from the internet:
#   curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
# Then it fetches the source with git into ~/.cache/prism-type/src, and later
# runs update it.
set -eu

REPO="${PRISM_REPO:-https://github.com/lovebycoma/prism-type.git}"
BRANCH="${PRISM_BRANCH:-main}"
PREFIX="${PREFIX:-$HOME/.local}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/prism-type"
LIBDIR="$PREFIX/lib/prism-type"
MANIFEST="$LIBDIR/install-manifest"

usage() {
    cat <<USAGE
Usage: install.sh [install|uninstall] [--purge]

  install     Build and install into $PREFIX (default); also updates
  uninstall   Remove every installed file
  --purge     With uninstall: also delete settings, learned words, and models

From the internet, pass arguments after -s --:
  curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh -s -- uninstall

Set PREFIX to install elsewhere, e.g. PREFIX=~/apps sh install.sh
USAGE
}

# The command that installs what building needs, for this distribution.
deps_command() {
    ids=""
    if [ -r /etc/os-release ]; then
        ids=$(. /etc/os-release && echo "${ID:-} ${ID_LIKE:-}")
    fi
    case "$(uname -s)" in
        FreeBSD)
            echo "pkg install git rust cmake fcitx5"
            return ;;
        OpenBSD)
            echo "pkg_add git rust cmake fcitx"
            return ;;
    esac
    case " $ids " in
        *" arch "*|*" artix "*)
            echo "sudo pacman -S --needed git rust cmake fcitx5" ;;
        *" fedora "*|*" rhel "*)
            echo "sudo dnf install git cargo rust cmake gcc-c++ make fcitx5-devel" ;;
        *" debian "*|*" ubuntu "*)
            echo "sudo apt install git build-essential cmake libfcitx5core-dev fcitx5-modules-dev, and Rust 1.88 or newer from https://rustup.rs" ;;
        *)
            echo "install git, Rust 1.88 or newer, cmake, a C++ compiler, and fcitx5's development files" ;;
    esac
}

need() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "$1 is missing. To build Prism Type: $(deps_command)" >&2
        exit 1
    fi
}

# Uses the checkout this script is in, or fetches the source.
enter_source() {
    here=$(dirname "$0")
    if [ -f "$here/Cargo.toml" ] && [ -d "$here/crates/prism-core" ]; then
        cd "$here"
        return
    fi
    need git
    if [ -d "$CACHE/src/.git" ]; then
        echo "Updating the source in $CACHE/src"
        git -C "$CACHE/src" fetch --depth 1 origin "$BRANCH"
        git -C "$CACHE/src" reset --hard --quiet FETCH_HEAD
    else
        echo "Fetching the source into $CACHE/src"
        mkdir -p "$CACHE"
        git clone --depth 1 --branch "$BRANCH" "$REPO" "$CACHE/src"
    fi
    cd "$CACHE/src"
}

put() { # put MODE SOURCE DEST
    mkdir -p "$(dirname "$3")"
    install -m"$1" "$2" "$3"
    echo "$3" >> "$MANIFEST.new"
}

do_install() {
    enter_source
    need cargo
    need cmake
    need c++
    export CARGO_TARGET_DIR="$PWD/target"
    cargo build --release --locked -p prism-type -p prism-gui -p prism-fcitx
    cmake -S fcitx5 -B build/fcitx5 -DCMAKE_BUILD_TYPE=Release \
        -DPRISM_ADDON_DIR="$LIBDIR" \
        -DPRISM_ADDON_CONF_DIR="$DATA_HOME/fcitx5/addon" >/dev/null \
        || { echo "cmake failed. To build Prism Type: $(deps_command)" >&2; exit 1; }
    cmake --build build/fcitx5

    # A running daemon exits when its program is replaced; stop it anyway.
    if [ -x "$PREFIX/bin/prism-type" ]; then
        "$PREFIX/bin/prism-type" stop >/dev/null 2>&1 || true
    fi
    mkdir -p "$LIBDIR"
    : > "$MANIFEST.new"
    put 755 target/release/prism-type "$PREFIX/bin/prism-type"
    put 755 target/release/prism-type-gui "$PREFIX/bin/prism-type-gui"
    put 755 build/fcitx5/libprismtype.so "$LIBDIR/libprismtype.so"
    put 644 build/fcitx5/prismtype.conf "$DATA_HOME/fcitx5/addon/prismtype.conf"
    sed "s|@BINDIR@|$PREFIX/bin|" packaging/prism-type.desktop.in > build/prism-type.desktop
    put 644 build/prism-type.desktop "$DATA_HOME/applications/prism-type.desktop"
    put 644 LICENSE "$DATA_HOME/licenses/prism-type/LICENSE"
    put 644 data/LICENSE "$DATA_HOME/licenses/prism-type/DATA-LICENSE"
    put 644 packaging/THIRD-PARTY-LICENSES "$DATA_HOME/licenses/prism-type/THIRD-PARTY-LICENSES"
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
        rmdir "$DATA_HOME/licenses/prism-type" "$DATA_HOME/licenses" 2>/dev/null || true
    else
        echo "No install found in $PREFIX."
    fi
    # The fetched source and build files.
    [ -e "$CACHE" ] && rm -rf "$CACHE" && echo "removed $CACHE"
    if [ "$purge" = 1 ]; then
        for dir in "${XDG_CONFIG_HOME:-$HOME/.config}/prism-type" "$DATA_HOME/prism-type" \
                   "${XDG_RUNTIME_DIR:-/nonexistent}/prism-type"; do
            [ -e "$dir" ] && rm -rf "$dir" && echo "removed $dir"
        done
    else
        echo "Settings and models were kept. Remove them too with the uninstall --purge option."
    fi
    echo "Restart fcitx5 to unload the addon."
}

# Everything runs from here, so a download cut short runs nothing.
main() {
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
}

main "$@"
