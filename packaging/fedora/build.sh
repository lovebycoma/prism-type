#!/bin/sh
# Builds an RPM from this checkout into build/rpm/RPMS.
# Needs: sudo dnf install rpm-build cargo rust cmake gcc-c++ make fcitx5-devel
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
top="$root/build/rpm"
version=$(sed -n 's/^Version: *//p' "$root/packaging/fedora/prism-type.spec")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sh "$root/packaging/source-tree.sh" "$work/prism-type-$version"
mkdir -p "$top/SOURCES"
tar -C "$work" -czf "$top/SOURCES/prism-type-$version.tar.gz" "prism-type-$version"
rpmbuild -bb --define "_topdir $top" "$@" "$root/packaging/fedora/prism-type.spec"
echo
echo "Install with: sudo dnf install $top/RPMS/*/prism-type-$version-*.rpm"
