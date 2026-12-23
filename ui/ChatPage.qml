// Discussion ouverte et ses réglages. La liste des discussions est dans la barre latérale.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import QtQuick.Dialogs
import Sora.UI as S
import "ToolBudget.js" as Budget

RowLayout {
    id: root
    // Largeur commune aux messages et à la saisie.
    readonly property int column: 860
    required property var app
    spacing: 16
    property string removing: ""
    property string link: ""
    readonly property string modelName: app.remote ? app.remoteAddress : app.current ? app.nameOf(app.current.model) : "Aucun modèle"

    ChatSession {
        id: session
        app: root.app
        onFocusRequested: input.forceActiveFocus()
        onClearDraft: input.clear()
        onRestoreDraft: text => input.text = text
        onFollowRequested: follow => view.follow = follow
        onLocateRequested: index => Qt.callLater(() => {
            view.forceLayout()
            view.positionViewAtIndex(index, ListView.Center)
        })
    }

    property alias access: session.access
    property alias allowance: session.allowance
    property alias answering: session.answering
    property alias call: session.call
    property alias checkpoint: session.checkpoint
    property alias compactable: session.compactable
    property alias compacting: session.compacting
    property alias current: session.current
    property alias folder: session.folder
    property alias found: session.found
    property alias interrupted: session.interrupted
    property alias investigation: session.investigation
    property alias levels: session.levels
    property alias mayExtend: session.mayExtend
    property alias notice: session.notice
    property alias paused: session.paused
    property alias personal: session.personal
    property alias queue: session.queue
    property alias reading: session.reading
    property alias refused: session.refused
    property alias request: session.request
    property alias saved: session.saved
    property alias search: session.search
    property alias speed: session.speed
    property alias steps: session.steps
    property alias suspensionReason: session.suspensionReason
    property alias talk: session.talk
    property alias temporary: session.temporary
    property alias tokens: session.tokens
    property alias toolBudget: session.toolBudget
    property alias usable: session.usable
    property alias used: session.used
    property alias wire: session.wire

    function clear(ephemeral) { return session.clear(ephemeral) }
    function compact(next) { return session.compact(next) }
    function concludeInvestigation() { return session.concludeInvestigation() }
    function decide(yes) { return session.decide(yes) }
    function extendInvestigation() { return session.extendInvestigation() }
    function leave() { return session.leave() }
    function open(id, match) { return session.open(id, match) }
    function refresh() { return session.refresh() }
    function save() { return session.save() }
    function setFolder(path, level) { return session.setFolder(path, level) }
    function setToolBudget(value) { return session.setToolBudget(value) }
    function stop() { return session.stop() }
    function submit(text, compactedNow) { return session.submit(text, compactedNow) }
    function send() { submit(input.text.trim()) }
    function when(ms) {
        const d = new Date(ms), now = new Date()
        const days = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()) - new Date(d.getFullYear(), d.getMonth(), d.getDate())) / 86400000)
        const fr = Qt.locale("fr_FR")
        return days === 0 ? d.toLocaleString(fr, "HH:mm") : days === 1 ? "Hier" : d.toLocaleString(fr, d.getFullYear() === now.getFullYear() ? "d MMM" : "d MMM yyyy")
    }

    ColumnLayout {
        Layout.fillWidth: true; Layout.fillHeight: true
        spacing: 12
    // Modèle utilisé, contexte occupé, réglages.
    RowLayout {
        Layout.fillWidth: true; spacing: 10
        Rectangle {
            id: model
            implicitWidth: named.implicitWidth + 20; implicitHeight: 44; radius: S.Theme.radiusControl
            color: onModel.hovered && !root.app.remote ? S.Theme.hover : "transparent"
            HoverHandler { id: onModel }
            TapHandler { enabled: !root.app.remote; onTapped: choices.open() }
            Accessible.role: Accessible.Button; Accessible.name: "Changer de modèle"
            RowLayout {
                id: named
                anchors.centerIn: parent; spacing: 10
                Monogram { visible: !!root.app.current && !root.app.remote; implicitWidth: 32; implicitHeight: 32; name: root.modelName; publisher: root.app.current ? root.app.publisherOf(root.app.current.model) : "" }
                Column {
                    Row {
                        spacing: 6
                        S.Label { text: root.modelName; textFormat: Text.PlainText; font.weight: Font.DemiBold }
                        S.Glyph { visible: !root.app.remote; width: 10; height: 10; rotation: 180; kind: "up"; anchors.verticalCenter: parent.verticalCenter }
                    }
                    Row {
                        spacing: 6
                        Rectangle { width: 7; height: 7; radius: 3.5; anchors.verticalCenter: parent.verticalCenter; color: root.usable ? S.Theme.success : root.app.serving || root.app.remote ? S.Theme.warning : S.Theme.textDisabled }
                        S.Caption { text: root.usable ? "Prêt · contexte " + Math.round(root.app.context / 1024) + "k" : root.app.serving || root.app.remote ? "Chargement…" : root.app.current ? "Arrêté" : "À choisir" }
                    }
                }
            }
            Pop {
                id: choices
                y: parent.height + 4
                entries: root.app.models.filter(m => m.available && root.app.profileOf(m.path)).map(m => ({ icon: "play", label: root.app.displayName(m), selected: !!root.app.current && root.app.current.model === m.path, action: () => { root.stop(); root.app.start(m.path) } }))
                    .concat([{ icon: "grid", label: "Tous les modèles", action: () => root.app.page = 0 }])
            }
        }
        Item { Layout.fillWidth: true }
        S.Caption { visible: root.temporary || root.personal; text: root.temporary ? "Discussion temporaire" : "Mémoire locale · outils désactivés" }
        Column {
            visible: root.used > 0 && root.app.context > 0
            spacing: 4
            S.Caption { text: "Contexte " + (root.used / 1024).toLocaleString(Qt.locale("fr_FR"), "f", 1) + " sur " + Math.round(root.app.context / 1024) + "k" }
            Rectangle {
                width: 130; height: 4; radius: 2; color: S.Theme.track
                Rectangle { width: parent.width * Math.min(1, root.used / Math.max(1, root.app.context)); height: 4; radius: 2; color: root.used > root.app.context * 0.85 ? S.Theme.warning : S.Theme.accent }
            }
        }
        S.Button { visible: root.app.serving; text: "Arrêter"; onClicked: { root.stop(); bridge.host(false, 0, 0, 0) } }
        S.IconButton { icon: "sliders"; name: root.app.panel ? "Masquer les réglages" : "Réglages"; onClicked: root.app.panel = !root.app.panel }
    }
    ColumnLayout {
        visible: !talk.count
        Layout.fillWidth: true; Layout.fillHeight: true
        Item { Layout.fillWidth: true; Layout.fillHeight: true }
        Monogram { Layout.alignment: Qt.AlignHCenter; visible: !!root.app.current && !root.app.remote; implicitWidth: 72; implicitHeight: 72; name: root.modelName; publisher: root.app.current ? root.app.publisherOf(root.app.current.model) : "" }
        S.PageTitle { Layout.alignment: Qt.AlignHCenter; Layout.topMargin: 8; text: root.modelName; textFormat: Text.PlainText }
        S.Caption {
            Layout.alignment: Qt.AlignHCenter; Layout.bottomMargin: 10
            visible: !!root.app.current && !root.app.remote
            text: !root.app.current ? "" : Math.round(root.app.current.winner.short_decode_tps) + " tokens/s · " + root.app.place(root.app.current) + " · contexte " + root.app.contextOf(root.app.current.model) / 1024 + "k"
        }
        S.Caption { Layout.alignment: Qt.AlignHCenter; visible: !root.usable && (root.app.serving || root.app.remote); text: "Chargement du modèle…" }
        S.Button {
            Layout.alignment: Qt.AlignHCenter
            visible: !root.app.serving && !root.app.remote
            primary: true; enabled: !root.app.busy
            text: root.app.current ? "Démarrer" : "Choisir un modèle"
            onClicked: if (root.app.current) root.app.start(root.app.current.model); else root.app.page = 0
        }
        Item { Layout.fillHeight: true }
    }
    ListView {
        id: view
        property bool follow: true
        visible: talk.count > 0
        Layout.fillWidth: true; Layout.fillHeight: true
        clip: true; spacing: 12; model: talk
        cacheBuffer: 4000
        QQ.ScrollBar.vertical: QQ.ScrollBar { }
        onMovementEnded: follow = atYEnd
        onContentHeightChanged: if (follow) Qt.callLater(positionViewAtEnd)
        // Le texte s'efface aux bords au lieu d'être tranché.
        component Fade: Rectangle {
            property bool upper: false
            property bool shown: true
            parent: view; z: 2
            width: view.width - 10; height: 28
            y: upper ? 0 : view.height - height
            opacity: shown ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: S.Theme.durationFast } }
            readonly property color clear: Qt.rgba(S.Theme.window.r, S.Theme.window.g, S.Theme.window.b, 0)
            gradient: Gradient {
                GradientStop { position: 0; color: upper ? S.Theme.window : clear }
                GradientStop { position: 1; color: upper ? clear : S.Theme.window }
            }
        }
        Fade { upper: true; shown: !view.atYBeginning }
        Fade { shown: !view.atYEnd }
        delegate: Item {
            id: line
            required property int index
            required property string role
            required property string text
            required property string thought
            required property string extra
            readonly property var about: role === "action" && extra ? JSON.parse(extra) : ({})
            readonly property bool mine: role === "user"
            readonly property bool writing: root.answering && !root.paused && !root.call && role === "assistant" && index === talk.count - 1
            // ListView impose x : la colonne est centrée par une marge.
            width: ListView.view.width
            readonly property real room: Math.min(root.column, width)
            readonly property real margin: (width - room) / 2
            readonly property var stats: role === "assistant" && extra ? JSON.parse(extra) : ({})
            implicitHeight: role === "action" ? did.implicitHeight : role === "summary" ? digest.implicitHeight : bubble.height
            // Ce que le modèle a fait : fichier, recherche ou page.
            RowLayout {
                id: did
                visible: line.role === "action"
                x: line.margin; width: line.room
                S.Caption {
                    Layout.fillWidth: true; Layout.leftMargin: 16
                    text: line.text; textFormat: Text.PlainText
                    color: line.about.url && onUrl.hovered ? S.Theme.accent : S.Theme.textSecondary
                    HoverHandler { id: onUrl; cursorShape: line.about.url ? Qt.PointingHandCursor : Qt.ArrowCursor; onHoveredChanged: root.link = hovered && line.about.url ? line.about.url : "" }
                    TapHandler { enabled: !!line.about.url; onTapped: bridge.openLink(line.about.url) }
                }
                S.Button {
                    visible: !!line.about.ids
                    text: "Consulter"; onClicked: root.app.showMemories(line.about.ids)
                }
                S.Button {
                    visible: !!line.about.sum; enabled: !root.answering
                    text: "Annuler"; Accessible.name: "Annuler la modification"
                    onClicked: {
                        const error = bridge.undoWrite(line.extra)
                        if (error) { root.notice = error; return }
                        root.notice = ""
                        talk.setProperty(line.index, "text", line.text + " (annulée)")
                        talk.setProperty(line.index, "extra", JSON.stringify({ file: true }))
                        root.save()
                    }
                }
            }
            // Début de la discussion compacté : le modèle ne relit que ce résumé.
            ColumnLayout {
                id: digest
                property bool open: false
                visible: line.role === "summary"
                x: line.margin; width: line.room; spacing: 8
                RowLayout {
                    Layout.fillWidth: true; spacing: 10
                    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: S.Theme.line }
                    S.Caption {
                        readonly property bool busy: root.compacting && line.index === talk.count - 1
                        text: busy ? "Compactage…" : digest.open ? "Masquer le résumé" : "Discussion compactée · Voir le résumé"
                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        TapHandler { onTapped: digest.open = !digest.open }
                    }
                    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: S.Theme.line }
                }
                S.Caption {
                    visible: digest.open
                    Layout.fillWidth: true; Layout.leftMargin: 16; Layout.rightMargin: 16
                    text: line.text; textFormat: Text.PlainText; wrapMode: Text.Wrap; elide: Text.ElideNone
                }
            }
            Rectangle {
                id: bubble
                visible: line.role !== "action" && line.role !== "summary"
                x: line.mine ? line.margin + line.room - width : line.margin
                width: line.mine ? Math.min(line.room * 0.75, Math.ceil(body.implicitWidth) + 34) : line.room
                height: column.implicitHeight + (line.mine ? 20 : 4)
                radius: S.Theme.radiusCard
                color: line.mine ? S.Theme.selection : "transparent"
                border.width: line.index === root.found ? 2 : 0; border.color: S.Theme.accent
                ColumnLayout {
                    id: column
                    anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 16; rightMargin: 16; topMargin: line.mine ? 10 : 0 }
                    spacing: 6
                    S.Caption {
                        id: thinking
                        property bool open: false
                        visible: line.thought !== "" || (line.writing && line.text === "")
                        text: line.writing && line.text === "" ? "Réflexion…" : open ? "Masquer la réflexion" : "Voir la réflexion"
                        TapHandler { onTapped: thinking.open = !thinking.open }
                    }
                    S.Caption { visible: thinking.open && line.thought !== ""; Layout.fillWidth: true; text: line.thought; textFormat: Text.PlainText; wrapMode: Text.Wrap; elide: Text.ElideNone }
                    TextEdit {
                        id: body
                        visible: line.text !== ""
                        Layout.fillWidth: true
                        readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap
                        textFormat: line.mine || line.writing ? TextEdit.PlainText : TextEdit.MarkdownText
                        text: line.text
                        readonly property bool rich: textFormat === TextEdit.MarkdownText
                        onRichChanged: if (rich) markdownLayout.restart()
                        Component.onCompleted: if (rich) markdownLayout.restart()
                        Timer {
                            id: markdownLayout
                            interval: 0
                            onTriggered: if (body.rich) bridge.airy(body.textDocument)
                        }
                        color: S.Theme.text; selectionColor: S.Theme.selection; selectedTextColor: S.Theme.selectionText
                        font.family: S.Theme.font; font.pixelSize: S.Theme.fontBody + 1
                        onLinkActivated: link => bridge.openLink(link)
                        onLinkHovered: link => root.link = link
                        TapHandler { acceptedButtons: Qt.RightButton; onTapped: (p, b) => textMenu.show(body, p.position.x, p.position.y, line.text) }
                    }
                    S.Caption {
                        readonly property bool live: line.writing && root.tokens > 1
                        visible: !line.mine && (live || (line.text !== "" && !!line.stats.tps))
                        text: live ? Math.round(root.speed) + " tokens/s · " + root.tokens + " tokens" : line.stats.tps ? Math.round(line.stats.tps) + " tokens/s · " + line.stats.tokens + " tokens" : ""
                        color: live ? S.Theme.accent : S.Theme.textSecondary
                    }
                }
            }
        }
    }
    // Discussion rouverte alors qu'aucun modèle ne tourne.
    RowLayout {
        visible: talk.count > 0 && !root.usable
        Layout.fillWidth: true; Layout.maximumWidth: root.column; Layout.alignment: Qt.AlignHCenter
        S.Caption { Layout.fillWidth: true; Layout.leftMargin: 16; text: root.app.serving || root.app.remote ? "Chargement du modèle…" : root.app.current ? root.app.nameOf(root.app.current.model) + " est arrêté" : "Aucun modèle réglé"; textFormat: Text.PlainText }
        S.Button {
            visible: !root.app.serving && !root.app.remote
            text: root.app.current ? "Démarrer" : "Choisir un modèle"; enabled: !root.app.busy
            onClicked: if (root.app.current) root.app.start(root.app.current.model); else root.app.page = 0
        }
    }
    S.Caption { visible: root.link !== ""; Layout.fillWidth: true; Layout.maximumWidth: root.column - 32; Layout.alignment: Qt.AlignHCenter; text: root.link; textFormat: Text.PlainText; elide: Text.ElideMiddle }
    S.Caption {
        visible: root.call !== null && !root.request; Layout.fillWidth: true; Layout.maximumWidth: root.column - 32; Layout.alignment: Qt.AlignHCenter
        text: root.call && root.call.function.name === "web_search" ? "Recherche sur Internet…" : root.call && root.call.function.name === "read_page" ? "Lecture d'une page…" : "Accès aux fichiers…"
    }
    // Accord demandé : la modification exacte, ou le texte exact de la recherche.
    Rectangle {
        visible: root.request !== null
        Layout.fillWidth: true; Layout.maximumWidth: root.column; Layout.alignment: Qt.AlignHCenter
        implicitHeight: asked.implicitHeight + 24
        radius: S.Theme.radiusCard; color: S.Theme.card; border.color: S.Theme.accent
        ColumnLayout {
            id: asked
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
            spacing: 10
            S.Label { Layout.fillWidth: true; text: root.request ? root.request.title + " ?" : ""; textFormat: Text.PlainText; elide: Text.ElideMiddle }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Math.min(220, diff.contentHeight + 12)
                radius: S.Theme.radiusControl; color: S.Theme.field; clip: true
                ListView {
                    id: diff
                    anchors.fill: parent; anchors.margins: 6
                    model: root.request ? root.request.diff : []
                    QQ.ScrollBar.vertical: QQ.ScrollBar { }
                    delegate: Text {
                        required property var modelData
                        width: ListView.view.width - 10
                        text: modelData.kind + " " + modelData.text
                        textFormat: Text.PlainText; wrapMode: Text.WrapAnywhere
                        font.family: "monospace"; font.pixelSize: S.Theme.fontSmall
                        color: modelData.kind === "+" ? S.Theme.success : modelData.kind === "-" ? S.Theme.danger : S.Theme.textSecondary
                    }
                }
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                S.Button { text: "Refuser"; onClicked: root.decide(false) }
                S.Button { text: "Autoriser"; primary: true; onClicked: root.decide(true) }
            }
        }
    }
    ColumnLayout {
        visible: !!root.investigation
        Layout.fillWidth: true; Layout.maximumWidth: root.column - 32; Layout.alignment: Qt.AlignHCenter
        S.Caption {
            Layout.fillWidth: true; wrapMode: Text.Wrap
            color: root.paused ? S.Theme.warning : S.Theme.textSecondary
            text: "Analyse " + root.investigation + " · " + root.steps + " / " + root.allowance + " étapes" +
                  (root.suspensionReason ? "\n" + root.suspensionReason : "")
        }
        Flow {
            visible: root.paused; Layout.fillWidth: true; Layout.preferredHeight: implicitHeight; spacing: 6
            S.Button { text: "Terminer l’analyse"; enabled: root.usable; onClicked: root.concludeInvestigation() }
            S.Button {
                visible: root.mayExtend
                text: "Autoriser " + Math.min(20, Budget.ceiling - root.allowance) + " étapes supplémentaires"
                primary: true; enabled: root.usable; onClicked: root.extendInvestigation()
            }
            S.Button { text: "Annuler"; onClicked: root.stop() }
        }
    }
    S.Caption { visible: root.notice !== ""; Layout.fillWidth: true; Layout.maximumWidth: root.column - 32; Layout.alignment: Qt.AlignHCenter; text: root.notice; textFormat: Text.PlainText; color: S.Theme.warning }
    TextMenu { id: textMenu }
    FolderDialog {
        id: picker
        title: "Dossier ouvert au modèle"
        onAccepted: { root.setFolder(bridge.localPath(selectedFolder), 1); if (talk.count) root.save() }
    }
    Rectangle {
        Layout.alignment: Qt.AlignHCenter; Layout.fillWidth: true; Layout.maximumWidth: root.column
        implicitHeight: Math.min(150, Math.max(44, input.implicitHeight)) + 44
        radius: 16; color: S.Theme.field
        border.color: input.activeFocus ? S.Theme.accent : S.Theme.border
        QQ.ScrollView {
            anchors { left: parent.left; right: parent.right; top: parent.top; bottom: tools.top; leftMargin: 4; rightMargin: 4 }
            QQ.TextArea {
                id: input
                placeholderText: "Message"
                placeholderTextColor: S.Theme.placeholder
                wrapMode: TextEdit.Wrap; textFormat: TextEdit.PlainText
                leftPadding: 12; rightPadding: 12; topPadding: 12; bottomPadding: 6
                color: S.Theme.text; selectionColor: S.Theme.selection
                font.family: S.Theme.font; font.pixelSize: S.Theme.fontBody + 1
                background: null
                TapHandler { acceptedButtons: Qt.RightButton; onTapped: (p, b) => textMenu.show(input, p.position.x, p.position.y, "") }
                Keys.onPressed: e => {
                    if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && !(e.modifiers & Qt.ShiftModifier)) { root.send(); e.accepted = true }
                }
            }
        }
        RowLayout {
            id: tools
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 8 }
            height: 30; spacing: 6
            Chip {
                id: folderChip
                visible: !root.app.remote
                icon: "folder"; active: root.folder !== ""; enabled: !root.answering
                text: root.folder ? root.folder.split("/").pop().slice(0, 24) + " · " + root.levels[root.access - 1] : "Dossier"
                onClicked: root.folder ? rights.open() : picker.open()
                Pop {
                    id: rights
                    y: -implicitHeight - 6
                    entries: root.levels.map((label, i) => ({ icon: ["search", "info", "brush"][i], label: label, selected: root.access === i + 1, action: () => { bridge.setAccess(i + 1); root.access = bridge.access(); if (talk.count) root.save() } }))
                        .concat([{ icon: "folder", label: "Changer de dossier…", action: () => picker.open() }, { icon: "close", label: "Retirer le dossier", action: () => { root.setFolder("", 0); if (talk.count) root.save() } }])
                }
            }
            Chip { visible: !root.app.remote; icon: "network"; text: "Internet"; active: bridge.internet; enabled: !root.answering; onClicked: bridge.internet = !bridge.internet }
            Chip {
                icon: "star"; text: "Réflexion : " + ["sans", "courte", "libre"][root.app.thinking]; active: root.app.thinking > 0
                onClicked: root.app.thinking = (root.app.thinking + 1) % 3
            }
            Item { Layout.fillWidth: true }
            Rectangle {
                readonly property bool can: root.answering || (root.usable && input.text.trim() !== "")
                implicitWidth: 30; implicitHeight: 30; radius: 15
                color: can ? S.Theme.accent : S.Theme.control
                Accessible.role: Accessible.Button; Accessible.name: root.answering ? "Interrompre" : "Envoyer"
                S.Glyph { visible: !root.answering; anchors.centerIn: parent; kind: "up"; ink: parent.can ? S.Theme.accentText : S.Theme.textDisabled }
                Rectangle { visible: root.answering; anchors.centerIn: parent; width: 10; height: 10; radius: 2; color: S.Theme.accentText }
                TapHandler { enabled: parent.can; onTapped: root.answering ? root.stop() : root.send() }
            }
        }
    }
    }
    SettingsPanel { visible: root.app.panel; Layout.preferredWidth: 320; Layout.fillHeight: true; app: root.app; chat: root }

    QQ.Dialog {
        id: confirm
        parent: QQ.Overlay.overlay
        anchors.centerIn: parent
        modal: true; padding: 20
        visible: root.removing !== ""
        onClosed: root.removing = ""
        background: Rectangle { color: S.Theme.menu; radius: S.Theme.radiusWindow; border.color: S.Theme.menuBorder }
        QQ.Overlay.modal: Rectangle { color: S.Theme.scrim }
        contentItem: ColumnLayout {
            spacing: 14
            S.Title { text: "Supprimer cette discussion ?" }
            S.Caption { Layout.maximumWidth: 360; text: (root.saved.find(d => d.id === root.removing) || { title: "" }).title; textFormat: Text.PlainText }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                S.Button { text: "Annuler"; onClicked: confirm.close() }
                S.Button {
                    text: "Supprimer"; primary: true
                    onClicked: {
                        const id = root.removing
                        confirm.close()
                        if (id === root.current) root.clear()
                        bridge.deleteDiscussion(id)
                        root.refresh()
                    }
                }
            }
        }
    }
}
