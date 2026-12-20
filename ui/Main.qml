// Fenêtre de Shinka : état commun et enchaînement des opérations.
import QtQuick
import QtQuick.Layouts
import Sora.UI as S

Window {
    id: win
    visible: !checking
    width: 940; height: 700; minimumWidth: 790; minimumHeight: 580
    title: "Shinka"
    color: S.Theme.window

    // Opération en cours dans le moteur : "", "optimize", "download", "import"…
    property string task: ""
    readonly property bool busy: task !== ""
    property string target: ""          // modèle concerné par l'opération (chemin ou identifiant)
    property real progress: -1          // 0 à 1, négatif si inconnu
    property string step: ""
    property int elapsed: 0
    property string error: ""

    property var catalogue: ({ models: [] })
    property var models: []
    property var profiles: []
    property int active: 0

    // Serveur local : arrêté, chargement, prêt.
    property bool serving: false
    property bool ready: false
    property int wanted: 0              // profil à démarrer dès l'arrêt du précédent
    property var afterStop: null
    property string serverLog: ""
    property int context: 0

    // Serveur distant facultatif (page Avancé).
    property bool remote: false
    property string remoteAddress: ""
    property string remoteToken: ""
    readonly property string address: remote ? remoteAddress : "http://127.0.0.1:8787"
    readonly property string token: remote ? remoteToken : ""

    property int page: 0
    property var details: null

    function run(name, args, about) {
        if (busy) return false
        error = ""; step = ""; progress = -1; elapsed = 0
        target = about || ""; task = name
        bridge.execute(name, args)
        return true
    }
    // Les mesures et le serveur ne peuvent pas utiliser le moteur en même temps.
    function whenStopped(action) {
        if (!serving) return action()
        afterStop = action
        bridge.host(false, 0, 0)
    }
    function refresh() { run("models", ["models", "list"]) }
    function optimize(path, context, deep) {
        whenStopped(() => run("optimize", ["optimize", "--progress", "--model", path, "--context", String(context),
            "--depth", deep ? "deep" : "quick", "--budget-seconds", "7200"], path))
    }
    function download(id) { run("download", ["models", "download", id, "--progress"], id) }
    function start(profile) {
        remote = false
        page = 1
        if (serving && active === profile) return
        whenStopped(() => { error = ""; serverLog = ""; active = profile; bridge.host(true, 8787, profile) })
    }
    // Profil le plus récent d'un modèle.
    function profileOf(path) { return profiles.find(p => p.model === path) || null }
    readonly property var current: profiles.find(p => p.id === active) || null
    function nameOf(path) {
        const m = models.find(m => m.path === path)
        return m ? displayName(m) : path.split("/").pop()
    }
    function displayName(m) {
        const known = catalogue.models.find(c => m.path.endsWith("/" + c.variant + "/" + m.path.split("/").pop()))
        return known ? known.name : m.path.split("/").pop().replace(/(-00001-of-\d+)?\.gguf$/, "")
    }
    function size(bytes) { return bytes < 1e8 ? Math.max(1, Math.round(bytes / 1e6)) + " Mo" : (bytes / 1e9).toLocaleString(Qt.locale("fr_FR"), "f", 1) + " Go" }
    function speed(tps) {
        const word = tps >= 30 ? "Très rapide" : tps >= 12 ? "Rapide" : tps >= 5 ? "Correct" : "Lent"
        return word + " · " + Math.round(tps) + " tokens/s"
    }
    function duration(s) { return s < 60 ? s + " s" : Math.floor(s / 60) + " min " + String(s % 60).padStart(2, "0") }

    Binding { target: S.Theme; property: "dark"; value: bridge.dark }
    Component.onCompleted: if (!checking) run("status", ["status"])
    Timer { interval: 1000; repeat: true; running: win.busy; onTriggered: win.elapsed++ }
    // Chargement du modèle : interroger le serveur jusqu'à ce qu'il réponde.
    Timer {
        interval: 500; repeat: true; triggeredOnStart: true
        running: (win.serving || (win.remote && win.page === 1)) && !win.ready
        onTriggered: bridge.request(win.address, win.token, "/api/status")
    }
    onRemoteChanged: ready = false
    onClosing: chat.leave()

    Connections {
        target: bridge
        function onProgress(data) {
            const v = JSON.parse(data)
            if (v.stage === "download") { win.progress = v.received / v.bytes; win.step = win.size(v.received) + " sur " + win.size(v.bytes) }
            else if (v.stage === "verify") { win.progress = -1; win.step = "Vérification du fichier…" }
            else {
                const where = v.parameters.gpu_layers > 0 ? "carte graphique" : "processeur"
                const what = ({ screen: "Recherche", warmup: "Préparation", measurement: "Mesure", validation: "Vérification" })[v.stage] || "Mesure"
                win.step = what + " sur " + where + " · essai " + v.trial
            }
        }
        function onResult(action, ok, data) {
            const about = win.target
            win.task = ""; win.target = ""
            if (!ok) {
                win.error = data.includes("annulation") ? "" : data || "Opération interrompue."
                if (action === "optimize" || action === "download") win.refresh()
                return
            }
            let v
            try { v = JSON.parse(data) } catch (e) { win.error = "Réponse du moteur illisible."; return }
            if (action === "status") { win.active = v.active || 0; win.refresh() }
            else if (action === "models") { win.models = v; win.run("profiles", ["profiles", "list"]) }
            else if (action === "profiles") { win.profiles = v; win.run("catalog", ["models", "catalog"]) }
            else if (action === "catalog") win.catalogue = v
            else if (action === "details") { win.details = v; win.page = 2 }
            else {
                if (action === "optimize" && win.active === 0) win.active = v.id
                win.refresh()
            }
        }
        function onHosting(running, error) {
            win.serving = running
            win.ready = false
            if (running) return
            if (error) win.error = error
            const next = win.afterStop
            win.afterStop = null
            if (next) next()
        }
        function onServerLog(info) { win.serverLog = info }
        function onReply(endpoint, ok, data) {
            if (endpoint !== "/api/status" || !ok) return
            try { const v = JSON.parse(data); win.ready = v.ready; win.context = v.context } catch (e) { }
        }
    }

    ColumnLayout {
        anchors.fill: parent; anchors.margins: 24; spacing: 16
        RowLayout {
            Layout.fillWidth: true; Layout.preferredHeight: 32
            S.Segmented {
                options: ["Modèles", "Discussion", "Avancé"]; segmentWidth: 110; name: "Pages"
                currentIndex: win.page
                onActivated: i => { win.page = i; currentIndex = Qt.binding(() => win.page) }
            }
            Item { Layout.fillWidth: true }
            Rectangle {
                visible: win.serving || win.remote
                implicitWidth: 8; implicitHeight: 8; radius: 4
                color: win.ready ? S.Theme.success : S.Theme.warning
            }
            S.Caption {
                Layout.maximumWidth: 420
                textFormat: Text.PlainText
                text: win.remote ? win.remoteAddress : !win.serving ? "" : (win.current ? win.nameOf(win.current.model) : "") + (win.ready ? "" : " · chargement…")
            }
            S.Button { visible: win.serving; text: "Arrêter"; onClicked: bridge.host(false, 0, 0) }
        }
        Rectangle {
            visible: win.error !== ""
            Layout.fillWidth: true
            implicitHeight: message.implicitHeight + 20
            radius: S.Theme.radiusCard; color: S.Theme.dangerSoft
            S.Label {
                id: message
                anchors { left: parent.left; right: close.left; verticalCenter: parent.verticalCenter; leftMargin: 14; rightMargin: 8 }
                text: win.error; textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 4; elide: Text.ElideRight
            }
            S.IconButton { id: close; anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } icon: "close"; name: "Fermer"; onClicked: win.error = "" }
        }
        StackLayout {
            currentIndex: win.page
            Layout.fillWidth: true; Layout.fillHeight: true
            ModelsPage { app: win }
            ChatPage { id: chat; app: win }
            AdvancedPage { app: win }
        }
    }
}
