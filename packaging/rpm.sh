#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
out="${SHINKA_PACKAGE_DIR:-$PWD/target/packages}"
stage=$(cat "$out/staging")
mkdir -p "$out/rpm/SOURCES"
tar --sort=name --mtime="@${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}" --owner=0 --group=0 -cf "$out/rpm/SOURCES/shinka.tar" \
    -C "$stage/shinka" usr -C "$stage/shinka-engine" usr -C "$stage/shinka-cli" usr -C "$stage/shinka-server" usr
rpmbuild --dbpath "$out/rpm/db" --define "_topdir $out/rpm" -bb packaging/shinka.spec
