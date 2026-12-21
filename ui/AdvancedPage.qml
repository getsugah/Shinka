// Mesures détaillées, moteur et serveur distant.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

ColumnLayout {
    id: root
    required property var app
    spacing: 12
    RowLayout {
        Layout.fillWidth: true
        S.PageTitle { text: "Avancé" }
        Item { Layout.fillWidth: true }
        S.Button { text: bridge.shiko.state === "ready" ? "Shikō · actif" : "Shikō…"; onClicked: shikoPanel.open() }
        S.Button { text: webPanel.active ? "Interface web · active" : "Interface web…"; onClicked: webPanel.open() }
    }
    WebPanel { id: webPanel; parent: QQ.Overlay.overlay }
    ShikoPanel { id: shikoPanel; app: root.app; parent: QQ.Overlay.overlay }
    S.Title { text: "Serveur distant" }
    RowLayout {
        Layout.fillWidth: true
        S.TextField { id: address; Layout.fillWidth: true; placeholder: "https://adresse:8787"; text: root.app.remoteAddress }
        S.TextField { id: token; Layout.preferredWidth: 200; placeholder: "Jeton"; echoMode: TextInput.Password; text: root.app.remoteToken }
        S.Button {
            text: root.app.remote ? "Déconnecter" : "Connecter"; primary: !root.app.remote
            enabled: root.app.remote || (address.text.trim() !== "" && token.text !== "")
            onClicked: {
                if (root.app.remote) { root.app.remote = false; return }
                root.app.remoteAddress = address.text.trim(); root.app.remoteToken = token.text
                root.app.remote = true; root.app.page = 1
            }
        }
    }
    S.Caption { Layout.fillWidth: true; visible: root.app.serving; text: "Serveur local sur http://127.0.0.1:8787 · " + root.app.serverLog; textFormat: Text.PlainText }
    RowLayout {
        Layout.fillWidth: true; Layout.topMargin: 8
        S.Title { text: "Informations" }
        Item { Layout.fillWidth: true }
        S.Button { text: "Réglage actif"; enabled: !root.app.busy && root.app.active > 0; onClicked: root.app.run("details", ["profiles", "show", String(root.app.active)]) }
        S.Button { text: "Historique"; enabled: !root.app.busy; onClicked: root.app.run("details", ["history"]) }
        S.Button { text: "Matériel"; enabled: !root.app.busy; onClicked: root.app.run("details", ["hardware"]) }
        S.Button { text: "Moteur"; enabled: !root.app.busy; onClicked: root.app.run("details", ["engine"]) }
    }
    QQ.ScrollView {
        Layout.fillWidth: true; Layout.fillHeight: true
        clip: true
        QQ.TextArea {
            readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap; textFormat: TextEdit.PlainText
            text: root.app.details ? JSON.stringify(root.app.details, null, 2) : ""
            color: S.Theme.text; selectionColor: S.Theme.selection
            font.family: S.Theme.fontMono; font.pixelSize: S.Theme.fontSmall
            background: Rectangle { color: S.Theme.field; radius: S.Theme.radiusCard }
        }
    }
}
