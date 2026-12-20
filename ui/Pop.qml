// Menu déroulant : model = [{ icon, label, selected, action }].
import QtQuick
import QtQuick.Controls as QQ
import Sora.UI as S

QQ.Popup {
    id: root
    property var entries: []
    width: 240; padding: 6
    background: Rectangle { color: S.Theme.menu; radius: S.Theme.radiusCard; border.color: S.Theme.menuBorder }
    contentItem: Column {
        spacing: 2
        Repeater {
            model: root.entries
            S.SidebarItem {
                required property var modelData
                icon: modelData.icon; label: modelData.label; selected: !!modelData.selected
                onClicked: { root.close(); modelData.action() }
            }
        }
    }
}
