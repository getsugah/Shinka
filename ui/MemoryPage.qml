import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQ
import QtQuick.Dialogs
import Sora.UI as S

ColumnLayout {
    id: root
    required property var app
    property var rows: []
    property var selected: null
    property int offset: 0
    property string notice: ""
    property bool transferring: false
    readonly property var categories: ["sémantique","procédurale","épisodique"]
    readonly property var statuses: ["actif","à vérifier","contradictoire","archivé","obsolète"]

    function reload() {
        const result = bridge.memory({op:"list", query:search.text, category:filter.currentIndex > 0 ? filter.currentText : "", offset:offset})
        rows = result.rows || []
        if (result.error) notice = result.error
    }
    function showUsed(ids) {
        delay.stop()
        const found = []
        for (const id of ids) {
            const r = bridge.memory({op:"get",id:id})
            if (r.error) { notice = r.error; return }
            if (r.note) found.push(r.note)
        }
        rows = found
        notice = "Souvenirs de cet échange · " + found.length + " sur " + ids.length + " encore disponibles."
    }
    function change(req) {
        const result = bridge.memory(req)
        if (result.error) { notice = result.error; return false }
        notice = result.status || "Opération terminée."
        reload()
        return true
    }
    function transfer(importing, url) {
        transferring = true
        notice = importing ? "Restauration en cours…" : "Export en cours…"
        bridge.transferMemory(importing, bridge.localPath(url))
    }
    Connections {
        target: bridge
        function onMemoryTransferred(error) {
            root.transferring = false
            root.notice = error || "Transfert terminé."
            root.reload()
        }
    }
    function form(row) {
        selected = row
        content.text = row ? row.content : ""
        topic.text = row ? row.topic : ""
        category.currentIndex = row ? categories.indexOf(row.category) : 0
        weight.value = row ? Math.round(row.importance * 100) : 50
        status.currentIndex = row ? statuses.indexOf(row.status) : 0
        edit.open()
    }
    S.Title { text: "Mémoire personnelle" }
    YumeDialog { id: yume; app: root.app; parent: QQ.Overlay.overlay; onMemoryChanged: root.reload() }
    RowLayout {
        S.Button { text: "Yume…"; onClicked: yume.open() }
        S.Button { text: "Ajouter"; primary: true; onClicked: root.form(null) }
        S.Button { text: "Tous"; onClicked: { search.text = ""; filter.currentIndex = 0; root.notice = ""; root.offset = 0; root.reload() } }
        S.Button { text: "Exporter…"; enabled: !root.transferring; onClicked: exportFile.open() }
        S.Button { text: "Restaurer…"; enabled: !root.transferring; onClicked: importFile.open() }
    }
    RowLayout {
        QQ.CheckBox { text: "Suggérer des préférences"; checked: root.app.autoMemory
            onToggled: { root.app.autoMemory = checked; bridge.setSetting("Memory/automatic", checked ? "1" : "0") } }
        S.Caption { text: "Budget mémoire (tokens)" }
        QQ.SpinBox { from: 0; to: 2048; editable: true; value: root.app.memoryBudget
            onValueModified: { root.app.memoryBudget = value; bridge.setSetting("Memory/budget", String(value)) } }
    }
    RowLayout {
        S.TextField { id: search; Layout.fillWidth: true; placeholder: "Rechercher un souvenir"
            onTextChanged: delay.restart() }
        Timer { id: delay; interval: 180; onTriggered: { root.offset = 0; root.reload() } }
        QQ.ComboBox { id: filter; model: ["Toutes catégories"].concat(root.categories)
            onActivated: { root.offset = 0; root.reload() } }
    }
    S.Caption { visible: !!root.notice; text: root.notice; textFormat: Text.PlainText; Layout.fillWidth: true; wrapMode: Text.Wrap }
    ListView {
        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 6; model: root.rows
        delegate: Rectangle {
            required property var modelData
            color: S.Theme.card; radius: S.Theme.radiusCard; border.color: S.Theme.line
            width: ListView.view.width; implicitHeight: item.implicitHeight + 20
            ColumnLayout {
                id: item
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 10 }
                S.Label { Layout.fillWidth: true; text: modelData.content; textFormat: Text.PlainText; wrapMode: Text.Wrap }
                S.Caption { Layout.fillWidth: true; text: modelData.category + " · " + modelData.status + " · " + modelData.source; textFormat: Text.PlainText }
                RowLayout {
                    S.Caption { Layout.fillWidth: true; text: modelData.id }
                    S.Button { text: "Modifier"; onClicked: root.form(modelData) }
                    S.Button { text: "Oublier"; onClicked: { root.selected = modelData; remove.open() } }
                }
            }
        }
    }
    RowLayout {
        S.Button { text: "Précédent"; enabled: root.offset > 0; onClicked: { root.offset -= 100; root.reload() } }
        S.Button { text: "Suivant"; enabled: root.rows.length === 100; onClicked: { root.offset += 100; root.reload() } }
    }
    QQ.Dialog {
        id: edit; modal: true; anchors.centerIn: parent; width: Math.min(480,root.width)
        title: root.selected ? "Modifier le souvenir" : "Ajouter un souvenir"
        contentItem: ColumnLayout {
            QQ.TextArea { id: content; Layout.fillWidth: true; placeholderText: "Information"; wrapMode: Text.Wrap; textFormat: TextEdit.PlainText }
            S.TextField { id: topic; Layout.fillWidth: true; placeholder: "Sujet commun aux versions contradictoires" }
            QQ.ComboBox { id: category; model: root.categories }
            RowLayout {
                S.Caption { text: "Importance (%)" }
                QQ.SpinBox { id: weight; from: 0; to: 100; editable: true }
            }
            QQ.ComboBox { id: status; visible: !!root.selected; model: root.statuses }
            RowLayout {
                S.Button { text: "Annuler"; onClicked: edit.close() }
                S.Button { text: "Enregistrer"; enabled: !!content.text.trim(); primary: true
                    onClicked: {
                        if (root.change({op:root.selected ? "edit" : "add",id:root.selected ? root.selected.id : "",
                            source:"saisie manuelle",content:content.text,category:category.currentText,
                            topic:topic.text,status:status.currentText,importance:weight.value / 100})) edit.close()
                    } }
            }
        }
    }
    QQ.Dialog {
        id: remove; modal: true; anchors.centerIn: parent; title: "Oublier définitivement ce souvenir ?"
        standardButtons: QQ.Dialog.Cancel | QQ.Dialog.Ok
        onAccepted: root.change({op:"delete",id:root.selected.id})
    }
    FileDialog { id: exportFile; title: "Nouvelle sauvegarde JSON privée"; fileMode: FileDialog.SaveFile
        onAccepted: root.transfer(false,selectedFile) }
    FileDialog { id: importFile; title: "Restaurer dans une mémoire vierge"; fileMode: FileDialog.OpenFile
        onAccepted: root.transfer(true,selectedFile) }
}
