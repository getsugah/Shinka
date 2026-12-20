// Ligne « libellé, valeur ».
import QtQuick
import QtQuick.Layouts
import Sora.UI as S

RowLayout {
    property string label
    property string value
    Layout.fillWidth: true
    spacing: 8
    S.Caption { text: parent.label }
    Item { Layout.fillWidth: true }
    S.Label { text: parent.value; textFormat: Text.PlainText; font.pixelSize: S.Theme.fontSmall }
}
