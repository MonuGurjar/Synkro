import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: view
    contentWidth: availableWidth
    clip: true

    property string selectedDeviceId: ""
    signal selectDevice(string deviceId)
    signal openControls(string deviceId)

    function availableNearbyPeers() {
        var trustedIds = {}
        for (var i = 0; i < ipc.trustedPeers.length; i++) {
            if (ipc.trustedPeers[i].status === "trusted") {
                trustedIds[ipc.trustedPeers[i].device_id] = true
            }
        }
        var out = []
        for (var j = 0; j < ipc.discoveredPeers.length; j++) {
            var d = ipc.discoveredPeers[j]
            if (!trustedIds[d.device_id]) {
                out.push(d)
            }
        }
        return out
    }

    function selectedPeer() {
        for (var i = 0; i < ipc.trustedPeers.length; i++) {
            if (ipc.trustedPeers[i].device_id === view.selectedDeviceId) {
                return ipc.trustedPeers[i]
            }
        }
        return null
    }

    ColumnLayout {
        width: view.availableWidth
        spacing: 12

        Item { height: 2 }

        // Header
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            Label {
                text: "Devices"
                color: root.textPrimary
                font.pixelSize: 22
                font.bold: true
            }
            Item { Layout.fillWidth: true }
            SynkroButton {
                text: "Scan"
                bgColor: root.secondaryContainer
                textColor: root.textOnAccentContainer
                fontBold: true
                hPad: 16
                onClicked: ipc.refreshAll()
            }
        }

        // Section 1: Connected & Paired
        Label {
            Layout.leftMargin: 28
            text: "Connected & Paired (" + ipc.trustedPeers.length + ")"
            color: root.textPrimary
            font.pixelSize: 15
            font.bold: true
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            visible: ipc.trustedPeers.length === 0
            implicitHeight: 68
            radius: 24
            color: root.bgCard
            Label {
                anchors.centerIn: parent
                text: "No paired devices yet."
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
                implicitHeight: peerCol.implicitHeight + 28
                radius: 24
                color: modelData.online ? Qt.rgba(0, 0.32, 0.23, 0.45) : root.bgCard
                border.width: view.selectedDeviceId === modelData.device_id ? 2 : 0
                border.color: root.accent

                ColumnLayout {
                    id: peerCol
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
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
                                      (modelData.online ? "Connected" : "Offline")
                                color: root.textMuted
                                font.pixelSize: 12
                            }
                        }

                        Item { Layout.fillWidth: true }

                        SynkroButton {
                            text: "Controls"
                            enabled: modelData.online
                            bgColor: enabled ? root.accent : root.bgElevated
                            textColor: enabled ? "#003828" : root.textMuted
                            fontBold: true
                            vPad: 6
                            onClicked: view.openControls(modelData.device_id)
                        }

                        SynkroButton {
                            text: view.selectedDeviceId === modelData.device_id ? "Hide" : "Permissions"
                            bgColor: root.bgElevated
                            textColor: root.textPrimary
                            vPad: 6
                            onClicked: view.selectDevice(
                                view.selectedDeviceId === modelData.device_id ? "" : modelData.device_id
                            )
                        }

                        SynkroButton {
                            text: "Delete"
                            bgColor: root.dangerContainer
                            textColor: root.danger
                            fontBold: true
                            vPad: 6
                            onClicked: ipc.revokePeer(modelData.device_id, "deleted via Linux UI")
                        }
                    }

                    // Inline Permissions & Policy Panel when selected
                    ColumnLayout {
                        Layout.fillWidth: true
                        visible: view.selectedDeviceId === modelData.device_id
                        spacing: 8

                        RowLayout {
                            spacing: 16
                            CheckBox {
                                text: "Clipboard Sync"
                                checked: modelData.clipboard_sync_enabled === true
                                onClicked: ipc.setDevicePolicy(modelData.device_id, checked, modelData.notification_sync_enabled === true)
                            }
                            CheckBox {
                                text: "Notification Mirroring"
                                checked: modelData.notification_sync_enabled === true
                                onClicked: ipc.setDevicePolicy(modelData.device_id, modelData.clipboard_sync_enabled === true, checked)
                            }
                            Item { Layout.fillWidth: true }
                            SynkroButton {
                                text: "Ping"
                                enabled: modelData.online
                                bgColor: root.bgElevated
                                textColor: root.textPrimary
                                cornerRadius: 16
                                hPad: 12
                                vPad: 6
                                onClicked: ipc.pingPeer(modelData.device_id)
                            }
                            SynkroButton {
                                text: "Revoke"
                                bgColor: root.dangerContainer
                                textColor: root.danger
                                cornerRadius: 16
                                hPad: 12
                                vPad: 6
                                onClicked: {
                                    ipc.revokePeer(modelData.device_id)
                                    view.selectDevice("")
                                }
                            }
                        }

                        // Remote Internet Endpoint (DDNS / Tailscale / Port-Forwarded IP)
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            TextField {
                                id: remoteEpField
                                Layout.fillWidth: true
                                text: modelData.remote_endpoint || ""
                                placeholderText: "Internet endpoint (e.g. home.duckdns.org:51001 or 100.x.y.z:51001)"
                                color: root.textPrimary
                                font.pixelSize: 12
                                background: Rectangle {
                                    radius: 14
                                    color: root.bgElevated
                                    border.width: 1
                                    border.color: root.borderSubtle
                                }
                            }
                            SynkroButton {
                                text: "Save Endpoint"
                                bgColor: root.secondaryContainer
                                textColor: root.textOnAccentContainer
                                cornerRadius: 14
                                hPad: 12
                                vPad: 6
                                onClicked: ipc.setPeerRemoteEndpoint(modelData.device_id, remoteEpField.text)
                            }
                            SynkroButton {
                                text: "Connect Relay"
                                visible: !modelData.online && (ipc.nodeInfo.relay_addr || "") !== ""
                                bgColor: root.accentContainer
                                textColor: root.textOnAccentContainer
                                cornerRadius: 14
                                hPad: 12
                                vPad: 6
                                onClicked: ipc.connectViaRelay(modelData.device_id)
                            }
                        }
                    }
                }
            }
        }

        // Section 2: Available Nearby (excluding already paired)
        Label {
            Layout.leftMargin: 28
            text: "Available Nearby (" + availableNearbyPeers().length + ")"
            color: root.textPrimary
            font.pixelSize: 15
            font.bold: true
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            visible: availableNearbyPeers().length === 0
            implicitHeight: 68
            radius: 24
            color: root.bgCard
            Label {
                anchors.centerIn: parent
                text: "No new unpaired devices found nearby."
                color: root.textMuted
                font.pixelSize: 13
            }
        }

        Repeater {
            model: availableNearbyPeers()
            delegate: Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 24
                Layout.rightMargin: 24
                implicitHeight: 72
                radius: 24
                color: root.bgCard

                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 12

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Label {
                            text: modelData.display_name || "Nearby Device"
                            color: root.textPrimary
                            font.pixelSize: 15
                            font.bold: true
                        }
                        Label {
                            text: (modelData.platform || "unknown") + " • " +
                                  (modelData.addrs && modelData.addrs.length > 0 ? modelData.addrs[0] : "resolving...")
                            color: root.textMuted
                            font.pixelSize: 12
                        }
                    }

                    SynkroButton {
                        text: "Pair"
                        enabled: modelData.addrs && modelData.addrs.length > 0
                        bgColor: root.accent
                        textColor: "#003828"
                        fontBold: true
                        hPad: 18
                        onClicked: ipc.pairWithAddr(modelData.addrs[0])
                    }
                }
            }
        }

        // Manual IP Pair Card
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: 96
            radius: 24
            color: root.bgCard

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 8

                Label {
                    text: "Pair by IP or Hostname"
                    color: root.textPrimary
                    font.pixelSize: 14
                    font.bold: true
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    TextField {
                        id: ipField
                        Layout.fillWidth: true
                        placeholderText: "192.168.1.50:51001 or host:51001"
                        color: root.textPrimary
                        background: Rectangle {
                            radius: 16
                            color: root.bgElevated
                            border.width: 1
                            border.color: root.borderSubtle
                        }
                    }
                    SynkroButton {
                        text: "Pair"
                        enabled: ipField.text.trim().length > 0
                        bgColor: root.accent
                        textColor: "#003828"
                        fontBold: true
                        hPad: 18
                        onClicked: {
                            var addr = ipField.text.trim()
                            if (addr.indexOf(":") === -1) addr += ":51001"
                            ipc.pairWithAddr(addr)
                        }
                    }
                }
            }
        }

        Item { height: 20 }
    }
}
