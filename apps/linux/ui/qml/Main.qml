import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: root
    width: 1120
    height: 740
    minimumWidth: 880
    minimumHeight: 580
    visible: true
    title: "SYNKRO — Device Mesh"
    color: bgRoot

    // Material You inspired tonal palette
    readonly property color bgRoot: "#0F1512"
    readonly property color bgSurface: "#171D1A"
    readonly property color bgCard: "#1B211E"
    readonly property color bgElevated: "#262C28"
    readonly property color borderSubtle: "#333D38"
    readonly property color textPrimary: "#DFE4E0"
    readonly property color textMuted: "#9BA8A1"
    readonly property color accent: "#80D8B8"
    readonly property color accentContainer: "#00513B"
    readonly property color textOnAccentContainer: "#9DF5D3"
    readonly property color secondaryContainer: "#354B42"
    readonly property color danger: "#FFB4AB"
    readonly property color dangerContainer: "#690005"
    readonly property color warning: "#F59E0B"
    readonly property color success: "#22C55E"

    // 0: Home, 1: Devices, 2: Controls, 3: Files & Sync, 4: Diagnostics
    property int currentTab: 0
    property string selectedDeviceId: ""
    property string toastText: ""
    property bool toastIsError: false

    Connections {
        target: ipc
        function onToastMessage(message, isError) {
            root.toastText = message
            root.toastIsError = isError
            toastTimer.restart()
        }
    }

    Timer {
        id: toastTimer
        interval: 4500
        onTriggered: root.toastText = ""
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Rounded Material You Sidebar Rail
        Rectangle {
            Layout.fillHeight: true
            Layout.preferredWidth: 232
            color: bgSurface

            Rectangle {
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                width: 1
                color: borderSubtle
            }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10

                // Brand Card
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 64
                    radius: 20
                    color: ipc.connected ? accentContainer : bgElevated

                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 14
                        spacing: 12

                        Rectangle {
                            width: 12
                            height: 12
                            radius: 6
                            color: ipc.connected ? success : danger
                        }

                        ColumnLayout {
                            spacing: 2
                            Label {
                                text: "SYNKRO"
                                color: ipc.connected ? textOnAccentContainer : textPrimary
                                font.pixelSize: 16
                                font.bold: true
                                font.letterSpacing: 1.4
                            }
                            Label {
                                text: ipc.connected ? "Daemon Connected" : "Daemon Offline"
                                color: ipc.connected ? textOnAccentContainer : textMuted
                                font.pixelSize: 11
                            }
                        }
                    }
                }

                Item { height: 6 }

                // 4 Main Tabs
                Repeater {
                    model: [
                        { label: "Home", idx: 0 },
                        { label: "Devices", idx: 1 },
                        { label: "Controls", idx: 2 },
                        { label: "Files & Sync", idx: 3 }
                    ]
                    delegate: Button {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 46
                        text: modelData.label
                        Accessible.name: modelData.label
                        scale: down ? 0.95 : 1.0
                        Behavior on scale { NumberAnimation { duration: 100; easing.type: Easing.OutCubic } }
                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        background: Rectangle {
                            radius: 23
                            color: down
                                ? Qt.darker(root.currentTab === modelData.idx ? secondaryContainer : bgElevated, 1.15)
                                : (root.currentTab === modelData.idx
                                    ? secondaryContainer
                                    : (parent.hovered ? bgElevated : "transparent"))
                        }
                        contentItem: Label {
                            text: parent.text
                            color: root.currentTab === modelData.idx ? textOnAccentContainer : textPrimary
                            font.pixelSize: 14
                            font.bold: root.currentTab === modelData.idx
                            leftPadding: 16
                            verticalAlignment: Text.AlignVCenter
                        }
                        onClicked: root.currentTab = modelData.idx
                    }
                }

                Item { Layout.fillHeight: true }

                // Diagnostics & Settings Button at bottom
                Button {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    text: "Diagnostics & Info"
                    Accessible.name: "Diagnostics"
                    scale: down ? 0.95 : 1.0
                    Behavior on scale { NumberAnimation { duration: 100; easing.type: Easing.OutCubic } }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    background: Rectangle {
                        radius: 22
                        color: root.currentTab === 4
                            ? secondaryContainer
                            : (parent.hovered ? bgElevated : bgCard)
                        border.width: 1
                        border.color: borderSubtle
                    }
                    contentItem: Label {
                        text: parent.text
                        color: root.currentTab === 4 ? textOnAccentContainer : textMuted
                        font.pixelSize: 13
                        font.bold: root.currentTab === 4
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }
                    onClicked: root.currentTab = 4
                }
            }
        }

        // Main Content Column
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Outgoing Pairing Code Banner
            Rectangle {
                Layout.fillWidth: true
                Layout.margins: visible ? 16 : 0
                visible: ipc.outgoingPairing && ipc.outgoingPairing.short_code !== undefined
                implicitHeight: visible ? 68 : 0
                radius: 20
                color: accentContainer

                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 12

                    Label {
                        text: "Verify this code on your phone:"
                        color: textOnAccentContainer
                        font.pixelSize: 14
                        font.bold: true
                    }
                    Rectangle {
                        radius: 12
                        color: bgRoot
                        implicitWidth: codeLbl.implicitWidth + 24
                        implicitHeight: 36
                        Label {
                            id: codeLbl
                            anchors.centerIn: parent
                            text: ipc.outgoingPairing.short_code || ""
                            color: accent
                            font.pixelSize: 18
                            font.bold: true
                            font.family: "monospace"
                        }
                    }
                    Item { Layout.fillWidth: true }
                    SynkroButton {
                        text: "Done"
                        bgColor: bgElevated
                        textColor: textPrimary
                        onClicked: ipc.clearOutgoingPairing()
                    }
                }
            }

            // Incoming Pairing Request Banner
            Rectangle {
                Layout.fillWidth: true
                Layout.margins: visible ? 16 : 0
                visible: ipc.pendingIncomingPairing && ipc.pendingIncomingPairing.session_id !== undefined
                implicitHeight: visible ? 72 : 0
                radius: 20
                color: secondaryContainer

                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 12

                    Label {
                        text: (ipc.pendingIncomingPairing.peer_name || "Device") +
                              " wants to pair • Code: " + (ipc.pendingIncomingPairing.short_code || "")
                        color: textOnAccentContainer
                        font.pixelSize: 14
                        font.bold: true
                        Layout.fillWidth: true
                    }

                    SynkroButton {
                        text: "Approve"
                        bgColor: accent
                        textColor: "#003828"
                        fontBold: true
                        hPad: 16
                        onClicked: ipc.approvePairing(
                            ipc.pendingIncomingPairing.session_id,
                            ipc.pendingIncomingPairing.short_code
                        )
                    }

                    SynkroButton {
                        text: "Reject"
                        bgColor: dangerContainer
                        textColor: danger
                        onClicked: ipc.rejectPairing(ipc.pendingIncomingPairing.session_id, "rejected by user")
                    }
                }
            }

            // Active View Stack (4 main tabs + Diagnostics)
            StackLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                currentIndex: root.currentTab

                OverviewView {
                    onOpenDevice: function(deviceId) {
                        root.selectedDeviceId = deviceId
                        root.currentTab = 1
                    }
                    onOpenTab: function(tabIdx) {
                        root.currentTab = tabIdx
                    }
                }
                DevicesView {
                    selectedDeviceId: root.selectedDeviceId
                    onSelectDevice: function(deviceId) {
                        root.selectedDeviceId = deviceId
                    }
                    onOpenControls: function(deviceId) {
                        root.selectedDeviceId = deviceId
                        root.currentTab = 2
                    }
                }
                ControlView {}
                TransfersView {}
                DiagnosticsView {}
            }

            // Rounded Toast Pill
            Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                Layout.bottomMargin: visible ? 12 : 0
                visible: root.toastText !== ""
                implicitHeight: visible ? 42 : 0
                radius: 21
                color: root.toastIsError ? dangerContainer : bgElevated

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 18
                    anchors.rightMargin: 12
                    Label {
                        text: root.toastText
                        color: root.toastIsError ? danger : textPrimary
                        font.pixelSize: 13
                        Layout.fillWidth: true
                    }
                    Button {
                        text: "Dismiss"
                        flat: true
                        contentItem: Label {
                            text: parent.text
                            color: textMuted
                            font.pixelSize: 12
                        }
                        onClicked: root.toastText = ""
                    }
                }
            }
        }
    }
}
