import QtQuick
import QtQuick.Controls

Button {
    id: control

    property color bgColor: root.bgElevated
    property color textColor: root.textPrimary
    property int cornerRadius: 18
    property int hPad: 14
    property int vPad: 8
    property int fontSize: 12
    property bool fontBold: false
    property color borderColor: "transparent"
    property int borderWidth: 0

    scale: control.down ? 0.94 : 1.0
    opacity: control.enabled ? 1.0 : 0.45

    Behavior on scale {
        NumberAnimation {
            duration: 100
            easing.type: Easing.OutCubic
        }
    }

    HoverHandler {
        cursorShape: control.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    }

    background: Rectangle {
        radius: control.cornerRadius
        color: control.down
            ? Qt.darker(control.bgColor, 1.18)
            : (control.hovered && control.enabled ? Qt.lighter(control.bgColor, 1.12) : control.bgColor)
        border.width: control.borderWidth
        border.color: control.borderColor

        Behavior on color {
            ColorAnimation { duration: 100 }
        }
    }

    contentItem: Label {
        text: control.text
        color: control.textColor
        font.pixelSize: control.fontSize
        font.bold: control.fontBold
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        leftPadding: control.hPad
        rightPadding: control.hPad
        topPadding: control.vPad
        bottomPadding: control.vPad
    }
}
