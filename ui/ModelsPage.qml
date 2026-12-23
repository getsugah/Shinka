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
    readonly property bool downloadingLink: app.task === "downloadUrl"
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
        property bool moe: false    // reste rapide en débordant de la carte
        readonly property color tint: kind === "ideal" ? S.Theme.success : kind === "slow" ? S.Theme.warning : S.Theme.danger
        implicitWidth: fitText.implicitWidth + 16; implicitHeight: 20; radius: 10
        color: Qt.alpha(tint, 0.18)
        S.Label {
            id: fitText
            anchors.centerIn: parent
            text: kind === "ideal" ? "Idéal" : kind === "slow" ? (moe ? "Utilisable" : "Utilisable, plus lent") : "Trop gros"
            color: S.Theme.dark ? parent.tint : S.Theme.text; font.pixelSize: S.Theme.fontSmall
        }
    }
    component Row: Rectangle {
        default property alias content: inner.data
        Layout.fillWidth: true
        implicitHeight: Math.max(76, inner.implicitHeight + 24)
        radius: S.Theme.radiusCard; color: S.Theme.card; border.color: S.Theme.line
        RowLayout { id: inner; anchors { fill: parent; leftMargin: 14; rightMargin: 14 } spacing: 14 }
    }
    component Tile: Rectangle {
        property string icon
        property string label
        property string value
        Layout.fillWidth: true; implicitHeight: 62
        radius: S.Theme.radiusCard; color: S.Theme.card; border.color: S.Theme.line
        S.Glyph { id: mark; x: 14; anchors.verticalCenter: parent.verticalCenter; width: 20; height: 20; kind: parent.icon; ink: S.Theme.accent }
        Column {
            anchors { left: mark.right; leftMargin: 12; verticalCenter: parent.verticalCenter }
            S.Caption { text: label }
            S.Label { text: value; font.weight: Font.DemiBold }
        }
    }
    // Part du modèle dans la carte graphique, et part qui déborde en mémoire.
    component Room: RowLayout {
        property real bytes
        readonly property real card: Math.max(0, ((root.app.catalogue.vram || 0) - 1073741824) * 0.9)
        readonly property real inside: bytes > 0 ? Math.min(1, card / bytes) : 0
        spacing: 8
        Rectangle {
            implicitWidth: 120; implicitHeight: 5; radius: 2.5; color: S.Theme.warning; clip: true
            Rectangle { width: parent.width * parent.parent.inside; height: 5; radius: 2.5; color: S.Theme.success }
        }
        S.Caption {
            Layout.fillWidth: true
            text: root.app.size(bytes) + (inside >= 1 ? " dans la carte" : card <= 0 ? " en mémoire" : " dont " + root.app.size(bytes - card) + " en mémoire")
        }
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
            S.PageTitle { text: "Modèles" }
            Item { Layout.fillWidth: true }
            S.Button { text: "Ajouter un fichier…"; enabled: !root.app.busy; onClicked: picker.open() }
        }
        RowLayout {
            visible: !!root.app.catalogue.ram
            Layout.fillWidth: true; spacing: 10
            Tile { icon: "screen"; label: "Carte graphique"; value: root.app.catalogue.vram ? Math.round(root.app.catalogue.vram / 1073741824) + " Go" : "Aucune" }
            Tile { icon: "grid"; label: "Mémoire"; value: Math.round((root.app.catalogue.ram || 0) / 1073741824) + " Go" }
            Tile { icon: "drive"; label: "Disque libre"; value: Math.round((root.app.catalogue.free_disk || 0) / 1e9) + " Go" }
        }
        S.Title { Layout.topMargin: 10; text: "Installés" }
        S.Caption { visible: !root.app.models.length; text: "Aucun modèle" }
        Repeater {
            model: root.app.models
            Row {
                id: own
                required property var modelData
                readonly property var profile: root.app.profileOf(modelData.path)
                readonly property bool working: root.app.target === modelData.path
                readonly property bool current: root.app.serving && root.app.current && root.app.current.model === modelData.path
                Monogram { name: root.app.displayName(own.modelData); publisher: root.app.publisherOf(own.modelData.path) }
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
                            : (own.modelData.quantization ? own.modelData.quantization + " · " : "") + root.app.size(own.modelData.bytes) + " · " + (own.profile ? root.app.speed(own.profile.winner.short_decode_tps)
                              + " · " + root.app.place(own.profile) + " · contexte " + Math.round(own.profile.context / 102.4) / 10 + "k" : "À régler avant la première utilisation")
                    }
                    Progress { visible: own.working; Layout.fillWidth: true }
                }
                S.Button { visible: own.working; text: "Annuler"; onClicked: bridge.cancel() }
                S.Button {
                    visible: !own.working && own.modelData.available
                    text: "Régler…"; primary: !own.profile
                    enabled: !root.app.busy
                    onClicked: root.app.askTune(own.modelData.path)
                }
                S.Button {
                    visible: !own.working && own.modelData.available && !!own.profile
                    text: "Discuter"; primary: true; enabled: !root.app.busy
                    onClicked: root.app.start(own.modelData.path)
                }
                S.IconButton {
                    visible: !own.working; icon: "trash"; name: own.modelData.downloaded ? "Supprimer" : "Retirer"
                    enabled: !root.app.busy && !own.current
                    onClicked: root.removing = own.modelData.id
                }
            }
        }
        S.Title { Layout.topMargin: 14; text: "À télécharger" }
        Row {
            ColumnLayout {
                Layout.fillWidth: true; spacing: 4
                S.Label { text: "Lien direct GGUF"; font.weight: Font.Medium }
                S.TextField {
                    id: modelUrl
                    Layout.fillWidth: true
                    visible: !root.downloadingLink
                    enabled: !root.app.busy
                    placeholder: "https://…/modele.gguf"
                    input.inputMethodHints: Qt.ImhUrlCharactersOnly
                    onAccepted: if (downloadLink.enabled) downloadLink.clicked()
                }
                Progress { visible: root.downloadingLink; Layout.fillWidth: true }
            }
            S.Button {
                id: downloadLink
                visible: !root.downloadingLink
                enabled: !root.app.busy && /^https?:\/\/\S+$/.test(modelUrl.text.trim())
                text: "Télécharger"
                onClicked: root.app.downloadUrl(modelUrl.text.trim())
            }
            S.Button { visible: root.downloadingLink; text: "Annuler"; onClicked: bridge.cancel() }
        }
        Repeater {
            model: root.app.catalogue.models.filter(m => !m.installed)
            Row {
                id: offer
                required property var modelData
                readonly property bool working: root.app.target === modelData.id
                opacity: modelData.fit === "large" ? 0.6 : 1
                Monogram { name: offer.modelData.name; publisher: offer.modelData.publisher }
                ColumnLayout {
                    Layout.fillWidth: true; spacing: 4
                    RowLayout {
                        spacing: 8
                        S.Label { text: offer.modelData.name; font.weight: Font.Medium }
                        Fit { kind: offer.modelData.fit; moe: offer.modelData.moe }
                        S.Caption { visible: offer.modelData.recommended; text: "Recommandé pour ce PC"; color: S.Theme.link }
                    }
                    S.Caption {
                        visible: !offer.working; Layout.fillWidth: true
                        text: offer.modelData.publisher + " · " + offer.modelData.summary
                    }
                    Room { visible: !offer.working; Layout.fillWidth: true; bytes: offer.modelData.bytes }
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
        S.Caption { Layout.fillWidth: true; Layout.topMargin: 4; text: "Estimation d'après la taille du modèle. Catalogue hébergé sur Hugging Face." }
    }

    Connections {
        target: bridge
        function onResult(action, ok, data) {
            if (action === "downloadUrl" && ok) modelUrl.text = ""
        }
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
