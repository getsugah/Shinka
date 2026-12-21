// Réglage en cours : avancement, meilleure vitesse mesurée, mémoire occupée, classement.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

QQ.ScrollView {
    id: root
    required property var app
    readonly property bool running: app.task === "optimize"
    readonly property var ranking: app.tuneReport.ranking
        ? app.tuneReport.ranking.map(r => ({label:app.describe(r.parameters), short:r.short_decode_tps, long:r.long_decode_tps}))
        : app.ranking()
    readonly property var reference: app.tuneReport.placement_reference || ({})
    readonly property var winner: app.tuneReport.winner || ({})
    property var live: ({})
    contentWidth: availableWidth; clip: true
    Timer { interval: 1000; repeat: true; triggeredOnStart: true; running: root.visible && root.running; onTriggered: root.live = bridge.resources() }

    component Panel: Rectangle {
        default property alias content: inner.data
        Layout.fillWidth: true; Layout.fillHeight: true
        implicitHeight: inner.implicitHeight + 36
        radius: S.Theme.radiusCard; color: S.Theme.card; border.color: S.Theme.line
        ColumnLayout { id: inner; anchors { left: parent.left; right: parent.right; top: parent.top; margins: 18 } spacing: 8 }
    }

    ColumnLayout {
        width: root.availableWidth; spacing: 14
        RowLayout {
            Layout.fillWidth: true; spacing: 14
            Monogram { name: root.app.tuned ? root.app.nameOf(root.app.tuned) : ""; publisher: root.app.tuned ? root.app.publisherOf(root.app.tuned) : "" }
            ColumnLayout {
                Layout.fillWidth: true; spacing: 2
                S.PageTitle { Layout.fillWidth: true; text: root.app.tuned ? root.app.nameOf(root.app.tuned) : ""; textFormat: Text.PlainText }
                S.Caption { text: (root.running ? "Réglage en cours" : "Réglage terminé") + " · contexte " + Math.round(root.app.tunedContext / 102.4) / 10 + "k" }
            }
            S.Button { visible: root.running; text: "Arrêter"; onClicked: bridge.cancel() }
            S.Button { visible: !root.running; text: "Discuter"; primary: true; enabled: !root.app.busy; onClicked: root.app.start(root.app.tuned) }
        }
        S.Caption {
            Layout.fillWidth: true; wrapMode: Text.Wrap
            visible: root.reference.short_gain_percent !== undefined
            text: "Écart à la référence · court " + root.reference.short_gain_percent?.toFixed(1) +
                " % · long " + root.reference.long_gain_percent?.toFixed(1) + " %"
        }
        S.Caption {
            Layout.fillWidth: true; wrapMode: Text.Wrap
            readonly property var measures: [
                root.winner.load_ms != null ? "Chargement " + Math.round(root.winner.load_ms) + " ms" : "",
                root.winner.first_token_ms != null ? "Première sortie " + Math.round(root.winner.first_token_ms) + " ms" : "",
                root.winner.draft_acceptance != null ? "Acceptation " + Math.round(root.winner.draft_acceptance * 100) + " %" : "",
                root.winner.peak_rss_kib != null ? "Pic RAM " + (root.winner.peak_rss_kib / 1048576).toFixed(2) + " Gio" : "",
                root.winner.minimum_free_vram_bytes != null ? "VRAM libre min. " + (root.winner.minimum_free_vram_bytes / 1073741824).toFixed(2) + " Gio" : ""
            ].filter(Boolean)
            visible: measures.length > 0
            text: measures.join(" · ")
        }
        QQ.TextArea {
            Layout.fillWidth: true; visible: !!root.app.tuneReport.winner
            readOnly: true; textFormat: TextEdit.PlainText; selectByMouse: true
            wrapMode: TextEdit.Wrap; font.family: S.Theme.fontMono; color: S.Theme.text
            text: root.app.tuneReport.winner ? JSON.stringify(root.app.tuneReport.winner.parameters, null, 2) : ""
        }
        S.Caption {
            Layout.fillWidth: true; wrapMode: Text.Wrap
            visible: !!root.app.tuneAudit.ignored
            text: Object.entries(root.app.tuneAudit.ignored || {}).filter(e => e[1])
                .map(e => e[0] + " · " + e[1]).join("\n")
        }
        ColumnLayout {
            Layout.fillWidth: true; spacing: 6; visible: root.running
            Rectangle {
                Layout.fillWidth: true; implicitHeight: 6; radius: 3; color: S.Theme.track
                Rectangle {
                    width: parent.width * Math.max(0.01, root.app.progress); height: 6; radius: 3; color: S.Theme.accent
                    Behavior on width { NumberAnimation { duration: S.Theme.durationNormal } }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                S.Caption { text: root.app.step || "Préparation…" }
                Item { Layout.fillWidth: true }
                S.Caption { text: root.app.duration(root.app.elapsed) }
            }
        }
        RowLayout {
            Layout.fillWidth: true; spacing: 14
            Panel {
                Layout.preferredWidth: 3
                S.Caption { text: root.running ? "Meilleure vitesse jusqu'ici" : "Vitesse obtenue" }
                RowLayout {
                    spacing: 8
                    S.Label { text: root.ranking.length ? Math.round(root.ranking[0].short) : "–"; font.pixelSize: 44; font.weight: Font.DemiBold; color: S.Theme.success }
                    S.Label { text: "tokens/s"; color: S.Theme.textSecondary; Layout.alignment: Qt.AlignBottom; Layout.bottomMargin: 9 }
                }
                Fact { visible: root.ranking.length > 0 && root.ranking[0].long > 0; label: "Discussion longue"; value: root.ranking.length ? Math.round(root.ranking[0].long) + " tokens/s" : "" }
                Fact { visible: root.ranking.length > 0; label: "Répartition"; value: root.ranking.length ? root.ranking[0].label : "" }
                Fact { visible: root.running && root.app.trying !== ""; label: "Essai en cours"; value: root.app.trying }
            }
            Panel {
                visible: root.running
                Layout.preferredWidth: 2
                S.Caption { text: "Utilisation actuelle" }
                Gauge { visible: root.live.vram > 0; label: "Carte graphique"; used: root.live.vramUsed || 0; total: root.live.vram || 0 }
                Gauge { label: "Mémoire"; used: root.live.ramUsed || 0; total: root.live.ram || 0; tint: S.Theme.warning }
                Fact { visible: root.live.heat > 0; label: "Température de la carte"; value: Math.round(root.live.heat || 0) + " °C" }
            }
        }
        S.Title { visible: root.ranking.length > 1; Layout.topMargin: 4; text: "Comparaison" }
        Repeater {
            model: root.ranking.slice(0, 6)
            Rectangle {
                id: row
                required property var modelData
                required property int index
                Layout.fillWidth: true; implicitHeight: 42
                radius: S.Theme.radiusControl; color: index === 0 ? S.Theme.selection : S.Theme.card
                Rectangle {
                    anchors { left: parent.left; bottom: parent.bottom; leftMargin: 14; bottomMargin: 5 }
                    width: (parent.width - 28) * row.modelData.short / root.ranking.reduce((m, r) => Math.max(m, r.short), 1); height: 2; radius: 1
                    color: row.index === 0 ? S.Theme.success : S.Theme.track
                }
                S.Label {
                    anchors { left: parent.left; leftMargin: 14; right: speed.left; rightMargin: 10; verticalCenter: parent.verticalCenter }
                    elide: Text.ElideRight; text: row.modelData.label
                }
                S.Label { id: speed; anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter } text: Math.round(row.modelData.short) + " tokens/s" + (row.modelData.long > 0 ? " · " + Math.round(row.modelData.long) + " en longue" : ""); color: row.index === 0 ? S.Theme.text : S.Theme.textSecondary }
            }
        }
    }
}
