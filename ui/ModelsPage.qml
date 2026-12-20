// Modèles présents, réglage automatique, et modèles à télécharger.
import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Controls as QQ
import Sora.UI as S

QQ.ScrollView {
    id: root
    required property var app
    property int removing: 0
    contentWidth: availableWidth
    clip: true

    FileDialog {
        id: picker
        title: "Ajouter un modèle"
        nameFilters: ["Modèles GGUF (*.gguf)"]
        onAccepted: root.app.run("import", ["models", "import", bridge.localPath(selectedFile)])
    }
    component Fit: Rectangle {
        property string kind
        readonly property color tint: kind === "ideal" ? S.Theme.success : kind === "slow" ? S.Theme.warning : S.Theme.danger
        implicitWidth: fitText.implicitWidth + 16; implicitHeight: 20; radius: 10
        color: Qt.alpha(tint, 0.18)
        S.Label {
            id: fitText
            anchors.centerIn: parent
            text: kind === "ideal" ? "Idéal" : kind === "slow" ? "Utilisable, plus lent" : "Trop gros"
            color: S.Theme.dark ? parent.tint : S.Theme.text; font.pixelSize: S.Theme.fontSmall
        }
    }
    component Row: Rectangle {
        default property alias content: inner.data
        Layout.fillWidth: true
        implicitHeight: Math.max(64, inner.implicitHeight + 24)
        radius: S.Theme.radiusCard; color: S.Theme.card; border.color: S.Theme.line
        RowLayout { id: inner; anchors { fill: parent; leftMargin: 16; rightMargin: 14 } spacing: 10 }
    }
    component Progress: ColumnLayout {
        spacing: 6
        S.Caption { Layout.fillWidth: true; text: (root.app.step || "Préparation…") + (root.app.task === "optimize" ? " · " + root.app.duration(root.app.elapsed) : "") }
        Rectangle {
            visible: root.app.progress >= 0
            Layout.fillWidth: true; implicitHeight: 4; radius: 2; color: S.Theme.track
            Rectangle { width: parent.width * Math.min(1, root.app.progress); height: 4; radius: 2; color: S.Theme.accent }
        }
    }

    ColumnLayout {
        width: root.availableWidth
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            S.Title { text: "Mes modèles" }
            Item { Layout.fillWidth: true }
            S.Button { text: "Ajouter un fichier…"; enabled: !root.app.busy; onClicked: picker.open() }
        }
        S.Caption { visible: !root.app.models.length; text: "Aucun modèle." }
        Repeater {
            model: root.app.models
            Row {
                id: own
                required property var modelData
                readonly property var profile: root.app.profileOf(modelData.path)
                readonly property bool working: root.app.target === modelData.path
                readonly property bool current: root.app.serving && root.app.current && root.app.current.model === modelData.path
                ColumnLayout {
                    Layout.fillWidth: true; spacing: 4
                    RowLayout {
                        spacing: 8
                        S.Label { text: root.app.displayName(own.modelData); textFormat: Text.PlainText; font.weight: Font.Medium; elide: Text.ElideRight; Layout.maximumWidth: 360 }
                        Fit { visible: !own.profile; kind: own.modelData.fit }
                    }
                    S.Caption {
                        visible: !own.working; Layout.fillWidth: true; textFormat: Text.PlainText
                        text: !own.modelData.available ? "Fichier introuvable"
                            : root.app.size(own.modelData.bytes) + " · " + (own.profile ? root.app.speed(own.profile.winner.short_decode_tps)
                              + (own.profile.winner.parameters.gpu_layers > 0 ? " sur la carte graphique" : " sur le processeur") : "À régler avant la première utilisation")
                    }
                    Progress { visible: own.working; Layout.fillWidth: true }
                }
                S.Button { visible: own.working; text: "Annuler"; onClicked: bridge.cancel() }
                S.Button {
                    visible: !own.working && own.modelData.available
                    text: own.profile ? "Régler à nouveau" : "Régler"; primary: !own.profile
                    enabled: !root.app.busy
                    onClicked: root.app.optimize(own.modelData.path, Math.min([4096, 8192, 16384][length.currentIndex], own.modelData.context_length || 16384), depth.currentIndex === 1)
                }
                S.Button {
                    visible: !own.working && own.modelData.available && !!own.profile
                    text: "Discuter"; primary: true; enabled: !root.app.busy
                    onClicked: root.app.start(own.profile.id)
                }
                S.IconButton {
                    visible: !own.working; icon: "trash"; name: own.modelData.downloaded ? "Supprimer" : "Retirer"
                    enabled: !root.app.busy && !own.current
                    onClicked: root.removing = own.modelData.id
                }
            }
        }
        RowLayout {
            visible: root.app.models.length > 0
            Layout.fillWidth: true; spacing: 10
            S.Caption { text: "Longueur des discussions" }
            S.Segmented { id: length; options: ["Courte", "Moyenne", "Longue"]; currentIndex: 1; segmentWidth: 74; name: "Longueur des discussions" }
            Item { Layout.fillWidth: true }
            S.Caption { text: "Réglage" }
            S.Segmented { id: depth; options: ["Rapide", "Approfondi"]; segmentWidth: 84; name: "Réglage" }
        }

        RowLayout {
            Layout.topMargin: 14; Layout.fillWidth: true
            S.Title { text: "Modèles à télécharger" }
            Item { Layout.fillWidth: true }
            S.Caption {
                visible: !!root.app.catalogue.ram
                text: (root.app.catalogue.vram ? "Carte graphique " + Math.round(root.app.catalogue.vram / 1073741824) + " Go · " : "Sans carte graphique · ")
                    + "Mémoire " + Math.round(root.app.catalogue.ram / 1073741824) + " Go · Disque libre " + Math.round(root.app.catalogue.free_disk / 1e9) + " Go"
            }
        }
        Repeater {
            model: root.app.catalogue.models.filter(m => !m.installed)
            Row {
                id: offer
                required property var modelData
                readonly property bool working: root.app.target === modelData.id
                opacity: modelData.fit === "large" ? 0.6 : 1
                ColumnLayout {
                    Layout.fillWidth: true; spacing: 4
                    RowLayout {
                        spacing: 8
                        S.Label { text: offer.modelData.name; font.weight: Font.Medium }
                        Fit { kind: offer.modelData.fit }
                        S.Caption { visible: offer.modelData.recommended; text: "Recommandé pour ce PC"; color: S.Theme.link }
                    }
                    S.Caption {
                        visible: !offer.working; Layout.fillWidth: true
                        text: offer.modelData.publisher + " · " + root.app.size(offer.modelData.bytes) + " · " + offer.modelData.summary
                    }
                    Progress { visible: offer.working; Layout.fillWidth: true }
                }
                S.Caption { visible: !offer.modelData.space && offer.modelData.fit !== "large"; text: "Espace disque insuffisant" }
                S.Button { visible: offer.working; text: "Annuler"; onClicked: bridge.cancel() }
                S.Button {
                    visible: !offer.working && offer.modelData.fit !== "large" && offer.modelData.space
                    text: offer.modelData.received > 0 ? "Reprendre" : "Télécharger"
                    primary: offer.modelData.recommended; enabled: !root.app.busy
                    onClicked: root.app.download(offer.modelData.id)
                }
            }
        }
        S.Caption { Layout.fillWidth: true; Layout.topMargin: 4; text: "Estimation d'après la taille du modèle. Téléchargements depuis Hugging Face." }
    }

    QQ.Dialog {
        id: confirm
        parent: QQ.Overlay.overlay
        anchors.centerIn: parent
        modal: true; padding: 20
        visible: root.removing > 0
        onClosed: root.removing = 0
        readonly property var entry: root.app.models.find(m => m.id === root.removing) || null
        background: Rectangle { color: S.Theme.menu; radius: S.Theme.radiusWindow; border.color: S.Theme.menuBorder }
        QQ.Overlay.modal: Rectangle { color: S.Theme.scrim }
        contentItem: ColumnLayout {
            spacing: 14
            S.Title { text: confirm.entry ? (confirm.entry.downloaded ? "Supprimer " : "Retirer ") + root.app.displayName(confirm.entry) + " ?" : ""; textFormat: Text.PlainText }
            S.Caption { text: !confirm.entry ? "" : confirm.entry.downloaded ? root.app.size(confirm.entry.bytes) + " seront libérés." : "Le fichier reste sur le disque." }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                S.Button { text: "Annuler"; onClicked: confirm.close() }
                S.Button {
                    text: confirm.entry && confirm.entry.downloaded ? "Supprimer" : "Retirer"; primary: true
                    onClicked: { const id = root.removing; confirm.close(); root.app.run("remove", ["models", "remove", String(id)]) }
                }
            }
        }
    }
}
