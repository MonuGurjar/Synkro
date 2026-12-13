import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: view
    contentWidth: availableWidth
    clip: true

    Dialog {
        id: logsDialog
        title: "Diagnostics & Security Logs"
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(root.width - 64, 760)
        height: Math.min(root.height - 80, 560)

        background: Rectangle {
            radius: 24
            color: root.bgSurface
            border.width: 1
            border.color: root.borderSubtle
        }

        header: RowLayout {
            Layout.fillWidth: true
            Label {
                text: "Diagnostics & Security Logs"
                color: root.textPrimary
                font.pixelSize: 18
                font.bold: true
                padding: 20
                Layout.fillWidth: true
            }
            SynkroButton {
                text: "Close"
                bgColor: root.bgElevated
                textColor: root.textPrimary
                Layout.rightMargin: 16
                onClicked: logsDialog.close()
            }
        }

        contentItem: ColumnLayout {
            spacing: 12

            Label {
                text: "LIVE DIAGNOSTICS (" + ipc.diagnosticLogs.length + ")"
                color: root.textMuted
                font.pixelSize: 11
                font.bold: true
                font.letterSpacing: 1
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 16
                color: root.bgCard
                border.width: 1
                border.color: root.borderSubtle

                ListView {
                    anchors.fill: parent
                    anchors.margins: 10
                    model: ipc.diagnosticLogs
                    clip: true
                    spacing: 4

                    delegate: RowLayout {
                        width: ListView.view.width
                        spacing: 10
                        Label {
                            text: modelData.timestamp
                            color: root.textMuted
                            font.family: "monospace"
                            font.pixelSize: 11
                        }
                        Label {
                            text: "[" + modelData.level.toUpperCase() + "]"
                            color: modelData.level === "error" ? root.danger : (modelData.level === "warn" ? root.warning : root.accent)
                            font.family: "monospace"
                            font.pixelSize: 11
                            Layout.preferredWidth: 64
                        }
                        Label {
                            text: modelData.message
                            color: root.textPrimary
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                }
            }

            Label {
                text: "SECURITY AUDIT LOG (" + ipc.auditEvents.length + ")"
                color: root.textMuted
                font.pixelSize: 11
                font.bold: true
                font.letterSpacing: 1
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 16
                color: root.bgCard
                border.width: 1
                border.color: root.borderSubtle

                ListView {
                    anchors.fill: parent
                    anchors.margins: 10
                    model: ipc.auditEvents
                    clip: true
                    spacing: 6

                    delegate: RowLayout {
                        width: ListView.view.width
                        spacing: 10
                        Label {
                            text: modelData.event_type
                            color: root.accent
                            font.family: "monospace"
                            font.pixelSize: 11
                            font.bold: true
                            Layout.preferredWidth: 140
                        }
                        Label {
                            text: modelData.peer_device_id ? modelData.peer_device_id.substring(0, 8) : "—"
                            color: root.textMuted
                            font.family: "monospace"
                            font.pixelSize: 11
                            Layout.preferredWidth: 72
                        }
                        Label {
                            text: modelData.details
                            color: root.textPrimary
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        width: view.availableWidth
        spacing: 16

        Item { height: 4 }

        // Header
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24

            ColumnLayout {
                spacing: 4
                Label {
                    text: "Settings & Node Info"
                    color: root.textPrimary
                    font.pixelSize: 22
                    font.bold: true
                }
                Label {
                    text: "Internet relay, daemon IPC configuration, and node identity"
                    color: root.textMuted
                    font.pixelSize: 13
                }
            }
            Item { Layout.fillWidth: true }
            SynkroButton {
                text: "Refresh"
                bgColor: root.bgElevated
                textColor: root.textPrimary
                onClicked: ipc.refreshAll()
            }
        }

        // Internet & Relay Connectivity
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: inetCol.implicitHeight + 32
            radius: 24
            color: root.bgCard

            ColumnLayout {
                id: inetCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10

                Label {
                    text: "Internet Connect (Anywhere)"
                    color: root.textPrimary
                    font.pixelSize: 15
                    font.bold: true
                }

                Label {
                    text: "UPnP External Address: " + (ipc.nodeInfo.external_addr || "Not mapped (using LAN or Relay)")
                    color: ipc.nodeInfo.external_addr ? root.accent : root.textMuted
                    font.pixelSize: 12
                    font.family: "monospace"
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    TextField {
                        id: relayField
                        Layout.fillWidth: true
                        text: ipc.nodeInfo.relay_addr || ""
                        placeholderText: "Render WSS (https://your-relay.onrender.com) or UDP host:port"
                        color: root.textPrimary
                        font.family: "monospace"
                        font.pixelSize: 12
                        background: Rectangle {
                            radius: 16
                            color: root.bgElevated
                            border.width: 1
                            border.color: root.borderSubtle
                        }
                    }

                    SynkroButton {
                        text: "Save Relay"
                        bgColor: root.accent
                        textColor: "#003828"
                        fontBold: true
                        onClicked: ipc.setRelayAddr(relayField.text)
                    }
                }
            }
        }

        // Local Node Info
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: nodeCol.implicitHeight + 32
            radius: 24
            color: root.bgCard

            ColumnLayout {
                id: nodeCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 6

                Label {
                    text: "Local Node"
                    color: root.textPrimary
                    font.pixelSize: 15
                    font.bold: true
                }
                Label {
                    text: "Name: " + (ipc.nodeInfo.display_name || "Linux Node") +
                          " • Listen: " + (ipc.nodeInfo.listen_addr || "waiting...")
                    color: root.textMuted
                    font.pixelSize: 12
                }
                Label {
                    text: "Device ID: " + (ipc.nodeInfo.device_id || "—")
                    color: root.textMuted
                    font.family: "monospace"
                    font.pixelSize: 11
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
            }
        }

        // IPC Socket Settings
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: sockCol.implicitHeight + 32
            radius: 24
            color: root.bgCard

            ColumnLayout {
                id: sockCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10

                Label {
                    text: "Daemon IPC Socket"
                    color: root.textPrimary
                    font.pixelSize: 15
                    font.bold: true
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    TextField {
                        id: sockField
                        Layout.fillWidth: true
                        text: ipc.socketPath
                        color: root.textPrimary
                        font.family: "monospace"
                        font.pixelSize: 12
                        background: Rectangle {
                            radius: 16
                            color: root.bgElevated
                            border.width: 1
                            border.color: root.borderSubtle
                        }
                    }

                    SynkroButton {
                        text: "Connect"
                        bgColor: root.secondaryContainer
                        textColor: root.textOnAccentContainer
                        fontBold: true
                        onClicked: ipc.setSocketPath(sockField.text)
                    }
                }

                Label {
                    visible: ipc.lastError !== ""
                    text: "IPC Error: " + ipc.lastError
                    color: root.danger
                    font.pixelSize: 12
                }
            }
        }

        // Simple button to open Logs only if user wants to see them
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: logBtnRow.implicitHeight + 32
            radius: 24
            color: root.bgCard

            RowLayout {
                id: logBtnRow
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: "Diagnostics & Audit Logs"
                        color: root.textPrimary
                        font.pixelSize: 15
                        font.bold: true
                    }
                    Label {
                        text: "View live mesh events and security audit trail on demand"
                        color: root.textMuted
                        font.pixelSize: 12
                    }
                }

                SynkroButton {
                    text: "View Logs"
                    bgColor: root.secondaryContainer
                    textColor: root.textOnAccentContainer
                    fontBold: true
                    hPad: 18
                    onClicked: logsDialog.open()
                }
            }
        }

        Item { height: 20 }
    }
}
