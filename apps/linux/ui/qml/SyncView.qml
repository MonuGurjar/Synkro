import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: page

    ScrollView {
        anchors.fill: parent
        contentWidth: availableWidth

        ColumnLayout {
            width: parent.width
            spacing: 20

            Label {
                text: "Clipboard & Notifications"
                color: textPrimary
                font.pixelSize: 22
                font.bold: true
            }

            // Clipboard Card
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: clipCol.implicitHeight + 32
                radius: 8
                color: bgSurface
                border.width: 1
                border.color: borderSubtle

                ColumnLayout {
                    id: clipCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: "Clipboard Synchronization"
                            color: textPrimary
                            font.pixelSize: 15
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        Switch {
                            text: "Auto-sync local clipboard"
                            checked: ipc.autoClipboardSync
                            onToggled: ipc.autoClipboardSync = checked
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        TextField {
                            id: clipTextField
                            Layout.fillWidth: true
                            placeholderText: "Type text to push to enabled peers..."
                            color: textPrimary
                            background: Rectangle {
                                radius: 6
                                color: bgElevated
                                border.width: 1
                                border.color: borderSubtle
                            }
                        }
                        Button {
                            text: "Push Clipboard"
                            enabled: clipTextField.text.length > 0
                            onClicked: {
                                ipc.pushClipboard(clipTextField.text)
                                clipTextField.clear()
                            }
                        }
                    }

                    Label {
                        text: "Per-Device Opt-In Policies"
                        color: textMuted
                        font.pixelSize: 12
                        font.bold: true
                    }

                    Repeater {
                        model: ipc.trustedPeers
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 48
                            radius: 6
                            color: bgElevated
                            border.width: 1
                            border.color: borderSubtle

                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 12
                                Label {
                                    text: modelData.display_name + " (" + modelData.short_id + ")"
                                    color: textPrimary
                                    Layout.fillWidth: true
                                }
                                CheckBox {
                                    text: "Clipboard Sync"
                                    checked: modelData.clipboard_sync_enabled === true
                                    onToggled: ipc.setDevicePolicy(modelData.device_id, checked, modelData.notification_sync_enabled === true)
                                }
                                CheckBox {
                                    text: "Notifications"
                                    checked: modelData.notification_sync_enabled === true
                                    onToggled: ipc.setDevicePolicy(modelData.device_id, modelData.clipboard_sync_enabled === true, checked)
                                }
                            }
                        }
                    }

                    Label {
                        text: "Recent Clipboard Events"
                        color: textMuted
                        font.pixelSize: 12
                        font.bold: true
                    }

                    Repeater {
                        model: ipc.clipboardEvents
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 42
                            radius: 6
                            color: bgElevated
                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 10
                                Label {
                                    text: modelData.direction.toUpperCase()
                                    color: modelData.direction === "incoming" ? accent : textMuted
                                    font.pixelSize: 11
                                    font.bold: true
                                }
                                Label {
                                    text: modelData.text
                                    color: textPrimary
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                                Button {
                                    text: "Copy"
                                    onClicked: ipc.copyToClipboard(modelData.text)
                                }
                            }
                        }
                    }
                }
            }

            // Notifications Card
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: notifCol.implicitHeight + 32
                radius: 8
                color: bgSurface
                border.width: 1
                border.color: borderSubtle

                ColumnLayout {
                    id: notifCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 12

                    Label {
                        text: "Notifications Feed & Test Sender"
                        color: textPrimary
                        font.pixelSize: 15
                        font.bold: true
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        ComboBox {
                            id: notifPeerCombo
                            Layout.preferredWidth: 180
                            model: ipc.trustedPeers
                            textRole: "display_name"
                        }
                        TextField {
                            id: notifTitle
                            Layout.preferredWidth: 160
                            placeholderText: "Title"
                            color: textPrimary
                            background: Rectangle { radius: 6; color: bgElevated; border.width: 1; border.color: borderSubtle }
                        }
                        TextField {
                            id: notifBody
                            Layout.fillWidth: true
                            placeholderText: "Notification message..."
                            color: textPrimary
                            background: Rectangle { radius: 6; color: bgElevated; border.width: 1; border.color: borderSubtle }
                        }
                        Button {
                            text: "Send"
                            enabled: ipc.trustedPeers.length > 0 && notifBody.text.length > 0
                            onClicked: {
                                var pid = ipc.trustedPeers[Math.max(0, notifPeerCombo.currentIndex)].device_id
                                ipc.sendNotification(pid, "SYNKRO Desktop", notifTitle.text.length > 0 ? notifTitle.text : "SYNKRO", notifBody.text)
                                notifBody.clear()
                            }
                        }
                    }

                    Repeater {
                        model: ipc.notificationEvents
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 54
                            radius: 6
                            color: bgElevated
                            ColumnLayout {
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 2
                                Label {
                                    text: "[" + modelData.app_name + "] " + modelData.title
                                    color: accent
                                    font.bold: true
                                    font.pixelSize: 12
                                }
                                Label {
                                    text: modelData.body
                                    color: textPrimary
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
