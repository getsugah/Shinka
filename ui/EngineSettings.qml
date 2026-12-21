// Réglages de llama.cpp pour ce modèle. Sans choix, la valeur d'origine ou celle du réglage est gardée.
import QtQuick
import QtQuick.Layouts
import Sora.UI as S

ColumnLayout {
    id: root
    required property var app
    required property var chat
    required property var profile
    required property var model
    readonly property string path: profile ? profile.model : ""
    readonly property var own: app.engineOf(path)
    readonly property var base: profile ? profile.winner.parameters : ({})
    readonly property var tuned: base.advanced || ({})
    readonly property bool card: !!base.device && base.device !== "cpu"
    readonly property int layers: model && model.layers ? model.layers : 0
    readonly property int placed: own.layers ?? base.gpu_layers ?? 0
    readonly property int outside: own.experts ?? base.cpu_expert_prefix ?? 0
    readonly property bool pending: !!profile && app.serving && app.engines !== undefined && app.engineArgs(profile).join(" ") !== app.applied
    function set(key, value) { app.setEngine(path, key, value) }
    function numbers(list) { return list.map(n => ({ text: String(n), value: n })) }
    function range(a, b) { const l = []; for (let i = a; i <= b; i++) l.push(i); return numbers(l) }
    function memory(list) { return list.map(n => ({ text: n ? n + " Go" : "Sans", value: n * 1024 })) }
    property bool open: bridge.setting("Chat/moteurOuvert", "1") === "1"
    spacing: 8

    RowLayout {
        Layout.fillWidth: true; Layout.topMargin: 10
        S.Label { text: "Moteur"; font.weight: Font.DemiBold }
        Item { Layout.fillWidth: true }
        S.Caption { text: root.open ? "Masquer" : "Afficher" }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: { root.open = !root.open; bridge.setSetting("Chat/moteurOuvert", root.open ? "1" : "0") } }
    }
    ColumnLayout {
        visible: root.open
        Layout.fillWidth: true; spacing: 6
        Choice {
            label: "MTP / spéculation"
            origin: root.tuned.draft === "mtp" ? "MTP · " + (root.tuned.draft_tokens || 3) + " tokens" : root.tuned.draft === "ngram" ? "D’après le texte" : "Sans"
            value: root.own.draft
            enabled: !!root.model
            note: root.model && root.model.mtp ? "Le modèle propose plusieurs tokens d'avance, puis les vérifie. Même réponse, souvent plus vite."
                                               : "Ce modèle ne contient pas de MTP : seule l'anticipation d'après le texte est possible."
            options: (root.model && root.model.mtp ? [1, 2, 3, 4, 5, 6, 8].map(n => ({ text: "MTP · " + n + (n > 1 ? " tokens" : " token"), value: n })) : [])
                .concat([{ text: "D’après le texte", value: "ngram" }, { text: "Sans", value: "none" }])
            onPicked: v => root.set("draft", v)
        }
        Choice {
            label: "Cache KV"; origin: root.tuned.kv_type || "f16"; value: root.own.kvType
            enabled: root.own.flash !== "off"
            note: "Format de la mémoire du contexte. Plus petit : plus de place libre, un peu moins de précision."
            options: ["f16", "q8_0", "q4_0"].map(t => ({ text: t, value: t }))
            onPicked: v => root.set("kvType", v)
        }
        Choice {
            visible: root.card
            label: "Emplacement du cache"; value: root.own.kvPlace
            origin: root.base.kv === "f16_cpu" ? "Mémoire" : "Carte"
            note: "En mémoire, la carte a plus de place, mais le calcul est plus lent."
            options: [{ text: "Carte", value: "card" }, { text: "Mémoire", value: "memory" }]
            onPicked: v => root.set("kvPlace", v)
        }
        Choice {
            label: "Batch"; origin: String(root.tuned.batch || 2048); value: root.own.batch
            note: "Tokens lus par lot. Agit sur la lecture des longs messages, pas sur la vitesse d'écriture."
            options: root.numbers([512, 1024, 2048, 4096, 8192])
            onPicked: v => root.set("batch", v)
        }
        Choice {
            label: "UBatch"; origin: String(root.tuned.ubatch || 512); value: root.own.ubatch
            note: "Tokens calculés à la fois. Plus grand : lecture plus rapide, mais plus de place prise sur la carte."
            options: root.numbers([128, 256, 512, 1024, 2048, 4096])
            onPicked: v => root.set("ubatch", v)
        }
        Choice {
            label: "Cache des discussions"; origin: "8 Go"; value: root.own.promptCache
            note: "Mémoire gardée au plus pour reprendre une discussion sans la relire."
            options: root.memory([0, 1, 2, 4, 8, 16])
            onPicked: v => root.set("promptCache", v)
        }
        Choice {
            visible: root.card && root.layers > 0
            label: "Couches sur la carte"; origin: String(root.base.gpu_layers ?? 0); value: root.own.layers
            note: "Trop de couches : la carte déborde et tout ralentit."
            options: root.range(0, root.layers + 1)
            onPicked: v => root.set("layers", v)
        }
        Choice {
            visible: root.card && !!root.model && root.model.experts > 0
            label: "Experts en mémoire"; origin: String(root.base.cpu_expert_prefix ?? 0); value: root.own.experts
            note: "Nombre de couches dont les experts restent en mémoire. Moins : plus rapide, mais plus de place prise sur la carte."
            options: root.range(0, root.layers)
            onPicked: v => root.set("experts", v)
        }
        Choice {
            visible: root.card && !!root.model && root.model.experts > 0
            enabled: root.placed > 0 && root.outside > 0
            label: "Cache d'experts"; origin: root.tuned.expert_cache ? root.tuned.expert_cache + " Mio" : "Sans"; value: root.own.expertCache
            note: "Place réservée sur la carte pour les experts en mémoire les plus utilisés."
            options: [{text:"Sans",value:0},{text:"128 Mio",value:128},{text:"256 Mio",value:256},{text:"512 Mio",value:512}].concat(root.memory([1, 2, 3, 4, 6, 8]))
            onPicked: v => root.set("expertCache", v)
        }
        Choice {
            label: "Threads"; origin: String(root.base.threads ?? ""); value: root.own.threads
            note: "Cœurs du processeur utilisés par le modèle."
            options: root.range(1, bridge.threads())
            onPicked: v => root.set("threads", v)
        }
        Choice {
            visible: !!root.tuned.strict
            label: "Threads batch"; origin: String(root.tuned.batch_threads || "Automatique"); value: root.own.batchThreads
            options: root.range(1, bridge.threads())
            onPicked: v => root.set("batchThreads", v)
        }
        Choice {
            visible: !!root.tuned.strict
            label: "Chargement"; origin: root.tuned.load_mode || "auto"; value: root.own.loadMode
            options: ["auto","none","mmap","mlock"].map(t => ({text:t,value:t}))
            onPicked: v => root.set("loadMode", v)
        }
        Choice {
            visible: !!root.tuned.cpu_mask
            label: "Affinité CPU"; origin: "Cœurs physiques du profil"; value: root.own.affinity
            options: [{text:"Topologie système",value:"auto"}]
            onPicked: v => root.set("affinity", v)
        }
        Choice {
            visible: root.card && !!root.tuned.strict
            label: "Offload des opérations"; origin: root.tuned.no_op_offload ? "Désactivé" : "Auto"; value: root.own.opOffload
            options: [{text:"Auto",value:"auto"},{text:"Désactivé",value:"off"}]
            onPicked: v => root.set("opOffload", v)
        }
        Choice {
            visible: root.card
            label: "Flash Attention"; origin: root.base.flash_attention === false ? "Sans" : "Auto"; value: root.own.flash
            note: "Calcul plus économe. À couper seulement si la carte plante."
            options: [{ text: "Auto", value: "auto" }, { text: "Sans", value: "off" }]
            onPicked: v => root.set("flash", v)
        }
        S.Button {
            visible: root.pending
            Layout.fillWidth: true; Layout.topMargin: 4; primary: true
            text: "Appliquer"; enabled: !root.app.busy && !root.chat.answering
            onClicked: root.app.start(root.path)
        }
        S.Button {
            visible: Object.keys(root.own).length > 0
            Layout.fillWidth: true
            text: "Valeurs d'origine"
            onClicked: root.app.resetEngine(root.path)
        }
    }
}
