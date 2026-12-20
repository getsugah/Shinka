// Pastille d'un modèle : initiale et couleur de l'éditeur.
import QtQuick
import Sora.UI as S

Rectangle {
    property string name
    property string publisher
    implicitWidth: 40; implicitHeight: 40; radius: width * 0.28
    readonly property color tint: ({ Alibaba: "#8f79d8", Google: "#5f93dd", OpenAI: "#4fa68c" })[publisher] || S.Theme.accent
    gradient: Gradient {
        GradientStop { position: 0; color: Qt.lighter(tint, 1.18) }
        GradientStop { position: 1; color: Qt.darker(tint, 1.15) }
    }
    S.Label { anchors.centerIn: parent; text: parent.name.charAt(0).toUpperCase(); textFormat: Text.PlainText; color: "#ffffff"; font.pixelSize: parent.width * 0.46; font.weight: Font.DemiBold }
}
