#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cargo build --locked
mkdir -p "$dir/bin" "$dir/share/shinka"
ln -s "$PWD/target/debug/shinka" "$dir/bin/shinka"
cp ui/*.qml ui/ToolBudget.js "$dir/share/shinka/"
ln -s "$PWD/../Sora/ui/Sora" "$dir/share/shinka/Sora"
moc=/usr/lib/qt6/libexec/moc
"$moc" ui/main.cpp -o "$dir/main.moc"
"$moc" -p . ui/web.h -o "$dir/moc_web.cpp"
"$moc" tests/memory-chat.cpp -o "$dir/memory-chat.moc"
/usr/lib/qt6/libexec/rcc ui/browser.qrc -o "$dir/browser.cpp"
g++ -std=c++20 -I"$dir" -Iui tests/memory-chat.cpp "$dir/moc_web.cpp" "$dir/browser.cpp" -o "$dir/bin/memory-chat" $(pkg-config --cflags --libs Qt6Quick Qt6HttpServer Qt6Svg libqrencode)
export QT_QPA_PLATFORM=offscreen XDG_DATA_HOME="$dir/data" XDG_CONFIG_HOME="$dir/config"
"$dir/bin/memory-chat" seed
"$dir/bin/memory-chat" verify
XDG_DATA_HOME="$dir/budget" "$dir/bin/memory-chat" budget
if [[ -n ${SHINKA_BUDGET_TEST_MODEL:-} ]]; then
    XDG_DATA_HOME="$dir/budget-live" "$dir/bin/memory-chat" budget-live "$SHINKA_BUDGET_TEST_MODEL"
fi
if [[ -n ${SHINKA_WEB_TEST_MODEL:-} ]]; then
    export XDG_DATA_HOME="$dir/web-data"
    "$dir/bin/shinka" optimize --model "$SHINKA_WEB_TEST_MODEL" --device cpu --context 512 >"$dir/web-profile.json"
    python3 tests/browser.py "$dir/bin/memory-chat"
fi
if [[ -n ${SHINKA_RESIDENT_TEST_MODEL:-} ]]; then
    export XDG_DATA_HOME="$dir/shiko-data"
    "$dir/bin/shinka" optimize --model "${SHINKA_PRIMARY_TEST_MODEL:?}" --device "${SHINKA_SHIKO_DEVICE:-cpu}" --context 512 >"$dir/shiko-profile.json"
    "$dir/bin/memory-chat" shiko "$SHINKA_RESIDENT_TEST_MODEL"
fi
