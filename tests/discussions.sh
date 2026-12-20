#!/bin/bash
# Enregistrement et recherche des discussions, dans un dossier temporaire.
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
g++ -std=c++17 -Wall -Wextra tests/discussions.cpp -o "$dir/essai" $(pkg-config --cflags --libs Qt6Core)
XDG_DATA_HOME=$dir "$dir/essai"
