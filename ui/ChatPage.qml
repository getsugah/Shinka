// Discussions enregistrées à gauche, discussion ouverte à droite.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

RowLayout {
    id: root
    required property var app
    property bool answering: false
    property string notice: ""
    readonly property bool usable: app.ready && (app.serving || app.remote)
    spacing: 16
    property string current: ""     // identifiant enregistré, vide pour une nouvelle discussion
    property string title: ""
    property var saved: []
    property int found: -1          // message trouvé par la recherche
    property string removing: ""
    onUsableChanged: if (usable) input.forceActiveFocus()

    ListModel { id: talk }  // role, text, thought
    function refresh() { saved = bridge.discussions(search.text) }
    Component.onCompleted: if (!checking) refresh()
    function save() {
        const list = []
        for (let i = 0; i < talk.count; i++) {
            const m = talk.get(i)
            if (m.text || m.thought) list.push({ role: m.role, text: m.text, thought: m.thought })
        }
        if (!list.length) return
        const model = app.remote ? app.remoteAddress : app.current ? app.nameOf(app.current.model) : ""
        const id = bridge.saveDiscussion(current, title, model, JSON.stringify(list))
        if (id) current = id
        else notice = "Discussion non enregistrée : écriture impossible."
        refresh()
    }
    // Avant de changer de discussion ou de fermer : garder la réponse en cours.
    function leave() {
        if (!answering) return
        bridge.stopChat()
        if (answering) { answering = false; save() }
    }
    function clear() {
        leave()
        talk.clear(); current = ""; title = ""; notice = ""; found = -1
        input.forceActiveFocus()
    }
    function open(id, match) {
        leave()
        const d = bridge.discussion(id)
        if (!d.messages) { refresh(); return }
        talk.clear(); notice = ""; current = id; title = d.title; found = match
        view.follow = match < 0
        for (const m of d.messages) talk.append({ role: m.role, text: m.text, thought: m.thought || "" })
        if (match >= 0) Qt.callLater(() => { view.forceLayout(); view.positionViewAtIndex(match, ListView.Center) })
        input.forceActiveFocus()
    }
    function when(ms) {
        const d = new Date(ms), now = new Date()
        const days = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()) - new Date(d.getFullYear(), d.getMonth(), d.getDate())) / 86400000)
        const fr = Qt.locale("fr_FR")
        return days === 0 ? d.toLocaleString(fr, "HH:mm") : days === 1 ? "Hier" : d.toLocaleString(fr, d.getFullYear() === now.getFullYear() ? "d MMM" : "d MMM yyyy")
    }
    // Les échanges les plus anciens sont laissés de côté quand la place manque
    // (trois caractères par token au moins, moitié du contexte gardée pour la réponse).
    function history() {
        const list = []
        let room = app.context * 3 / 2
        for (let i = talk.count - 1; i >= 0; i--) {
            const m = talk.get(i)
            if (!m.text) continue
            room -= m.text.length
            if (room < 0 && list.length) break
            list.unshift({ role: m.role, content: m.text })
        }
        while (list.length > 1 && list[0].role !== "user") list.shift()
        return list
    }
    function send() {
        const text = input.text.trim()
        if (!text || answering || !usable) return
        notice = ""; found = -1
        if (!title) title = text.replace(/\s+/g, " ").slice(0, 80)
        talk.append({ role: "user", text: text, thought: "" })
        save()
        const messages = history()
        talk.append({ role: "assistant", text: "", thought: "" })
        input.clear()
        answering = true
        view.follow = true
        bridge.chat(app.address, app.token, JSON.stringify(messages), Math.floor(app.context / 2))
    }
    Connections {
        target: bridge
        function onChatText(text, thought) {
            const i = talk.count - 1
            if (i < 0) return
            if (text) talk.setProperty(i, "text", talk.get(i).text + text)
            if (thought) talk.setProperty(i, "thought", talk.get(i).thought + thought)
        }
        function onChatDone(ok, reason) {
            root.answering = false
            const i = talk.count - 1
            if (i >= 0 && talk.get(i).role === "assistant" && !talk.get(i).text && !talk.get(i).thought) talk.remove(i)
            root.notice = !ok ? reason : reason === "length" ? "Réponse coupée : longueur maximale atteinte." : ""
            root.save()
            input.forceActiveFocus()
        }
    }
    // Une discussion locale n'est pas envoyée à un serveur distant sans être rouverte.
    Connections { target: root.app; function onRemoteChanged() { root.clear() } }

    ColumnLayout {
        Layout.preferredWidth: 220; Layout.maximumWidth: 220; Layout.fillHeight: true
        spacing: 10
        S.Button { Layout.fillWidth: true; text: "Nouvelle discussion"; onClicked: { search.text = ""; root.clear() } }
        S.TextField {
            id: search
            Layout.fillWidth: true; placeholder: "Rechercher"
            onTextChanged: root.refresh()
            Keys.onEscapePressed: text = ""
        }
        S.Caption { visible: !root.saved.length; text: search.text ? "Aucun résultat" : "Aucune discussion" }
        ListView {
            id: list
            Layout.fillWidth: true; Layout.fillHeight: true
            clip: true; spacing: 2; model: root.saved
            QQ.ScrollBar.vertical: QQ.ScrollBar { }
            delegate: Rectangle {
                id: entry
                required property var modelData
                readonly property bool chosen: modelData.id === root.current
                width: ListView.view.width; height: lines.implicitHeight + 16
                radius: S.Theme.radiusControl
                color: chosen ? S.Theme.selection : over.hovered ? S.Theme.hover : "transparent"
                Accessible.role: Accessible.ListItem
                Accessible.name: modelData.title
                HoverHandler { id: over }
                // Les 38 derniers points sont réservés à la corbeille.
                TapHandler { onTapped: p => { if (p.position.x < entry.width - 38) root.open(entry.modelData.id, entry.modelData.match) } }
                Column {
                    id: lines
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 10; rightMargin: over.hovered ? 38 : 10 }
                    spacing: 2
                    S.Label { width: parent.width; text: entry.modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight }
                    S.Caption { visible: text !== ""; width: parent.width; text: entry.modelData.snippet; textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 2 }
                    S.Caption { width: parent.width; text: root.when(entry.modelData.updated) + (entry.modelData.model ? " · " + entry.modelData.model : ""); textFormat: Text.PlainText }
                }
                S.IconButton {
                    visible: over.hovered
                    anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    icon: "trash"; Accessible.name: "Supprimer"
                    onClicked: root.removing = entry.modelData.id
                }
            }
        }
    }
    ColumnLayout {
        Layout.fillWidth: true; Layout.fillHeight: true
        spacing: 12
    ColumnLayout {
        visible: !talk.count
        Layout.fillWidth: true; Layout.fillHeight: true
        Item { Layout.fillWidth: true; Layout.fillHeight: true }
        S.Caption {
            Layout.alignment: Qt.AlignHCenter
            text: root.usable ? "Modèle prêt" : root.app.serving || root.app.remote ? "Chargement du modèle…" : root.app.current ? root.app.nameOf(root.app.current.model) : "Aucun modèle réglé"
        }
        S.Button {
            Layout.alignment: Qt.AlignHCenter
            visible: !root.app.serving && !root.app.remote
            primary: true; enabled: !root.app.busy
            text: root.app.current ? "Démarrer" : "Choisir un modèle"
            onClicked: if (root.app.current) root.app.start(root.app.active); else root.app.page = 0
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
        delegate: Item {
            id: line
            required property int index
            required property string role
            required property string text
            required property string thought
            readonly property bool mine: role === "user"
            readonly property bool writing: root.answering && index === talk.count - 1
            width: ListView.view.width
            implicitHeight: bubble.height
            Rectangle {
                id: bubble
                anchors.right: line.mine ? parent.right : undefined
                anchors.rightMargin: 12
                width: line.mine ? Math.min(line.width * 0.75, Math.ceil(body.implicitWidth) + 30) : line.width - 12
                height: column.implicitHeight + 20
                radius: S.Theme.radiusCard
                color: line.mine ? S.Theme.selection : S.Theme.card
                border.width: line.index === root.found ? 2 : 0; border.color: S.Theme.accent
                ColumnLayout {
                    id: column
                    anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 14; rightMargin: 14; topMargin: 10 }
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
                        color: S.Theme.text; selectionColor: S.Theme.selection; selectedTextColor: S.Theme.selectionText
                        font.family: S.Theme.font; font.pixelSize: S.Theme.fontBody + 1
                        onLinkActivated: link => bridge.openLink(link)
                    }
                }
            }
        }
    }
    // Discussion rouverte alors qu'aucun modèle ne tourne.
    RowLayout {
        visible: talk.count > 0 && !root.usable
        Layout.fillWidth: true
        S.Caption { Layout.fillWidth: true; text: root.app.serving || root.app.remote ? "Chargement du modèle…" : root.app.current ? root.app.nameOf(root.app.current.model) + " est arrêté" : "Aucun modèle réglé"; textFormat: Text.PlainText }
        S.Button {
            visible: !root.app.serving && !root.app.remote
            text: root.app.current ? "Démarrer" : "Choisir un modèle"; enabled: !root.app.busy
            onClicked: if (root.app.current) root.app.start(root.app.active); else root.app.page = 0
        }
    }
    S.Caption { visible: root.notice !== ""; Layout.fillWidth: true; text: root.notice; textFormat: Text.PlainText; color: S.Theme.warning }
    RowLayout {
        Layout.fillWidth: true; spacing: 8
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: Math.min(140, Math.max(40, input.implicitHeight))
            radius: S.Theme.radiusControl; color: S.Theme.field
            border.color: input.activeFocus ? S.Theme.accent : S.Theme.border
            QQ.ScrollView {
                anchors.fill: parent
                QQ.TextArea {
                    id: input
                    placeholderText: "Message"
                    placeholderTextColor: S.Theme.placeholder
                    wrapMode: TextEdit.Wrap; textFormat: TextEdit.PlainText
                    leftPadding: 12; rightPadding: 12; topPadding: 11; bottomPadding: 11
                    color: S.Theme.text; selectionColor: S.Theme.selection
                    font.family: S.Theme.font; font.pixelSize: S.Theme.fontBody + 1
                    background: null
                    Keys.onPressed: e => {
                        if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && !(e.modifiers & Qt.ShiftModifier)) { root.send(); e.accepted = true }
                    }
                }
            }
        }
        S.Button {
            Layout.alignment: Qt.AlignBottom; Layout.bottomMargin: 4
            text: root.answering ? "Interrompre" : "Envoyer"; primary: !root.answering
            enabled: root.answering || (root.usable && input.text.trim() !== "")
            onClicked: root.answering ? bridge.stopChat() : root.send()
        }
    }
    }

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
