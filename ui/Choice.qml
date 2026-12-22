// Ligne « libellé, valeur » dont la valeur se choisit dans une liste.
// options = [{ text, value }] ; value absente : valeur d'origine.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

RowLayout {
    id: root
    property string label
    property string note                // explication, en tête de la liste
    property var options: []
    property var value                  // undefined : valeur d'origine
    property string origin              // texte de la valeur d'origine
    signal picked(var value)
    readonly property bool changed: value !== undefined
    readonly property var rows: [{ text: origin + " · origine", value: undefined }].concat(options.filter(o => o.text !== origin))
    Layout.fillWidth: true
    spacing: 8
    S.Caption { text: root.label; Layout.fillWidth: true; Layout.minimumWidth: 40; elide: Text.ElideRight }
    Rectangle {
        id: field
        implicitWidth: shown.implicitWidth + 16; implicitHeight: 24; Layout.maximumWidth: 150; radius: S.Theme.radiusControl
        opacity: root.enabled ? 1 : 0.5
        color: hover.hovered && root.enabled ? S.Theme.hover : S.Theme.control
        border.color: root.changed ? S.Theme.accent : "transparent"
        Accessible.role: Accessible.ComboBox
        Accessible.name: root.label + " : " + shown.text
        Accessible.onPressAction: list.open()
        activeFocusOnTab: root.enabled
        Keys.onReturnPressed: list.open()
        Keys.onSpacePressed: list.open()
        S.FocusRing { }
        S.Label {
            id: shown
            anchors.centerIn: parent; width: Math.min(implicitWidth, field.width - 16); elide: Text.ElideRight
            font.pixelSize: S.Theme.fontSmall
            text: { const o = root.options.find(o => o.value === root.value); return root.changed ? o ? o.text : String(root.value) : root.origin }
        }
        HoverHandler { id: hover; enabled: root.enabled; cursorShape: Qt.PointingHandCursor }
        TapHandler { enabled: root.enabled; onTapped: list.open() }
        QQ.Popup {
            id: list
            x: parent.width - width; y: parent.height + 4
            width: 250; padding: 6; margins: 8
            background: Rectangle { color: S.Theme.menu; radius: S.Theme.radiusCard; border.color: S.Theme.menuBorder }
            contentItem: ColumnLayout {
                spacing: 6
                S.Caption {
                    visible: root.note !== ""
                    Layout.fillWidth: true; Layout.margins: 6; Layout.bottomMargin: 0
                    text: root.note; wrapMode: Text.Wrap; elide: Text.ElideNone
                }
                ListView {
                    id: view
                    Layout.fillWidth: true; implicitHeight: Math.min(contentHeight, 224)
                    clip: true; model: root.rows; focus: true
                    currentIndex: root.rows.findIndex(o => o.value === root.value)
                    QQ.ScrollBar.vertical: QQ.ScrollBar { }
                    Keys.onReturnPressed: if (currentItem) currentItem.choose()
                    delegate: Rectangle {
                        id: row
                        required property var modelData
                        required property int index
                        function choose() { list.close(); root.picked(modelData.value) }
                        width: ListView.view.width; height: 28; radius: S.Theme.radiusControl
                        color: over.hovered || (view.activeFocus && ListView.isCurrentItem) ? S.Theme.hover : modelData.value === root.value ? S.Theme.selection : "transparent"
                        S.Label { x: 8; anchors.verticalCenter: parent.verticalCenter; text: row.modelData.text; font.pixelSize: S.Theme.fontSmall }
                        HoverHandler { id: over }
                        TapHandler { onTapped: row.choose() }
                    }
                }
            }
        }
    }
}
