// Menu du clic droit sur un texte : copier, couper, coller, tout sélectionner.
import QtQuick
import QtQuick.Controls as QQ
import Sora.UI as S

QQ.Popup {
    id: root
    property Item target                // TextEdit ou TextArea
    property string whole: ""           // copié s'il n'y a pas de sélection
    readonly property bool editable: !!target && !target.readOnly
    readonly property bool selected: !!target && target.selectedText !== ""
    readonly property var rows: !target ? [] : [
        { label: "Copier", shown: selected, act: () => target.copy() },
        { label: "Copier le message", shown: !selected && !editable && whole !== "", act: () => { clip.text = whole; clip.selectAll(); clip.copy() } },
        { label: "Couper", shown: editable && selected, act: () => target.cut() },
        { label: "Coller", shown: editable && target.canPaste, act: () => target.paste() },
        { label: "Tout sélectionner", shown: target.text !== "", act: () => { target.forceActiveFocus(); target.selectAll() } }
    ].filter(r => r.shown)
    function show(item, px, py, text) {
        target = item; whole = text || ""; parent = item; x = px; y = py
        if (rows.length) open()
    }
    width: 190; padding: 6
    background: Rectangle { color: S.Theme.menu; radius: S.Theme.radiusCard; border.color: S.Theme.menuBorder }
    contentItem: Column {
        spacing: 2
        Repeater {
            model: root.rows
            Rectangle {
                required property var modelData
                width: 178; height: 28; radius: S.Theme.radiusControl
                color: hover.hovered ? S.Theme.hover : "transparent"
                S.Label {
                    anchors { left: parent.left; leftMargin: 10; verticalCenter: parent.verticalCenter }
                    text: modelData.label
                }
                HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: { const a = modelData.act; root.close(); a() } }
            }
        }
    }
    TextEdit { id: clip; visible: false }
}
