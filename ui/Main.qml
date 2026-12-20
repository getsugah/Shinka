import QtQuick
import QtQuick.Layouts
import QtQuick.Dialogs
import QtQuick.Controls as QQ
import Sora.UI as S

Window {
    id: win
    visible: !checking
    width: 940; height: 680; minimumWidth: 790; minimumHeight: 580
    title: "Shinka · 進化"
    color: S.Theme.window
    property bool busy: false
    property bool serving: false
    property bool waiting: false
    property string notice: "Sélectionnez un modèle GGUF pour commencer."
    property string details: ""
    property string systemInfo: ""
    property string serverInfo: ""
    property string answer: ""
    property var profiles: []
    property int active: 0
    property int selected: 0
    property int elapsed: 0
    function run(action,args) {
        if (busy) return
        busy = true
        bridge.execute(action,args)
    }
    function api(endpoint) {
        waiting = true
        bridge.request(address.text, token.text, endpoint, prompt.text)
    }
    function reload() { run("profiles",["profiles","list"]) }
    Component.onCompleted: if (!checking) run("hardware",["hardware"])
    Timer {
        interval: 1000; repeat: true; running: win.busy
        onTriggered: win.elapsed++
    }
    Connections {
        target: bridge
        function onProgress(data) {
            const v=JSON.parse(data)
            const p=v.parameters
            const label=({"screen":"Présélection","warmup":"Chauffe","measurement":"Mesure","validation":"Validation"})[v.stage] || v.stage
            win.notice=label+" "+v.trial+" · "+p.device+" · "+p.gpu_layers+" couches GPU · "+p.threads+" threads · "+v.prompt+" tokens"
        }
        function onResult(action,ok,data) {
            win.busy=false
            if (!ok) { win.notice=data || "Opération interrompue"; return }
            let v
            try {v=JSON.parse(data)} catch(e) {win.notice="Réponse du moteur illisible";return}
            if (action==="hardware") {
                win.systemInfo=v.cpu.model+"  ·  "+Math.round(v.ram_kib/1048576)+" Gio RAM"
                win.run("status",["status"])
            } else if (action==="status") {
                win.active=v.active || 0
                win.reload()
            } else if(action==="profiles") {
                win.profiles=v
            } else if(action==="activate") {
                win.active=v.active
                win.notice="Profil "+win.active+" actif. Le serveur utilisera ce profil au prochain démarrage."
            } else if(action==="optimize") {
                win.selected=v.id
                const w=v.winner
                win.notice="Profil "+v.id+" · "+w.parameters.device+" · "+w.short_decode_tps.toFixed(2)+" tok/s court · "+w.long_decode_tps.toFixed(2)+" tok/s long"
                win.details=JSON.stringify(v,null,2)
                win.reload()
            } else {
                win.details=JSON.stringify(v,null,2)
                win.notice="Résultats disponibles dans Détails."
                tabs.currentIndex=3
            }
        }
        function onHosting(running) {win.serving=running}
        function onServerLog(info) {win.serverInfo=info}
        function onReply(endpoint,ok,data) {
            win.waiting=false
            if(!ok){win.answer=data;return}
            try {
                const v=JSON.parse(data)
                if(endpoint==="/v1/chat/completions"){
                    const msg=v.choices[0].message
                    win.answer=msg.content || "Réponse incomplète. Augmentez le contexte ou la limite de génération."
                }else win.answer=JSON.stringify(v,null,2)
            }catch(e){win.answer="Réponse du serveur illisible"}
        }
    }
    FileDialog {
        id: picker
        nameFilters: ["Modèles GGUF (*.gguf)"]
        onAccepted: modelPath.text=bridge.localPath(selectedFile)
    }
    component Readout: QQ.ScrollView {
        property alias text: view.text
        Layout.fillHeight: true; Layout.fillWidth: true
        clip: true
        QQ.TextArea {
            id: view
            readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap
            textFormat: TextEdit.PlainText
            color: S.Theme.text; font.family: S.Theme.font
            background: Rectangle {color:S.Theme.field;radius:S.Theme.radiusCard}
        }
    }
    ColumnLayout {
        anchors.fill: parent; anchors.margins: 26; spacing: 18
        RowLayout {
            Layout.fillWidth: true
            S.PageTitle {text:"Shinka  進化"}
            Item {Layout.fillWidth:true}
            S.Caption {text:win.systemInfo; Layout.maximumWidth:480; textFormat:Text.PlainText}
        }
        RowLayout {
            S.Segmented {id:tabs;options:["Optimisation","Profils","Serveur","Détails"];segmentWidth:116;name:"Sections"}
            Item {Layout.fillWidth:true}
            S.Label {text:win.active ? "Profil actif  ·  "+win.active : "Aucun profil actif"}
        }
        StackLayout {
            currentIndex:tabs.currentIndex;Layout.fillHeight:true; Layout.fillWidth:true
            ColumnLayout {
                spacing:16
                S.Title {text:"Optimiser un modèle local"}
                S.Caption {text:"Pour un modèle en plusieurs fichiers, choisissez un seul fragment."}
                RowLayout {
                    S.TextField {id:modelPath; Layout.fillWidth:true;placeholder:"Chemin du fichier .gguf"}
                    S.Button {text:"Parcourir…";onClicked:picker.open()}
                }
                RowLayout {
                    S.Label {text:"Contexte"}
                    S.TextField {id:ctx; text:"16384";Layout.preferredWidth:108;input.validator:IntValidator{bottom:256;top:16384}}
                    S.Label {text:"tokens"}
                    Item {Layout.fillWidth:true}
                    S.Label {text:"Balanced"}
                    S.Segmented {id:depth;options:["Quick","Deep"];segmentWidth:78;name:"Profondeur"}
                }
                S.Label {
                    Layout.fillWidth:true;wrapMode:Text.Wrap
                    text:"Shinka compare les débits courts et longs sur CPU et GPU. La qualité et la consommation ne sont pas encore notées. La recherche peut durer jusqu’à deux heures."
                }
                RowLayout {
                    S.Button {text:"Optimiser";primary:true;enabled:!win.busy && !win.serving && modelPath.text.length>0 && ctx.input.acceptableInput
                        onClicked:{win.elapsed=0;win.selected=0;win.notice="Recherche en cours…";win.run("optimize",["optimize","--progress","--model",modelPath.text,"--context",ctx.text,"--depth",depth.currentIndex?"deep":"quick","--budget-seconds","7200"])}}
                    S.Button {text:"Annuler";visible:win.busy;onClicked:bridge.cancel()}
                    S.Caption {visible:win.busy;text:win.elapsed+" s"}
                    S.Button {text:"Activer le profil "+win.selected;visible:win.selected>0 && win.selected!==win.active;enabled:!win.busy && !win.serving;onClicked:win.run("activate",["profiles","activate",String(win.selected)])}
                    Item {Layout.fillWidth:true}
                    S.Button {text:"Matériel";enabled:!win.busy;onClicked:win.run("details",["hardware"])}
                }
                Item {Layout.fillHeight:true}
            }
            ColumnLayout {
                S.Title {text:"Profils enregistrés"}
                S.Caption {visible:!win.profiles.length;text:"Les profils apparaîtront ici après une optimisation réussie."}
                ListView {
                    Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:10;model:win.profiles
                    delegate: Rectangle {
                        required property var modelData
                        width:ListView.view.width;height:80;radius:S.Theme.radiusCard;color:S.Theme.card
                        RowLayout {
                            anchors.fill:parent;anchors.margins:14
                            ColumnLayout {
                                Layout.fillWidth:true
                                S.Label {Layout.fillWidth:true;elide:Text.ElideMiddle;textFormat:Text.PlainText;text:"#"+modelData.id+"  "+modelData.model.split("/").pop()}
                                S.Caption {text:modelData.winner.parameters.device+"   ·   "+modelData.context+" tokens   ·   "+modelData.winner.long_decode_tps.toFixed(2)+" tok/s en contexte long"}
                            }
                            S.Button {text:"Détails";enabled:!win.busy;onClicked:win.run("details",["profiles","show",String(modelData.id)])}
                            S.Button {text:win.active===modelData.id?"Actif":"Activer";primary:win.active!==modelData.id;enabled:!win.busy && !win.serving && win.active!==modelData.id;onClicked:win.run("activate",["profiles","activate",String(modelData.id)])}
                        }
                    }
                }
            }
            ColumnLayout {
                spacing:10
                RowLayout {
                    S.Title {text:"API locale ou distante"}
                    Item {Layout.fillWidth:true}
                    S.Button {text:win.serving?"Arrêter le serveur local":"Démarrer en local";primary:!win.serving;enabled:win.serving || (win.active>0 && !win.busy)
                        onClicked:{if(!win.serving){address.text="http://127.0.0.1:8787";token.text="";win.serverInfo="Chargement…"} bridge.host(!win.serving,8787)}}
                }
                S.Caption {Layout.fillWidth:true;text:win.serverInfo;textFormat:Text.PlainText}
                RowLayout {
                    S.TextField {id:address;Layout.fillWidth:true;text:"http://127.0.0.1:8787";placeholder:"URL HTTPS du serveur"}
                    S.TextField {id:token;placeholder:"Jeton pour le réseau";echoMode:TextInput.Password}
                }
                RowLayout {
                    S.Button {text:"État";enabled:!win.waiting;onClicked:win.api("/api/status")}
                    S.Button {text:"Matériel";enabled:!win.waiting;onClicked:win.api("/api/hardware")}
                    S.Button {text:"Profils";enabled:!win.waiting;onClicked:win.api("/api/profiles")}
                }
                Readout {text:win.answer}
                RowLayout {
                    S.TextField {id:prompt;Layout.fillWidth:true;placeholder:"Tester une question…";onAccepted:if(send.enabled)send.clicked()}
                    S.Button {id:send;text:win.waiting?"En cours…":"Envoyer";enabled:!win.waiting && prompt.text.trim().length>0;primary:true;onClicked:win.api("/v1/chat/completions")}
                }
            }
            ColumnLayout {
                RowLayout {
                    S.Title {text:"Mesures et configuration"}
                    Item {Layout.fillWidth:true}
                    S.Button {text:"Historique";enabled:!win.busy;onClicked:win.run("details",["history"])}
                    S.Button {text:"Moteur";enabled:!win.busy;onClicked:win.run("details",["engine"])}
                }
                Readout {text:win.details}
            }
        }
        S.Label {Layout.fillWidth:true;text:win.notice;textFormat:Text.PlainText;wrapMode:Text.Wrap;maximumLineCount:3;elide:Text.ElideRight}
    }
}
