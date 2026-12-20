#!/bin/bash
# Accès du modèle aux fichiers, dans un dossier personnel temporaire.
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
g++ -std=c++20 -Wall -Wextra tests/files.cpp -o "$dir/essai" $(pkg-config --cflags --libs Qt6Core)
mkdir "$dir/maison"
HOME=$dir/maison XDG_DATA_HOME=$dir/data "$dir/essai"
