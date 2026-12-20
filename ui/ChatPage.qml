// Discussion avec le modèle démarré. Rien n'est enregistré sur le disque.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import Sora.UI as S

ColumnLayout {
    id: root
    required property var app
    property bool answering: false
    property string notice: ""
    readonly property bool usable: app.ready && (app.serving || app.remote)
    spacing: 12
    onUsableChanged: if (usable) input.forceActiveFocus()

    ListModel { id: talk }  // role, text, thought
    function clear() { bridge.stopChat(); talk.clear(); notice = "" }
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
        notice = ""
        talk.append({ role: "user", text: text, thought: "" })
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
            input.forceActiveFocus()
        }
    }
    // Un autre modèle repart d'une discussion vide.
    Connections { target: root.app; function onActiveChanged() { root.clear() } function onRemoteChanged() { root.clear() } }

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
        S.Button { Layout.alignment: Qt.AlignBottom; Layout.bottomMargin: 4; visible: talk.count > 0; text: "Nouvelle discussion"; onClicked: root.clear() }
    }
}
