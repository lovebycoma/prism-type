#!/bin/sh
# Builds a .deb from this checkout into build/deb.
# Needs: sudo apt install build-essential debhelper cmake libfcitx5core-dev fcitx5-modules-dev
# and cargo 1.88 or newer from rustup (https://rustup.rs).
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/build/deb"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sh "$root/packaging/source-tree.sh" "$work/prism-type"
rm -rf "$work/prism-type/packaging/arch"
cp -r "$root/packaging/debian" "$work/prism-type/debian"
rm -f "$work/prism-type/debian/build.sh"
(cd "$work/prism-type" && dpkg-buildpackage -b -us -uc "$@")
mkdir -p "$out"
mv "$work"/*.deb "$out/"
echo
echo "Install with: sudo apt install $out/prism-type_*.deb"
