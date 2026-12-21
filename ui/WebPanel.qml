import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

QQ.Dialog {
    id: root
    anchors.centerIn: parent
    width: Math.min(440, parent.width - 24)
    modal: true
    title: "Interface web"
    property bool active: false
    property var urls: []
    property string outcome: ""
    standardButtons: QQ.Dialog.Close
    contentItem: ColumnLayout {
        spacing: 10
        S.Caption {
            Layout.fillWidth: true; wrapMode: Text.Wrap
            text: "Toute personne pouvant atteindre ce port sur le réseau peut lire les discussions et la mémoire, utiliser le moteur et supprimer des conversations. Activez-le sur un réseau de confiance."
        }
        RowLayout {
            S.TextField { id: address; Layout.fillWidth: true; enabled: !root.active; placeholder: "Adresse IP"; text: bridge.setting("Web/address","127.0.0.1") }
            QQ.SpinBox { id: port; from: 1024; to: 65535; editable: true; enabled: !root.active; value: Number(bridge.setting("Web/port","8799")) }
        }
        S.Caption { text: "Pour un téléphone sur le réseau local : 0.0.0.0" }
        S.Button {
            text: root.active ? "Désactiver" : "Activer pour cette session"
            primary: !root.active
            onClicked: {
                root.outcome = ""
                if (root.active) { bridge.stopBrowser(); root.active = false; root.urls = []; return }
                const r = bridge.startBrowser(address.text,port.value)
                if (r.error) { root.outcome = r.error; return }
                root.urls = r.addresses; root.active = true; url.currentIndex = 0
                bridge.setSetting("Web/address",address.text.trim())
                bridge.setSetting("Web/port",String(port.value))
            }
        }
        S.Caption { text: root.outcome; visible: !!text; Layout.fillWidth: true; wrapMode: Text.Wrap; textFormat: Text.PlainText }
        QQ.ComboBox { id: url; visible: root.active; Layout.fillWidth: true; model: root.urls }
        S.Button { text: "Ouvrir"; visible: root.active && !!url.currentText; onClicked: bridge.openLink(url.currentText) }
        Image {
            visible: root.active && !!source.toString()
            Layout.alignment: Qt.AlignHCenter; Layout.preferredWidth: 180; Layout.preferredHeight: 180
            source: root.active && url.currentText ? bridge.browserQr(url.currentText) : ""
            smooth: false; fillMode: Image.PreserveAspectFit
        }
    }
}
