import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: view
    contentWidth: availableWidth
    clip: true

    signal openDevice(string deviceId)
    signal openTab(int tabIdx)

    function onlineCount() {
        var c = 0
        for (var i = 0; i < ipc.trustedPeers.length; i++) {
            if (ipc.trustedPeers[i].online && ipc.trustedPeers[i].status === "trusted") c++
        }
        return c
    }

    function nearbyOnlyCount() {
        var trustedIds = {}
        for (var i = 0; i < ipc.trustedPeers.length; i++) {
            if (ipc.trustedPeers[i].status === "trusted") {
                trustedIds[ipc.trustedPeers[i].device_id] = true
            }
        }
        var c = 0
        for (var j = 0; j < ipc.discoveredPeers.length; j++) {
            if (!trustedIds[ipc.discoveredPeers[j].device_id]) c++
        }
        return c
    }

    ColumnLayout {
        width: Math.min(view.availableWidth, 1080)
        x: Math.max(0, (view.availableWidth - width) / 2)
        spacing: 14

        Item { height: 4 }

        // Hero Card
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: heroCol.implicitHeight + 40
            radius: 28
            color: onlineCount() > 0 ? root.accentContainer : root.secondaryContainer

            ColumnLayout {
                id: heroCol
                anchors.fill: parent
                anchors.margins: 20
                spacing: 14

                RowLayout {
                    Layout.fillWidth: true
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 4
                        Label {
                            Layout.fillWidth: true
                            text: onlineCount() > 0
                                ? onlineCount() + " Connected"
                                : (ipc.connected ? "Mesh Ready" : "Offline")
                            color: root.textOnAccentContainer
                            font.pixelSize: 22
                            font.bold: true
                        }
                        Label {
                            Layout.fillWidth: true
                            text: (ipc.nodeInfo.display_name || "Linux Node") +
                                  " • " + (ipc.nodeInfo.listen_addr || "waiting...")
                            color: root.textOnAccentContainer
                            opacity: 0.85
                            font.pixelSize: 13
                        }
                    }

                    Item { Layout.fillWidth: true }

                    SynkroButton {
                        text: "Refresh"
                        bgColor: root.bgSurface
                        textColor: root.textPrimary
                        cornerRadius: 20
                        hPad: 16
                        onClicked: ipc.refreshAll()
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12

                    Repeater {
                        model: [
                            { label: "Online", val: onlineCount().toString() },
                            { label: "Paired", val: ipc.trustedPeers.length.toString() },
                            { label: "Nearby", val: nearbyOnlyCount().toString() }
                        ]
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 62
                            radius: 18
                            color: Qt.rgba(0, 0, 0, 0.22)
                            ColumnLayout {
                                anchors.centerIn: parent
                                spacing: 2
                                Label {
                                    text: modelData.val
                                    color: root.textOnAccentContainer
                                    font.pixelSize: 20
                                    font.bold: true
                                    Layout.alignment: Qt.AlignHCenter
                                }
                                Label {
                                    text: modelData.label
                                    color: root.textOnAccentContainer
                                    opacity: 0.8
                                    font.pixelSize: 11
                                    Layout.alignment: Qt.AlignHCenter
                                }
                            }
                        }
                    }
                }
            }
        }

        // Quick Actions (2-column uniform tile grid)
        Label {
            Layout.leftMargin: 28
            text: "Quick Actions"
            color: root.textMuted
            font.pixelSize: 13
            font.bold: true
        }

        GridLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            columns: width >= 720 ? 4 : 2
            rowSpacing: 12
            columnSpacing: 12

            Repeater {
                model: [
                    { title: "Send Clip", sub: "Push clipboard", tab: -1 },
                    { title: "Devices", sub: nearbyOnlyCount() + " nearby", tab: 1 },
                    { title: "Controls", sub: "Media & input", tab: 2 },
                    { title: "Files & Sync", sub: "Share & alerts", tab: 3 }
                ]
                delegate: Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 84
                    radius: 20
                    color: tileMouse.pressed ? Qt.darker(root.bgElevated, 1.1) : (tileMouse.containsMouse ? root.bgElevated : root.bgCard)
                    border.width: 1
                    border.color: root.borderSubtle
                    scale: tileMouse.pressed ? 0.95 : 1.0
                    Behavior on scale { NumberAnimation { duration: 100; easing.type: Easing.OutCubic } }

                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 12

                        Rectangle {
                            width: 10
                            height: 10
                            radius: 5
                            color: root.accent
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                Layout.fillWidth: true
                                text: modelData.title
                                color: root.textPrimary
                                font.pixelSize: 14
                                font.bold: true
                            }
                            Label {
                                Layout.fillWidth: true
                                text: modelData.sub
                                color: root.textMuted
                                font.pixelSize: 11
                            }
                        }
                    }

                    MouseArea {
                        id: tileMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (modelData.tab === -1) {
                                ipc.pushClipboard("Synced from Linux SYNKRO")
                            } else {
                                view.openTab(modelData.tab)
                            }
                        }
                    }
                }
            }
        }

        // Connected Devices
        Label {
            Layout.leftMargin: 28
            text: "Devices"
            color: root.textMuted
            font.pixelSize: 13
            font.bold: true
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            visible: ipc.trustedPeers.length === 0
            implicitHeight: 68
            radius: 22
            color: root.bgCard
            Label {
                anchors.centerIn: parent
                text: "No paired devices"
                color: root.textMuted
                font.pixelSize: 13
            }
        }

        Repeater {
            model: ipc.trustedPeers
            delegate: Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 24
                Layout.rightMargin: 24
                implicitHeight: 64
                radius: 20
                color: root.bgCard

                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 12

                    Rectangle {
                        width: 10; height: 10; radius: 5
                        color: modelData.online ? root.success : root.textMuted
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Label {
                            Layout.fillWidth: true
                            text: modelData.display_name || "Device"
                            color: root.textPrimary
                            font.pixelSize: 15
                            font.bold: true
                        }
                        Label {
                            Layout.fillWidth: true
                            text: (modelData.platform || "unknown") + " • " +
                                  (modelData.online ? "Online" : "Offline") +
                                  (modelData.last_rtt_ms !== undefined && modelData.last_rtt_ms !== null
                                      ? (" • " + modelData.last_rtt_ms + "ms") : "")
                            color: root.textMuted
                            font.pixelSize: 12
                        }
                    }

                    Item { Layout.fillWidth: true }

                    SynkroButton {
                        text: "Manage"
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: view.openDevice(modelData.device_id)
                    }
                }
            }
        }

        Item { height: 20 }
    }
}
