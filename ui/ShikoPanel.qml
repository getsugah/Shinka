import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import QtQuick.Dialogs
import Sora.UI as S

QQ.Dialog {
    id: root
    required property var app
    title: "Shikō · Modèle résident"
    modal: true
    anchors.centerIn: parent
    width: Math.min(570, parent.width - 24)
    height: Math.min(575, parent.height - 24)
    standardButtons: QQ.Dialog.Close
    readonly property var resident: bridge.shiko
    readonly property bool stopped: resident.state === "off" || resident.state === "error"
    property var metrics: ({})
    property string notice: ""

    function mib(bytes) { return Math.round((bytes || 0) / 1048576) + " Mio" }
    function tps(rate) { return rate == null ? "—" : Number(rate).toFixed(1) + " tok/s" }
    Timer {
        interval: 1200; repeat: true; running: root.visible; triggeredOnStart: true
        onTriggered: root.metrics = bridge.shikoResources()
    }
    FileDialog {
        id: picker
        title: "Choisir un fichier GGUF"
        nameFilters: ["Modèles GGUF (*.gguf)"]
        onAccepted: modelPath.text = bridge.localPath(selectedFile)
    }
    contentItem: QQ.ScrollView {
        contentWidth: availableWidth
        clip: true
        ColumnLayout {
            width: parent.width; spacing: 10
            S.Caption {
                Layout.fillWidth: true; wrapMode: Text.Wrap
                text: "Modèle CPU local. Le chargement est manuel à chaque session."
            }
            RowLayout {
                Layout.fillWidth: true
                S.TextField {
                    id: modelPath; Layout.fillWidth: true; enabled: root.stopped
                    placeholder: "Chemin du modèle GGUF"; text: bridge.setting("Shiko/model", "")
                }
                S.Button { text: "Choisir…"; enabled: root.stopped; onClicked: picker.open() }
            }
            GridLayout {
                columns: 4; Layout.fillWidth: true
                S.Caption { text: "Threads CPU" }
                QQ.SpinBox { id: threads; enabled: root.stopped; from: 1; to: Math.max(1, bridge.threads()); editable: true
                    value: Number(bridge.setting("Shiko/threads", String(Math.min(2, to)))) }
                S.Caption { text: "Contexte" }
                QQ.SpinBox { id: context; enabled: root.stopped; from: 256; to: 32768; stepSize: 256; editable: true
                    value: Number(bridge.setting("Shiko/context", "2048")) }
                S.Caption { text: "Batch" }
                QQ.SpinBox { id: batch; enabled: root.stopped; from: 16; to: Math.min(2048, context.value); stepSize: 16; editable: true
                    value: Number(bridge.setting("Shiko/batch", "128")) }
                S.Caption { text: "Cache KV" }
                QQ.ComboBox { id: cache; enabled: root.stopped; model: ["f16","q8_0","q4_0"]
                    currentIndex: Math.max(0, model.indexOf(bridge.setting("Shiko/kv", "f16"))) }
            }
            RowLayout {
                S.Button {
                    text: root.stopped ? "Charger Shikō" : "Décharger Shikō"
                    primary: root.stopped
                    enabled: root.stopped
                        ? !!modelPath.text.trim() && !root.app.busy && !root.app.afterStop &&
                          (!root.app.serving || root.app.ready || root.app.remote)
                        : root.resident.state !== "stopping"
                    onClicked: {
                        root.notice = ""
                        if (!root.stopped) { bridge.stopShiko(); return }
                        if (!bridge.startShiko(modelPath.text.trim(),threads.value,context.value,batch.value,cache.currentText)) {
                            root.notice = "Une opération de chargement est en cours."
                            return
                        }
                        bridge.setSetting("Shiko/model",modelPath.text.trim())
                        bridge.setSetting("Shiko/threads",String(threads.value))
                        bridge.setSetting("Shiko/context",String(context.value))
                        bridge.setSetting("Shiko/batch",String(batch.value))
                        bridge.setSetting("Shiko/kv",cache.currentText)
                    }
                }
                S.Caption {
                    text: ({off:"Désactivé",loading:"Chargement…",ready:"Prêt",stopping:"Déchargement…",error:"Erreur"})[root.resident.state] || ""
                }
            }
            S.Caption {
                Layout.fillWidth: true; wrapMode: Text.Wrap
                text: "Principal · RAM " + root.mib(root.metrics.modelRam) + " · VRAM " + root.mib(root.metrics.modelVram) +
                      " · " + root.tps(root.metrics.principalSpeed)
            }
            S.Caption {
                Layout.fillWidth: true; wrapMode: Text.Wrap
                text: "Shikō · RAM " + root.mib(root.metrics.residentRam) + " · VRAM " + root.mib(root.metrics.residentVram) +
                      " · " + root.tps(root.resident.speed) +
                      (root.resident.promptSpeed != null ? " · prompt " + root.tps(root.resident.promptSpeed) : "")
            }
            S.Caption {
                visible: root.resident.state === "ready" && root.resident.loadMs != null
                text: visible ? "Chargement " + (root.resident.loadMs / 1000).toFixed(2) + " s" : ""
            }
            S.Title { text: "Tester Shikō" }
            RowLayout {
                Layout.fillWidth: true
                S.TextField { id: prompt; Layout.fillWidth: true; placeholder: "Message de test"; enabled: root.resident.state === "ready" && !root.resident.busy
                    onAccepted: if (test.enabled) test.clicked() }
                S.Button {
                    id: test
                    text: root.resident.busy ? "Interrompre" : "Envoyer"
                    enabled: root.resident.state === "ready" && (root.resident.busy || (!!prompt.text.trim() && root.app.task !== "optimize"))
                    onClicked: {
                        root.notice = ""
                        if (root.resident.busy) bridge.cancelShikoTest()
                        else if (!bridge.testShiko(prompt.text)) root.notice = "Un benchmark est en cours."
                    }
                }
            }
            S.Caption {
                Layout.fillWidth: true; wrapMode: Text.Wrap; textFormat: Text.PlainText
                visible: !!text; text: root.resident.error || root.notice
            }
            QQ.TextArea {
                Layout.fillWidth: true; readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap; textFormat: TextEdit.PlainText
                visible: !!text; text: root.resident.answer || ""; color: S.Theme.text
                background: Rectangle { radius: S.Theme.radiusControl; color: S.Theme.field }
            }
        }
    }
}
