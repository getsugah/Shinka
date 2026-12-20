// Pastille cliquable : réglage rapide, colorée quand il est actif.
import QtQuick
import Sora.UI as S

Rectangle {
    id: root
    property string icon
    property string text
    property bool active: false
    property bool enabled: true
    signal clicked()
    implicitWidth: line.implicitWidth + 22; implicitHeight: 28; radius: 14
    opacity: enabled ? 1 : 0.5
    color: active ? S.Theme.selection : hover.hovered && enabled ? S.Theme.hover : S.Theme.control
    border.color: active ? S.Theme.accent : "transparent"
    Behavior on color { ColorAnimation { duration: S.Theme.durationFast } }
    Accessible.role: Accessible.Button
    Accessible.name: text
    activeFocusOnTab: enabled
    Keys.onReturnPressed: if (enabled) clicked()
    Keys.onSpacePressed: if (enabled) clicked()
    S.FocusRing { }
    Row {
        id: line
        anchors.centerIn: parent; spacing: 6
        S.Glyph { visible: root.icon !== ""; width: 14; height: 14; anchors.verticalCenter: parent.verticalCenter; kind: root.icon; ink: root.active ? S.Theme.selectionText : S.Theme.textSecondary }
        S.Label { text: root.text; textFormat: Text.PlainText; font.pixelSize: S.Theme.fontSmall; color: root.active ? S.Theme.selectionText : S.Theme.text }
    }
    HoverHandler { id: hover; enabled: root.enabled }
    TapHandler { enabled: root.enabled; onTapped: root.clicked() }
}
