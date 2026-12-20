// Choix du contexte, limité à ce que le modèle accepte.
import QtQuick
import QtQuick.Layouts
import Sora.UI as S

Flow {
    id: root
    property int value: 16384
    property int most: 131072
    signal picked(int value)
    spacing: 6
    Repeater {
        model: [4096, 8192, 16384, 32768, 65536, 131072].filter(n => n === 4096 || n <= root.most)
        Chip {
            required property int modelData
            text: modelData / 1024 + "k"; active: modelData === root.value
            implicitWidth: 52
            onClicked: root.picked(modelData)
        }
    }
}
