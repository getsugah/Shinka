// Mémoire occupée, en octets, et sa barre.
import QtQuick
import QtQuick.Layouts
import Sora.UI as S

ColumnLayout {
    id: root
    property string label
    property real used
    property real total
    property color tint: S.Theme.accent
    Layout.fillWidth: true
    spacing: 5
    Fact { label: root.label; value: (root.used / 1073741824).toLocaleString(Qt.locale("fr_FR"), "f", 1) + " sur " + Math.round(root.total / 1073741824) + " Go" }
    Rectangle {
        Layout.fillWidth: true; implicitHeight: 6; radius: 3; color: S.Theme.track
        Rectangle {
            width: parent.width * Math.min(1, root.used / Math.max(1, root.total)); height: 6; radius: 3; color: root.tint
            Behavior on width { NumberAnimation { duration: S.Theme.durationNormal } }
        }
    }
}
