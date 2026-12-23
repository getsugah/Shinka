// Fenêtre de Shinka : état commun et enchaînement des opérations.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

Window {
    id: win
    visible: !checking
    width: 1180; height: 760; minimumWidth: 860; minimumHeight: 580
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
    property string applied: ""         // réglages du moteur en service
    property var liveSplit: null

    // Serveur distant facultatif (page Avancé).
    property bool remote: false
    property string remoteAddress: ""
    property string remoteToken: ""
    readonly property string address: remote ? remoteAddress : "http://127.0.0.1:8787"
    readonly property string token: remote ? remoteToken : ""

    // Réglages retenus. Réflexion : 0 sans, 1 courte, 2 libre. Réponses : 0 précises, 1 normales, 2 créatives.
    property int thinking: Number(bridge.setting("Chat/reflexion", "2"))
    property int style: Number(bridge.setting("Chat/style", "1"))
    property bool panel: bridge.setting("Chat/panneau", "1") === "1"
    property var contexts: JSON.parse(bridge.setting("Chat/contextes", "{}"))
    property bool compacting: bridge.setting("Chat/compactage", "1") === "1"
    property bool autoMemory: bridge.setting("Memory/automatic", "0") === "1"
    property int memoryBudget: Number(bridge.setting("Memory/budget", "256"))
    property bool yumeBusy: false
    readonly property bool chatBusy: chat.answering
    Binding {
        target: bridge; property: "browserState"
        value: ({
            ready: win.ready && win.serving && !win.remote && !win.afterStop,
            context: win.context, profile: win.active,
            model: win.current ? win.nameOf(win.current.model) : "",
            busy: win.busy || win.chatBusy || win.yumeBusy || !!win.afterStop || (win.serving && !win.ready),
            models: win.models.filter(m => m.available && win.profileFor(m.path, win.contextOf(m.path)))
                .map(m => ({id:win.profileFor(m.path,win.contextOf(m.path)).id,label:win.displayName(m)})),
            reasoning: ["none","low","auto"][win.thinking],
            temperature: [0.2,0.7,1.1][win.style]
        })
    }
    function showMemories(ids) { page = 4; memories.showUsed(ids) }
    onCompactingChanged: bridge.setSetting("Chat/compactage", compacting ? "1" : "0")
    // Réglages du moteur changés à la main, par modèle ; absents : valeurs d'origine.
    property var engines: JSON.parse(bridge.setting("Chat/moteur", "{}"))
    function engineOf(path) { return engines[path] || {} }
    function setEngine(path, key, value) {
        const all = Object.assign({}, engines), own = Object.assign({}, all[path])
        if (value === undefined) delete own[key]
        else own[key] = value
        all[path] = own
        engines = all
        bridge.setSetting("Chat/moteur", JSON.stringify(all))
    }
    function resetEngine(path, keys) { for (const k of keys || Object.keys(engineOf(path))) setEngine(path, k, undefined) }
    function modelOf(path) { return models.find(m => m.path === path) || null }
    // Arguments de serve : seulement ce que le modèle et son réglage permettent.
    function engineArgs(p) {
        const e = engineOf(p.model), w = p.winner.parameters, m = modelOf(p.model), out = []
        const card = w.device !== "cpu"
        const add = (flag, v) => { if (v !== undefined) out.push(flag, String(v)) }
        add("--batch", e.batch); add("--ubatch", e.ubatch); add("--threads", e.threads)
        add("--batch-threads", e.batchThreads); add("--load-mode", e.loadMode); add("--op-offload", e.opOffload); add("--affinity", e.affinity)
        add("--prompt-cache", e.promptCache)
        if (e.flash !== "off") add("--kv-type", e.kvType)
        if (e.draft === "ngram" || e.draft === "none") add("--draft", e.draft)
        else if (e.draft !== undefined && m && m.mtp) { add("--draft", "mtp"); add("--draft-tokens", e.draft) }
        if (!card) return out
        add("--kv-place", e.kvPlace); add("--flash", e.flash)
        add("--gpu-layers", e.layers); add("--cpu-experts", e.experts)
        if ((e.layers ?? w.gpu_layers) > 0 && (e.experts ?? w.cpu_expert_prefix ?? 0) > 0) add("--expert-cache", e.expertCache)
        else if (w.advanced?.expert_cache) add("--expert-cache", 0)
        return out
    }
    onThinkingChanged: bridge.setSetting("Chat/reflexion", String(thinking))
    onStyleChanged: bridge.setSetting("Chat/style", String(style))
    onPanelChanged: bridge.setSetting("Chat/panneau", panel ? "1" : "0")

    property int page: 1
    // Dernier réglage lancé, et ses mesures.
    property string tuned: ""
    property int tunedContext: 0
    property string trying: ""
    property var trials: []
    property var tuneAudit: ({})
    property var tuneReport: ({})
    function describe(p) {
        const a = p.advanced || {}, bits = []
        bits.push(p.gpu_layers <= 0 ? "CPU" : p.device + " · " + p.gpu_layers + " couches")
        bits.push(p.threads + " threads")
        if (p.cpu_expert_prefix > 0) bits.push(p.cpu_expert_prefix + " experts CPU (couches)")
        if (p.kv === "f16_cpu") bits.push("KV en RAM")
        if (p.flash_attention === false) bits.push("sans Flash")
        if (a.draft) bits.push(a.draft.toUpperCase() + (a.draft_tokens ? " ×" + a.draft_tokens : ""))
        if (a.expert_cache) bits.push(a.expert_cache + " Mio cache experts")
        if (a.kv_type) bits.push("KV " + a.kv_type)
        if (a.batch || a.ubatch) bits.push("lots " + (a.batch || 2048) + "/" + (a.ubatch || 512))
        if (a.batch_threads) bits.push(a.batch_threads + " threads batch")
        if (a.load_mode) bits.push("chargement " + a.load_mode)
        if (a.no_op_offload) bits.push("opérations CPU")
        if (a.cpu_mask) bits.push("affinité physique")
        return bits.join(" · ")
    }
    // Une ligne par répartition : moyenne des mesures courtes et de la plus longue.
    function ranking() {
        const all = {}, low = Math.min(...trials.map(t => t.prompt)), high = Math.max(...trials.map(t => t.prompt))
        for (const t of trials) {
            const r = all[t.label] || (all[t.label] = { label: t.label, a: [], b: [] })
            if (t.prompt === low) r.a.push(t.tps)
            else if (t.prompt === high && high > 8000) r.b.push(t.tps)
        }
        const mean = l => l.length ? l.reduce((x, y) => x + y, 0) / l.length : 0
        return Object.values(all).map(r => ({ label: r.label, short: mean(r.a), long: mean(r.b) })).filter(r => r.short > 0)
            .sort((x, y) => (y.long > 0) - (x.long > 0) || y.short - x.short)
    }
    property string tuning: ""          // modèle dont le réglage est demandé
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
        if (chat.paused && serving) { error = "L’analyse est suspendue. Reprenez-la ou annulez-la avant de changer de moteur."; return }
        if (bridge.browserBusy) { error = "Une réponse web est en cours."; return }
        if (!serving) return action()
        afterStop = action
        ready = false      // ne plus rien envoyer au modèle qui s'arrête
        bridge.host(false, 0, 0, 0)
    }
    function refresh() { run("models", ["models", "list"]) }
    function optimize(path, context, deep) {
        if (bridge.browserBusy) return
        if (chat.paused) { error = "Reprenez ou annulez l’analyse suspendue avant de lancer un réglage."; return }
        if (bridge.shiko.busy || bridge.shiko.state === "loading") {
            error = "Attendez la fin de l’opération Shikō avant de mesurer le moteur."
            return
        }
        tuned = path; tunedContext = context; trials = []; trying = ""; tuneAudit = {}; tuneReport = {}; page = 3
        whenStopped(() => run("optimize", ["optimize", "--progress", "--model", path, "--context", String(context),
            "--depth", deep ? "deep" : "quick", "--budget-seconds", "7200"], path))
    }
    function download(id) { run("download", ["models", "download", id, "--progress"], id) }
    function downloadUrl(url) { run("downloadUrl", ["models", "download-url", url, "--progress"]) }
    function askTune(path) { tuning = path }
    // Contexte choisi pour un modèle, sinon celui de son dernier réglage.
    function contextOf(path) { const p = profileOf(path); return contexts[path] || (p ? p.context : Math.min(16384, mostContext(path))) }
    function mostContext(path) { const m = models.find(m => m.path === path); return m && m.context_length ? m.context_length : 16384 }
    function chooseContext(path, n) {
        const next = Object.assign({}, contexts)
        next[path] = n
        contexts = next
        bridge.setSetting("Chat/contextes", JSON.stringify(next))
    }
    // Réglage qui couvre ce contexte, au plus juste.
    function profileFor(path, n) { return profiles.filter(p => p.model === path && p.context >= n).sort((a, b) => a.context - b.context || b.id - a.id)[0] || null }
    function start(path, keepPage) {
        if (bridge.browserBusy) return
        if (bridge.shiko.state === "loading") {
            error = "Attendez la fin du chargement de Shikō."
            return
        }
        const n = contextOf(path), p = profileFor(path, n)
        if (!keepPage) page = 1
        if (!p) { askTune(path); return }
        remote = false
        const engine = engineArgs(p), mark = engine.join(" ")
        if (serving && active === p.id && context === n && applied === mark) return
        whenStopped(() => { error = ""; serverLog = ""; active = p.id; applied = mark; bridge.host(true, 8787, p.id, n, engine) })
    }
    // Profil le plus récent d'un modèle.
    function profileOf(path) { return profiles.find(p => p.model === path) || null }
    function place(p) {
        const g = p.winner.parameters
        return g.gpu_layers <= 0 ? "Processeur" : g.cpu_expert_prefix > 0 || p.winner.partial ? "Carte et mémoire" : "Carte graphique"
    }
    readonly property var current: profiles.find(p => p.id === active) || null
    function nameOf(path) {
        const m = models.find(m => m.path === path)
        return m ? displayName(m) : path.split("/").pop()
    }
    function entryOf(path) { return catalogue.models.find(c => path.endsWith("/" + c.variant + "/" + path.split("/").pop())) || null }
    function publisherOf(path) { const e = entryOf(path); return e ? e.publisher : "" }
    function displayName(m) {
        const known = entryOf(m.path)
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
        running: (win.serving || (win.remote && win.page === 1)) && !win.ready && !win.afterStop
        onTriggered: bridge.request(win.address, win.token, "/api/status")
    }
    onRemoteChanged: ready = false
    onClosing: { chat.leave(); bridge.stopBrowser() }

    Connections {
        target: bridge
        function onBrowserHistoryChanged(id, deleted) {
            if (chat.current === id) {
                if (deleted) chat.clear()
                else chat.open(id,-1)
            }
            chat.refresh()
        }
        function onBrowserModelRequested(profile) {
            if (!profile) { win.whenStopped(() => {}); return }
            const p = win.profiles.find(p => p.id === profile)
            if (p) win.start(p.model, true)
        }
        function onProgress(data) {
            const v = JSON.parse(data)
            if (v.stage === "download") {
                win.progress = v.bytes > 0 ? v.received / v.bytes : -1
                win.step = v.bytes > 0 ? win.size(v.received) + " sur " + win.size(v.bytes) : win.size(v.received) + " reçus"
            }
            else if (v.stage === "verify") { win.progress = -1; win.step = "Vérification du fichier…" }
            else if (v.stage === "capabilities") { win.tuneAudit = v }
            else if (v.stage === "result") {
                if (v.decode_tps) win.trials = win.trials.concat([{ label: win.describe(v.parameters), prompt: v.prompt, tps: v.decode_tps }])
            } else {
                win.trying = win.describe(v.parameters)
                const what = ({ screen: "Recherche", warmup: "Préparation", measurement: "Mesure", validation: "Vérification" })[v.stage] || "Mesure"
                win.step = what + " · essai " + v.trial + " sur " + v.expected + " environ"
                win.progress = Math.max(win.progress, Math.min(0.98, (v.trial - 1) / v.expected))
            }
        }
        function onResult(action, ok, data) {
            const about = win.target
            win.task = ""; win.target = ""
            if (!ok) {
                win.error = data.includes("annulation") ? "" : data || "Opération interrompue."
                if (action === "optimize") win.page = 0
                if (action === "optimize" || action === "download" || action === "downloadUrl") win.refresh()
                return
            }
            let v
            try { v = JSON.parse(data) } catch (e) { win.error = "Réponse du moteur illisible."; return }
            if (action === "status") { win.active = v.active || 0; win.page = win.active ? 1 : 0; win.refresh() }
            else if (action === "models") { win.models = v; win.run("profiles", ["profiles", "list"]) }
            else if (action === "profiles") { win.profiles = v; win.run("catalog", ["models", "catalog"]) }
            else if (action === "catalog") win.catalogue = v
            else if (action === "details") { win.details = v; win.page = 2 }
            else {
                // La nouvelle répartition remplace celle choisie à la main.
                if (action === "optimize") {
                    win.tuneReport = v
                    win.resetEngine(about, ["layers","experts","threads","kvPlace","expertCache","draft","flash","kvType","batch","ubatch","batchThreads","loadMode","opOffload","affinity"])
                }
                if (action === "optimize" && (win.active === 0 || !win.current || win.current.model === about)) win.active = v.id
                win.refresh()
            }
        }
        function onHosting(running, error) {
            const loading = win.serving && !win.ready && !win.afterStop
            win.serving = running
            win.ready = false; win.liveSplit = null
            if (running) return
            if (error) win.error = loading && win.applied ? "Le modèle n'a pas démarré avec ces réglages du moteur. Allégez-les ou revenez aux valeurs d'origine. (" + error + ")" : error
            const next = win.afterStop
            win.afterStop = null
            if (next) next()
        }
        function onServerLog(info) { win.serverLog = info }
        function onReply(endpoint, ok, data) {
            if (endpoint !== "/api/status" || !ok || win.afterStop) return
            try { const v = JSON.parse(data); win.ready = v.ready; win.context = v.context; win.liveSplit = v.split || null } catch (e) { }
        }
    }

    // Barre latérale : discussions, puis pages.
    Rectangle {
        id: side
        width: 244; anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
        color: S.Theme.sidebar
        Rectangle { anchors { right: parent.right; top: parent.top; bottom: parent.bottom } width: 1; color: S.Theme.sideEdge }
        ColumnLayout {
            anchors { fill: parent; margins: 12 }
            spacing: 10
            S.Button { Layout.fillWidth: true; text: "Nouvelle discussion"; primary: true; onClicked: { search.text = ""; win.page = 1; chat.clear() } }
            S.Button { Layout.fillWidth: true; text: "Discussion temporaire"; onClicked: { search.text = ""; win.page = 1; chat.clear(true) } }
            S.TextField {
                id: search
                Layout.fillWidth: true; placeholder: "Rechercher"
                onTextChanged: { chat.search = text; chat.refresh() }
                Keys.onEscapePressed: text = ""
            }
            S.SidebarHeading { text: "Discussions"; Layout.preferredHeight: 22 }
            S.Caption { visible: !chat.saved.length; Layout.leftMargin: 10; text: search.text ? "Aucun résultat" : "Aucune discussion" }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true
                clip: true; spacing: 2; model: chat.saved
                QQ.ScrollBar.vertical: QQ.ScrollBar { }
                delegate: Rectangle {
                    id: entry
                    required property var modelData
                    readonly property bool chosen: win.page === 1 && modelData.id === chat.current
                    width: ListView.view.width; height: lines.implicitHeight + 16
                    radius: S.Theme.radiusControl
                    color: chosen ? S.Theme.selection : over.hovered ? S.Theme.hover : "transparent"
                    Accessible.role: Accessible.ListItem
                    Accessible.name: modelData.title
                    HoverHandler { id: over }
                    // Les 38 derniers points sont réservés à la corbeille.
                    TapHandler { onTapped: p => { if (p.position.x < entry.width - 38) { win.page = 1; chat.open(entry.modelData.id, entry.modelData.match) } } }
                    Column {
                        id: lines
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 10; rightMargin: over.hovered ? 38 : 10 }
                        spacing: 2
                        S.Label { width: parent.width; text: entry.modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight }
                        S.Caption { visible: text !== ""; width: parent.width; text: entry.modelData.snippet; textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 2 }
                        S.Caption { width: parent.width; text: chat.when(entry.modelData.updated) + (entry.modelData.model ? " · " + entry.modelData.model : ""); textFormat: Text.PlainText }
                    }
                    S.IconButton {
                        visible: over.hovered
                        anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                        icon: "trash"; Accessible.name: "Supprimer"
                        onClicked: chat.removing = entry.modelData.id
                    }
                }
            }
            Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: S.Theme.line }
            Column {
                Layout.fillWidth: true; spacing: 2
                S.SidebarItem { visible: win.task === "optimize"; icon: "sliders"; label: "Réglage en cours · " + Math.round(Math.max(0, win.progress) * 100) + " %"; selected: win.page === 3; onClicked: win.page = 3 }
                S.SidebarItem { icon: "grid"; label: "Modèles"; selected: win.page === 0; onClicked: win.page = 0 }
                S.SidebarItem { icon: "grid"; label: "Mémoire"; selected: win.page === 4; onClicked: { win.page = 4; memories.reload() } }
                S.SidebarItem { icon: "tool"; label: "Avancé"; selected: win.page === 2; onClicked: win.page = 2 }
            }
        }
    }
    ColumnLayout {
        anchors { left: side.right; right: parent.right; top: parent.top; bottom: parent.bottom; margins: 20 }
        spacing: 14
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
            TunePage { app: win }
            MemoryPage { id: memories; app: win }
        }
    }

    QQ.Dialog {
        id: tune
        parent: QQ.Overlay.overlay
        anchors.centerIn: parent
        width: 420; modal: true; padding: 20
        visible: win.tuning !== ""
        onClosed: win.tuning = ""
        background: Rectangle { color: S.Theme.menu; radius: S.Theme.radiusWindow; border.color: S.Theme.menuBorder }
        QQ.Overlay.modal: Rectangle { color: S.Theme.scrim }
        contentItem: ColumnLayout {
            spacing: 10
            S.Title { Layout.fillWidth: true; text: win.tuning ? "Régler " + win.nameOf(win.tuning) : ""; textFormat: Text.PlainText }
            S.Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone; text: "Cherche le partage le plus rapide entre la carte graphique et le processeur." }
            S.Label { Layout.topMargin: 6; text: "Contexte"; font.weight: Font.DemiBold }
            ContextPicker {
                Layout.fillWidth: true
                value: win.tuning ? win.contextOf(win.tuning) : 0; most: win.tuning ? win.mostContext(win.tuning) : 4096
                onPicked: n => win.chooseContext(win.tuning, n)
            }
            S.Caption { Layout.fillWidth: true; wrapMode: Text.Wrap; elide: Text.ElideNone; text: "Un contexte plus long retient davantage, mais prend de la place dans la carte graphique et peut ralentir." }
            S.Label { Layout.topMargin: 6; text: "Recherche"; font.weight: Font.DemiBold }
            S.Segmented { id: depth; options: ["Rapide", "Approfondie"]; segmentWidth: 120; name: "Recherche" }
            RowLayout {
                Layout.alignment: Qt.AlignRight; Layout.topMargin: 8
                S.Button { text: "Annuler"; onClicked: tune.close() }
                S.Button {
                    text: "Lancer"; primary: true; enabled: !win.busy
                    onClicked: { const path = win.tuning, n = Math.min(win.contextOf(path), win.mostContext(path)); tune.close(); win.optimize(path, n, depth.currentIndex === 1) }
                }
            }
        }
    }
}
