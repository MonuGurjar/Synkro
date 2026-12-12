import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

ScrollView {
    id: view
    contentWidth: availableWidth
    clip: true

    property int subTab: 0 // 0 = Files, 1 = Clipboard & Notifications
    property string selectedPeerId: {
        for (var i = 0; i < ipc.trustedPeers.length; i++) {
            var p = ipc.trustedPeers[i]
            if (p.online && p.status === "trusted") return p.device_id
        }
        return ipc.trustedPeers.length > 0 ? ipc.trustedPeers[0].device_id : ""
    }

    FileDialog {
        id: fileDialog
        title: "Choose File to Send"
        onAccepted: {
            if (view.selectedPeerId !== "") {
                ipc.sendFile(view.selectedPeerId, selectedFile.toString())
            }
        }
    }

    ColumnLayout {
        width: view.availableWidth
        spacing: 16

        Item { height: 4 }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            spacing: 12

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label {
                    text: "Files & Sync"
                    color: root.textPrimary
                    font.pixelSize: 22
                    font.bold: true
                }
            }

            // Segmented Pill
            Rectangle {
                implicitHeight: 40
                implicitWidth: segRow.implicitWidth + 8
                radius: 20
                color: root.bgCard
                RowLayout {
                    id: segRow
                    anchors.centerIn: parent
                    spacing: 4
                    SynkroButton {
                        text: "Files"
                        bgColor: view.subTab === 0 ? root.secondaryContainer : "transparent"
                        textColor: view.subTab === 0 ? root.textOnAccentContainer : root.textMuted
                        vPad: 6
                        onClicked: view.subTab = 0
                    }
                    SynkroButton {
                        text: "Clipboard & Alerts"
                        bgColor: view.subTab === 1 ? root.secondaryContainer : "transparent"
                        textColor: view.subTab === 1 ? root.textOnAccentContainer : root.textMuted
                        vPad: 6
                        onClicked: view.subTab = 1
                    }
                }
            }
        }

        // Files Sub-Tab
        ColumnLayout {
            Layout.fillWidth: true
            visible: view.subTab === 0
            spacing: 14

            Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 24
                Layout.rightMargin: 24
                implicitHeight: sendCol.implicitHeight + 28
                radius: 24
                color: root.bgCard

                ColumnLayout {
                    id: sendCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 10
                    Label {
                        text: "Send File"
                        color: root.textPrimary
                        font.pixelSize: 15
                        font.bold: true
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: ipc.trustedPeers
                            delegate: SynkroButton {
                                text: modelData.display_name || "Device"
                                bgColor: view.selectedPeerId === modelData.device_id ? root.accentContainer : root.bgElevated
                                textColor: view.selectedPeerId === modelData.device_id ? root.textOnAccentContainer : root.textPrimary
                                vPad: 6
                                onClicked: view.selectedPeerId = modelData.device_id
                            }
                        }
                    }
                    SynkroButton {
                        text: "Choose File to Send"
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.accent
                        textColor: "#003828"
                        fontBold: true
                        hPad: 18
                        onClicked: fileDialog.open()
                    }
                }
            }

            Repeater {
                model: ipc.pendingFileOffers
                delegate: Rectangle {
                    Layout.fillWidth: true
                    Layout.leftMargin: 24
                    Layout.rightMargin: 24
                    implicitHeight: 68
                    radius: 22
                    color: root.accentContainer
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        Label {
                            text: "Incoming: " + (modelData.file_name || "file")
                            color: root.textOnAccentContainer
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        SynkroButton {
                            text: "Accept"
                            bgColor: root.accent
                            textColor: "#003828"
                            fontBold: true
                            cornerRadius: 16
                            hPad: 12
                            vPad: 6
                            onClicked: ipc.acceptTransfer(modelData.transfer_id)
                        }
                        SynkroButton {
                            text: "Reject"
                            bgColor: root.dangerContainer
                            textColor: root.danger
                            cornerRadius: 16
                            hPad: 12
                            vPad: 6
                            onClicked: ipc.rejectTransfer(modelData.transfer_id)
                        }
                    }
                }
            }

            Repeater {
                model: ipc.fileTransfers
                delegate: Rectangle {
                    Layout.fillWidth: true
                    Layout.leftMargin: 24
                    Layout.rightMargin: 24
                    implicitHeight: 62
                    radius: 20
                    color: root.bgCard
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        Label {
                            text: (modelData.file_name || "file") + " (" + (modelData.direction || "") + ")"
                            color: root.textPrimary
                            Layout.fillWidth: true
                        }
                        Label {
                            text: modelData.status || ""
                            color: root.accent
                            font.pixelSize: 12
                        }
                    }
                }
            }
        }

        // Clipboard & Notifications Sub-Tab
        ColumnLayout {
            Layout.fillWidth: true
            visible: view.subTab === 1
            spacing: 14

            Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 24
                Layout.rightMargin: 24
                implicitHeight: clipCol.implicitHeight + 28
                radius: 24
                color: root.bgCard

                ColumnLayout {
                    id: clipCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 10
                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: "Auto Clipboard Sync"
                            color: root.textPrimary
                            font.pixelSize: 15
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        Switch {
                            checked: ipc.autoClipboardSync
                            onClicked: ipc.autoClipboardSync = checked
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        TextField {
                            id: clipField
                            Layout.fillWidth: true
                            placeholderText: "Type text to push to connected devices..."
                            color: root.textPrimary
                            background: Rectangle {
                                radius: 16; color: root.bgElevated
                                border.width: 1; border.color: root.borderSubtle
                            }
                        }
                        SynkroButton {
                            text: "Push"
                            enabled: clipField.text.length > 0
                            bgColor: root.accent
                            textColor: "#003828"
                            fontBold: true
                            hPad: 16
                            onClicked: {
                                ipc.pushClipboard(clipField.text)
                                clipField.text = ""
                            }
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 24
                Layout.rightMargin: 24
                implicitHeight: notifCol.implicitHeight + 28
                radius: 24
                color: root.bgCard

                ColumnLayout {
                    id: notifCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 10
                    Label {
                        text: "Send Notification to Phone"
                        color: root.textPrimary
                        font.pixelSize: 15
                        font.bold: true
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        TextField {
                            id: notifTitle
                            Layout.fillWidth: true
                            placeholderText: "Title"
                            color: root.textPrimary
                            background: Rectangle { radius: 16; color: root.bgElevated; border.width: 1; border.color: root.borderSubtle }
                        }
                        TextField {
                            id: notifBody
                            Layout.fillWidth: true
                            placeholderText: "Message"
                            color: root.textPrimary
                            background: Rectangle { radius: 16; color: root.bgElevated; border.width: 1; border.color: root.borderSubtle }
                        }
                        SynkroButton {
                            text: "Send"
                            enabled: view.selectedPeerId !== ""
                            bgColor: root.secondaryContainer
                            textColor: root.textOnAccentContainer
                            hPad: 16
                            onClicked: {
                                ipc.sendNotification(
                                    view.selectedPeerId,
                                    "SYNKRO Linux",
                                    notifTitle.text.trim() || "Linux Alert",
                                    notifBody.text.trim() || "Notification from Linux PC"
                                )
                                notifTitle.text = ""
                                notifBody.text = ""
                            }
                        }
                    }
                }
            }
        }

        Item { height: 20 }
    }
}
