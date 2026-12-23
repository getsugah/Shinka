#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Date du dernier commit : Qt garde son cache QML tant que la date des fichiers ne change pas,
# deux versions ne doivent donc jamais porter la même.
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
cargo build --release --locked -j4
v="$(target/release/shinka --version | cut -d' ' -f2)-1"
archive=${SHINKA_ENGINE_ARCHIVE:-$HOME/.cache/shinka-test/engine.tar.gz}
echo "5e790cf59389c2a2517f5780059791ac5814e75680c0ab6483dec34d7e330e92  $archive" | sha256sum -c -
out="${SHINKA_PACKAGE_DIR:-$PWD/target/packages}"
mkdir -p "$out"
root=$(mktemp -d "$PWD/target/shinka-build.XXXXXXXX")
tar xf "$archive" -C "$root" --strip-components=1
engine="$root/shinka-engine/usr/lib/shinka/engine"
mkdir -p "$engine"
(cd "$root"; cp -a llama-{completion,tokenize,server} libggml{,-base}.so* libggml-{cpu-*,vulkan}.so libllama{,-common}.so* libllama-{server,completion}-impl.so libmtmd.so* "$engine/")
install -Dm644 "$root/LICENSE" "$root/shinka-engine/usr/share/doc/shinka-engine/copyright"
install -Dm755 target/release/shinka "$root/shinka-cli/usr/bin/shinka"
install -Dm644 packaging/shinka.service "$root/shinka-server/usr/lib/systemd/user/shinka.service"
ui=$root/shinka
mkdir -p "$ui/usr/bin" "$ui/usr/share/shinka"
cp -r ../Sora/ui/Sora "$ui/usr/share/shinka/"
install -m644 ui/*.qml ui/ChatContext.js ui/Instructions.js ui/ToolBudget.js "$ui/usr/share/shinka/"
/usr/lib/qt6/libexec/moc -p . ui/bridge.h -o "$root/moc_bridge.cpp"
/usr/lib/qt6/libexec/moc -p . ui/web.h -o "$root/moc_web.cpp"
/usr/lib/qt6/libexec/rcc ui/browser.qrc -o "$root/browser.cpp"
g++ -std=c++20 -O2 -Wl,-z,relro,-z,now -fstack-protector-strong -I"$root" -Iui ui/main.cpp ui/bridge*.cpp "$root/moc_bridge.cpp" "$root/moc_web.cpp" "$root/browser.cpp" -o "$ui/usr/bin/shinka-ui" $(pkg-config --cflags --libs Qt6Quick Qt6HttpServer Qt6Svg libqrencode)
install -Dm644 ui/org.sora.Shinka.desktop "$ui/usr/share/applications/org.sora.Shinka.desktop"
install -Dm644 ui/org.sora.Shinka.svg "$ui/usr/share/icons/hicolor/scalable/apps/org.sora.Shinka.svg"
install -Dm644 ui/org.sora.Shinka.metainfo.xml "$ui/usr/share/metainfo/org.sora.Shinka.metainfo.xml"
install -Dm644 README.md "$root/shinka-cli/usr/share/doc/shinka-cli/README.md"
install -Dm644 SERVER.md "$root/shinka-server/usr/share/doc/shinka-server/SERVER.md"
pack(){
 local n=$1 ver=$2 deps=$3 desc=$4
 mkdir -p "$root/$n/DEBIAN"
 cat > "$root/$n/DEBIAN/control" <<CONTROL
Package: $n
Version: $ver
Architecture: amd64
Section: utils
Priority: optional
Maintainer: Shinka <shinka@localhost>
Depends: $deps
Description: $desc
CONTROL
 chmod 755 "$root/$n" "$root/$n/DEBIAN"
 dpkg-deb -Zxz -z4 --root-owner-group --build "$root/$n" "$out/"
}
pack shinka-engine 13530-1 'libc6 (>= 2.39), libstdc++6, libgcc-s1, libgomp1, libssl3t64, libvulkan1, libzstd1, zlib1g' 'Shinka private llama.cpp runtime for CPU and Vulkan'
pack shinka-cli "$v" 'libc6 (>= 2.39), libgcc-s1, shinka-engine (= 13530-1), curl, ca-certificates' 'Shinka local inference, automatic optimization and profile management'
pack shinka-server "$v" "shinka-cli (= $v)" 'Shinka headless API and optional user service'
pack shinka "$v" "shinka-server (= $v), libqt6core6t64 (>= 6.8), libqt6gui6, libqt6network6, libqt6httpserver6 (>= 6.8), libqrencode4, libqt6qml6, libqt6quick6, libqt6svg6, libstdc++6, libgcc-s1, libc6, qml6-module-qtquick, qml6-module-qtquick-controls, qml6-module-qtquick-dialogs, qml6-module-qtquick-layouts, qml6-module-qtquick-window, qml6-module-qtquick-templates, qml6-module-qtqml-workerscript, qt6-qpa-plugins, qt6-wayland" 'Shinka graphical optimizer and local inference client with Sora UI'
echo "$root" > "$out/staging"
