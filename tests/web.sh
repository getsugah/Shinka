#!/bin/bash
# Recherche et pages : sans réseau par défaut, vraie recherche avec --live.
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
/usr/lib/qt6/libexec/moc ui/web.h -o "$dir/moc_web.cpp"
g++ -std=c++20 -Wall -Wextra -I"$PWD/ui" -include ui/web.h "$dir/moc_web.cpp" tests/web.cpp -o "$dir/essai" $(pkg-config --cflags --libs Qt6Gui Qt6Network)
QT_QPA_PLATFORM=offscreen "$dir/essai" "$@"
