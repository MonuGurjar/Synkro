import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: view
    contentWidth: availableWidth
    clip: true

    ColumnLayout {
        width: view.availableWidth
        spacing: 20

        // Header
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 24
            Layout.bottomMargin: 0

            ColumnLayout {
                spacing: 4
                Label {
                    text: "Nearby & Pairing"
                    color: root.textPrimary
                    font.pixelSize: 22
                    font.bold: true
                }
                Label {
                    text: "mDNS-discovered LAN peers (_synkro._udp.local.) — discovery never implies trust"
                    color: root.textMuted
                    font.pixelSize: 13
                }
            }
            Item { Layout.fillWidth: true }
            Button {
                text: "Scan / Refresh"
                background: Rectangle {
                    radius: 6
                    color: root.bgElevated
                    border.width: 1
                    border.color: root.borderSubtle
                }
                contentItem: Label {
                    text: parent.text
                    color: root.textPrimary
                    font.pixelSize: 12
                    leftPadding: 14
                    rightPadding: 14
                    topPadding: 6
                    bottomPadding: 6
                }
                onClicked: ipc.refreshAll()
            }
        }

        // Active Outgoing Pairing Card
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            visible: ipc.outgoingPairing && ipc.outgoingPairing.session_id !== undefined
            implicitHeight: visible ? outCol.implicitHeight + 28 : 0
            radius: 8
            color: "#142720"
            border.width: 1
            border.color: root.accent

            ColumnLayout {
                id: outCol
                anchors.fill: parent
                anchors.margins: 14
                spacing: 6

                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: "PAIRING IN PROGRESS"
                        color: root.accent
                        font.pixelSize: 11
                        font.bold: true
                        font.letterSpacing: 1
                    }
                    Item { Layout.fillWidth: true }
                    Button {
                        text: "Dismiss"
                        flat: true
                        contentItem: Label { text: parent.text; color: root.textMuted; font.pixelSize: 11 }
                        onClicked: ipc.clearOutgoingPairing()
                    }
                }
                Label {
                    text: "Verification Short Code: " + (ipc.outgoingPairing.short_code || "")
                    color: root.textPrimary
                    font.family: "monospace"
                    font.pixelSize: 20
                    font.bold: true
                }
                Label {
                    text: "Session " + (ipc.outgoingPairing.session_id || "") + " · Confirm this 6-digit code on the target device."
                    color: root.textMuted
                    font.pixelSize: 12
                }
            }
        }

        // Manual IP:Port Pairing Card
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: manualCol.implicitHeight + 28
            radius: 8
            color: root.bgSurface
            border.width: 1
            border.color: root.borderSubtle

            ColumnLayout {
                id: manualCol
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                Label {
                    text: "PAIR BY ADDRESS"
                    color: root.textMuted
                    font.pixelSize: 11
                    font.bold: true
                    font.letterSpacing: 1
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    TextField {
                        id: manualAddrField
                        Layout.fillWidth: true
                        placeholderText: "e.g. 192.168.1.42:51002 or 127.0.0.1:51002"
                        color: root.textPrimary
                        placeholderTextColor: "#64748B"
                        font.family: "monospace"
                        font.pixelSize: 13
                        background: Rectangle {
                            radius: 6
                            color: root.bgRoot
                            border.width: 1
                            border.color: manualAddrField.activeFocus ? root.accent : root.borderSubtle
                        }
                        onAccepted: {
                            if (text.trim() !== "") {
                                ipc.pairWithAddr(text)
                            }
                        }
                    }

                    Button {
                        text: "Pair"
                        enabled: ipc.connected && manualAddrField.text.trim() !== ""
                        background: Rectangle {
                            radius: 6
                            color: parent.enabled ? root.accent : root.bgElevated
                        }
                        contentItem: Label {
                            text: parent.text
                            color: parent.enabled ? "#061510" : root.textMuted
                            font.bold: true
                            font.pixelSize: 12
                            leftPadding: 16
                            rightPadding: 16
                            topPadding: 8
                            bottomPadding: 8
                        }
                        onClicked: ipc.pairWithAddr(manualAddrField.text)
                    }
                }
            }
        }

        // Discovered Peers List
        ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            Layout.bottomMargin: 24
            spacing: 10

            Label {
                text: "DISCOVERED PEERS (" + ipc.discoveredPeers.length + ")"
                color: root.textMuted
                font.pixelSize: 11
                font.bold: true
                font.letterSpacing: 1
            }

            Rectangle {
                Layout.fillWidth: true
                visible: ipc.discoveredPeers.length === 0
                implicitHeight: 96
                radius: 8
                color: root.bgSurface
                border.width: 1
                border.color: root.borderSubtle

                Label {
                    anchors.centerIn: parent
                    text: "No nearby SYNKRO nodes discovered on LAN yet."
                    color: root.textMuted
                    font.pixelSize: 13
                }
            }

            Repeater {
                model: ipc.discoveredPeers
                delegate: Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 72
                    radius: 8
                    color: root.bgSurface
                    border.width: 1
                    border.color: root.borderSubtle

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 16
                        anchors.rightMargin: 16
                        spacing: 14

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                text: modelData.display_name + " (" + modelData.platform + ")"
                                color: root.textPrimary
                                font.pixelSize: 14
                                font.bold: true
                            }
                            Label {
                                text: modelData.short_id + " · SKP v" + modelData.protocol_version + " · " + (modelData.addrs && modelData.addrs.length > 0 ? modelData.addrs[0] : "no address")
                                color: root.textMuted
                                font.family: "monospace"
                                font.pixelSize: 11
                            }
                        }

                        Button {
                            text: "Pair"
                            enabled: modelData.addrs && modelData.addrs.length > 0
                            background: Rectangle {
                                radius: 6
                                color: parent.enabled ? root.accent : root.bgElevated
                            }
                            contentItem: Label {
                                text: parent.text
                                color: parent.enabled ? "#061510" : root.textMuted
                                font.bold: true
                                font.pixelSize: 12
                                leftPadding: 16
                                rightPadding: 16
                                topPadding: 6
                                bottomPadding: 6
                            }
                            onClicked: ipc.pairWithAddr(modelData.addrs[0])
                        }
                    }
                }
            }
        }
    }
}
