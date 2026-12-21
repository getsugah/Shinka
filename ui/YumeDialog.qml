import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

QQ.Dialog {
    id: root
    required property var app
    signal memoryChanged()
    title: "Yume · Consolidation"
    modal: true
    anchors.centerIn: parent
    width: Math.min(780, parent.width - 32)
    height: Math.min(660, parent.height - 32)
    closePolicy: QQ.Popup.NoAutoClose
    property var report: ({})
    property var history: []
    property int last: 0
    property int offset: 0
    property int historyOffset: 0
    property var batch: null
    property bool running: false
    property bool interrupted: false
    property double started: 0
    property string notice: ""
    readonly property var cycle: report.cycle || ({})
    readonly property var choices: [{model:"", label:"Modèle actif"}].concat(app.models
        .filter(m => m.available && app.profileOf(m.path))
        .map(m => ({model:m.path,label:app.displayName(m)})))
    function request(op, params) {
        const r = bridge.memory(Object.assign({op:"yume-" + op,id:cycle.id || 0}, params || {}))
        if (r.error) { notice = r.error; return null }
        return r
    }
    function refresh() {
        const h = request("history",{offset:historyOffset})
        if (h) { history = h.rows; last = h.last || 0 }
    }
    function date(ts) { return new Date(ts * 1000).toLocaleString(Qt.locale("fr_FR"), "d MMM yyyy HH:mm") }
    function showReport(id, n) {
        const r = request("report",{id:id,offset:n})
        if (r) { report = r; offset = n }
    }
    function start() {
        notice = ""; offset = 0
        const r = request("begin")
        if (!r) return
        report = r
        if (cycle.state !== "analyse") return
        running = true; interrupted = false; app.yumeBusy = true
        nextBatch()
    }
    function nextBatch() {
        if (!running) return
        if (!app.ready || !app.serving || app.remote) { stop("Le moteur local a été arrêté."); return }
        const r = request("next",{context:app.context})
        if (!r) { stop(notice); return }
        if (!r.nonce) { report = r; stop(""); refresh(); return }
        batch = r; started = Date.now()
        if (!bridge.inferYume(r.system,r.prompt,r.limit)) stop("Le moteur local est occupé.")
    }
    function stop(why) {
        interrupted = true; running = false
        batch = null; app.yumeBusy = false
        bridge.stopYume()
        notice = why
        if (cycle.id) showReport(cycle.id,0)
    }
    Connections {
        target: bridge
        function onYumeResult(error, output, usage) {
            if (root.interrupted || !root.running || !root.batch) return
            if (error) { root.stop(error); return }
            const r = root.request("stage",{nonce:root.batch.nonce,output:output,
                prompt_tokens:usage.prompt_tokens,completion_tokens:usage.completion_tokens,ms:Date.now()-root.started})
            if (!r) { root.stop(root.notice); return }
            root.batch = null
            root.showReport(root.cycle.id,0)
            Qt.callLater(root.nextBatch)
        }
    }
    onOpened: { historyOffset = 0; refresh() }
    onClosed: if (running) stop("Analyse interrompue.")

    contentItem: ColumnLayout {
        RowLayout {
            Layout.fillWidth: true
            QQ.ComboBox { id: modelChoice; Layout.fillWidth: true; model: root.choices; textRole: "label"; enabled: !root.running }
            S.Button {
                text: "Charger"
                enabled: !root.running && !root.app.chatBusy && !root.app.busy && !bridge.browserBusy &&
                    (modelChoice.currentIndex > 0 || !!root.app.current)
                onClicked: root.app.start(root.choices[modelChoice.currentIndex].model || root.app.current.model, true)
            }
        }
        RowLayout {
            S.Button {
                text: root.cycle.state === "analyse" ? "Reprendre" : "Lancer une consolidation"
                primary: true
                enabled: !root.running && !root.app.chatBusy && !root.app.busy && !bridge.browserBusy &&
                    root.app.serving && root.app.ready && !root.app.remote &&
                    (modelChoice.currentIndex <= 0 ||
                     (root.app.current && root.app.current.model === root.choices[modelChoice.currentIndex].model))
                onClicked: root.start()
            }
            S.Button { text: "Interrompre"; enabled: root.running; onClicked: root.stop("Analyse interrompue. Le dernier lot validé est conservé.") }
            S.Button { text: "Fermer"; onClicked: root.close() }
        }
        S.Caption {
            Layout.fillWidth: true
            text: (root.last ? "Dernière consolidation · " + root.date(root.last) : "Aucune consolidation terminée") +
                (root.app.serving && root.app.ready && !root.app.remote && root.app.current ? " · " + root.app.nameOf(root.app.current.model) : " · Chargez un modèle local")
        }
        QQ.ProgressBar { Layout.fillWidth: true; visible: root.running; indeterminate: true }
        S.Caption {
            Layout.fillWidth: true; visible: !!root.cycle.id
            text: "Cycle " + root.cycle.id + " · " + root.cycle.state + " · " + root.cycle.batches + " lots · " +
                (root.batch ? root.batch.remaining : root.report.remaining) + " discussions à traiter · " +
                Math.round(root.cycle.ms/1000) + " s · " + root.cycle.prompt + " tokens lus / " + root.cycle.generated + " générés" +
                (root.cycle.unknown ? " · mesures partielles" : "")
        }
        S.Caption { Layout.fillWidth: true; visible: !!root.notice; text: root.notice; textFormat: Text.PlainText; wrapMode: Text.Wrap }
        RowLayout {
            Layout.fillWidth: true
            QQ.ComboBox {
                id: cycles
                Layout.fillWidth: true; enabled: !root.running
                model: root.history.map(h => "Cycle " + h.id + " · " + root.date(h.created) + " · " + h.state)
                onActivated: i => { root.notice = ""; root.showReport(root.history[i].id,0) }
            }
            S.Button { text: "Plus récents"; enabled: !root.running && root.historyOffset > 0
                onClicked: { root.historyOffset -= 50; root.refresh() } }
            S.Button { text: "Plus anciens"; enabled: !root.running && root.history.length === 50
                onClicked: { root.historyOffset += 50; root.refresh() } }
            S.Button {
                text: "Terminer le cycle"; enabled: root.cycle.state === "rapport"
                onClicked: { const r = root.request("finish"); if (r) { root.report = r; root.notice = ""; root.refresh() } }
            }
            S.Button {
                text: "Annuler les modifications"; enabled: root.cycle.state === "terminé"
                onClicked: undo.open()
            }
        }
        ListView {
            id: proposals
            Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 6
            model: root.report.rows || []
            QQ.ScrollBar.vertical: QQ.ScrollBar {}
            delegate: Rectangle {
                required property var modelData
                width: proposals.width; implicitHeight: details.implicitHeight + 20
                color: S.Theme.card; border.color: S.Theme.line; radius: S.Theme.radiusCard
                ColumnLayout {
                    id: details
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 10 }
                    S.Caption { text: modelData.kind + " · " + modelData.change + " · " + modelData.status }
                    S.Label {
                        Layout.fillWidth: true; wrapMode: Text.Wrap; textFormat: Text.PlainText
                        text: modelData.data ? modelData.data.content : "Souvenir oublié"
                    }
                    S.Caption {
                        Layout.fillWidth: true; visible: !!modelData.previous; wrapMode: Text.Wrap; textFormat: Text.PlainText
                        text: "Fiche actuelle · " + (modelData.previous || "")
                    }
                    S.Caption {
                        Layout.fillWidth: true; visible: !!modelData.data; wrapMode: Text.Wrap; textFormat: Text.PlainText
                        text: modelData.data ? "« " + modelData.data.quote + " »\n" + modelData.data.source +
                            " · confiance " + Math.round(modelData.data.confidence * 100) + " %" : ""
                    }
                    RowLayout {
                        visible: root.cycle.state === "rapport" && modelData.status === "à valider"
                        S.Button {
                            text: modelData.kind === "hypothèse" ? "Garder à vérifier" : modelData.previous ? "Remplacer la fiche" : "Valider"
                            enabled: !!modelData.data && modelData.change !== "doublon" && modelData.change !== "conflit multiple"
                            onClicked: root.decide(modelData.id,true)
                        }
                        S.Button { text: "Rejeter"; onClicked: root.decide(modelData.id,false) }
                    }
                }
            }
        }
        RowLayout {
            S.Button { text: "Précédent"; enabled: !root.running && root.offset > 0; onClicked: root.showReport(root.cycle.id, root.offset-40) }
            S.Button { text: "Suivant"; enabled: !root.running && !!root.report.rows && root.report.rows.length === 40; onClicked: root.showReport(root.cycle.id, root.offset+40) }
        }
    }
    function decide(id, accept) {
        notice = ""
        if (request("decide",{proposal:id,accept:accept})) {
            showReport(cycle.id,offset)
            memoryChanged()
        }
    }
    QQ.Dialog {
        id: undo
        title: "Annuler les modifications du cycle ?"
        anchors.centerIn: parent
        modal: true; standardButtons: QQ.Dialog.Cancel | QQ.Dialog.Ok
        onAccepted: {
            const r = root.request("undo")
            if (r) { root.report = r; root.notice = ""; root.refresh(); root.memoryChanged() }
        }
    }
}
