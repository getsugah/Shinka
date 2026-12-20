// Réglages du modèle et de la discussion, vitesse mesurée.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

Rectangle {
    id: root
    required property var app
    required property var chat
    readonly property var profile: app.current
    readonly property int wanted: profile ? app.contextOf(profile.model) : 0
    color: S.Theme.card; radius: S.Theme.radiusCard; border.color: S.Theme.line

    // Relevé toutes les deux secondes tant que le modèle tourne et que le panneau est visible.
    property var live: ({})
    readonly property bool watching: visible && app.serving && !app.remote
    onWatchingChanged: if (!watching) live = {}
    Timer { interval: 2000; repeat: true; triggeredOnStart: true; running: root.watching; onTriggered: root.live = bridge.resources() }
    // Part des couches du modèle, en poids, calculée par la carte.
    readonly property var split: profile && profile.split ? profile.split : null
    readonly property int share: split ? Math.round(split.card_share * 100) : 0

    component Section: S.Label { Layout.topMargin: 10; font.weight: Font.DemiBold }

    QQ.ScrollView {
        anchors { fill: parent; margins: 16 }
        contentWidth: availableWidth; clip: true
        ColumnLayout {
            width: parent.width; spacing: 8
            S.Title { text: "Réglages" }

            Section { visible: !!root.profile && !root.app.remote; text: "Contexte" }
            ContextPicker {
                visible: !!root.profile && !root.app.remote
                Layout.fillWidth: true
                value: root.wanted; most: root.profile ? root.app.mostContext(root.profile.model) : 4096
                onPicked: n => root.app.chooseContext(root.profile.model, n)
            }
            S.Caption {
                visible: !!root.profile && !root.app.remote
                Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone
                text: "Mémoire de la discussion : environ " + (Math.round(root.wanted * 0.6 / 500) * 500).toLocaleString(Qt.locale("fr_FR"), "f", 0) + " mots."
            }
            S.Button {
                readonly property bool tuned: !!root.profile && !!root.app.profileFor(root.profile.model, root.wanted)
                visible: !!root.profile && !root.app.remote && (!tuned || (root.app.ready && root.app.context !== root.wanted))
                Layout.fillWidth: true; primary: true; enabled: !root.app.busy && !root.chat.answering
                text: tuned ? "Appliquer" : "Régler pour " + root.wanted / 1024 + "k…"
                onClicked: tuned ? root.app.start(root.profile.model) : root.app.askTune(root.profile.model)
            }

            Section { text: "Réflexion" }
            S.Segmented {
                options: ["Sans", "Courte", "Libre"]; segmentWidth: Math.floor((root.width - 36) / 3); name: "Réflexion"
                currentIndex: root.app.thinking
                onActivated: i => { root.app.thinking = i; currentIndex = Qt.binding(() => root.app.thinking) }
            }
            S.Caption {
                Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone
                text: ["Réponse immédiate, moins fiable sur les questions difficiles.", "Environ 400 tokens avant de répondre.", "Sans limite : plus lent, plus fiable."][root.app.thinking]
            }

            Section { text: "Réponses" }
            S.Segmented {
                options: ["Précises", "Normales", "Créatives"]; segmentWidth: Math.floor((root.width - 36) / 3); name: "Réponses"
                currentIndex: root.app.style
                onActivated: i => { root.app.style = i; currentIndex = Qt.binding(() => root.app.style) }
            }

            Section { text: "Vitesse" }
            Fact { visible: root.chat.speed > 0; label: "Dernière réponse"; value: Math.round(root.chat.speed) + " tokens/s" }
            Fact { visible: root.chat.reading > 0; label: "Lecture"; value: Math.round(root.chat.reading) + " tokens/s" }
            Fact { visible: !!root.profile && !root.app.remote; label: "Mesurée au réglage"; value: root.profile ? Math.round(root.profile.winner.short_decode_tps) + " tokens/s" : "" }
            Fact { visible: !!root.profile && !root.app.remote && root.profile.winner.sustained === true; label: "Discussion longue"; value: root.profile ? Math.round(root.profile.winner.long_decode_tps) + " tokens/s" : "" }

            Section { visible: root.live.modelVram > 0 || root.live.modelRam > 0; text: "Utilisation" }
            Gauge { visible: root.live.modelVram > 0; label: "Modèle, carte"; used: root.live.modelVram || 0; total: root.live.vram || 0 }
            // À côté de la carte, le moteur seul occupe quelques centaines de Mo.
            Gauge { visible: root.live.modelRam > (root.live.modelVram > 0 ? 536870912 : 0); label: "Modèle, mémoire"; used: root.live.modelRam || 0; total: root.live.ram || 0; tint: S.Theme.warning }
            Fact { visible: root.live.junction > 0; label: "Jonction · mémoire"; value: Math.round(root.live.junction || 0) + (root.live.memory > 0 ? " · " + Math.round(root.live.memory) : "") + " °C" }

            Section { visible: !!root.profile && !root.app.remote; text: "Répartition" }
            ColumnLayout {
                visible: !!root.split && !root.app.remote
                Layout.fillWidth: true; spacing: 5
                Fact { label: "Carte " + root.share + " %"; value: "Processeur " + (100 - root.share) + " %" }
                Rectangle {
                    Layout.fillWidth: true; implicitHeight: 6; radius: 3; color: root.share < 100 ? S.Theme.warning : S.Theme.accent
                    Rectangle { visible: root.share > 0; width: parent.width * root.share / 100; height: 6; radius: 3; color: S.Theme.accent }
                }
                S.Caption {
                    Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone
                    visible: text !== ""
                    text: !root.split || !root.split.card_layers ? "" : root.split.card_layers + " couches sur " + root.split.layers + " sur la carte"
                        + (root.split.memory_experts > 0 ? ", dont " + root.split.memory_experts + " avec leurs experts en mémoire." : ".")
                }
            }
            Fact { visible: !!root.profile && !root.app.remote; label: "Contexte réglé"; value: root.profile ? root.profile.context / 1024 + "k" : "" }
            S.Button {
                visible: !!root.profile && !root.app.remote
                Layout.fillWidth: true; Layout.topMargin: 4
                text: "Régler à nouveau…"; enabled: !root.app.busy && !root.chat.answering
                onClicked: root.app.askTune(root.profile.model)
            }
        }
    }
}
