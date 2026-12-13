import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

ScrollView {
    id: view
    contentWidth: availableWidth
    clip: true

    // 1. Deduplicate trustedPeers by device_id & prefer online peers
    function dedupedPeers() {
        var seen = {}
        var out = []
        for (var i = 0; i < ipc.trustedPeers.length; i++) {
            var p = ipc.trustedPeers[i]
            if (p.status !== "trusted") continue
            if (!seen[p.device_id]) {
                seen[p.device_id] = p
            } else if (p.online && !seen[p.device_id].online) {
                seen[p.device_id] = p
            }
        }
        for (var k in seen) out.push(seen[k])
        out.sort(function(a, b) { return (b.online ? 1 : 0) - (a.online ? 1 : 0) })
        return out
    }

    property string selectedPeerId: {
        var list = dedupedPeers()
        if (root.selectedDeviceId !== "") {
            for (var i = 0; i < list.length; i++) {
                if (list[i].device_id === root.selectedDeviceId) return root.selectedDeviceId
            }
        }
        for (var j = 0; j < list.length; j++) {
            if (list[j].online) return list[j].device_id
        }
        return list.length > 0 ? list[0].device_id : ""
    }

    function activePeer() {
        var list = dedupedPeers()
        for (var i = 0; i < list.length; i++) {
            if (list[i].device_id === view.selectedPeerId) return list[i]
        }
        return null
    }

    function targetPlatform() {
        var p = activePeer()
        var plat = p && p.platform ? p.platform.toLowerCase() : ""
        if (plat.indexOf("android") !== -1) return "android"
        if (plat.indexOf("windows") !== -1) return "windows"
        if (plat.indexOf("linux") !== -1) return "linux"
        return "unknown"
    }

    function isAndroidTarget() {
        return targetPlatform() === "android"
    }

    function isWindowsTarget() {
        return targetPlatform() === "windows"
    }

    function isDesktopTarget() {
        var t = targetPlatform()
        return t === "windows" || t === "linux"
    }

    function lastRunStatus(workflowId) {
        for (var i = 0; i < ipc.workflowRuns.length; i++) {
            var r = ipc.workflowRuns[i]
            if (r.workflow_id === workflowId) {
                return r.error ? ("Error: " + r.error) : (r.status || "completed")
            }
        }
        return "Never run"
    }

    FileDialog {
        id: quickFileDialog
        title: "Send File to Active Device"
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

        ColumnLayout {
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            spacing: 2
            Label {
                text: "Controls"
                color: root.textPrimary
                font.pixelSize: 22
                font.bold: true
            }
        }

        // Target Device Card + 4. Inline Live Telemetry Strip
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: targetCol.implicitHeight + 28
            radius: 24
            color: root.bgCard

            ColumnLayout {
                id: targetCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10

                Label {
                    text: "Target Device"
                    color: root.textPrimary
                    font.pixelSize: 14
                    font.bold: true
                }

                Label {
                    visible: dedupedPeers().length === 0
                    text: "Pair a device in the Devices tab first."
                    color: root.textMuted
                    font.pixelSize: 13
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 8
                    Repeater {
                        model: dedupedPeers()
                        delegate: SynkroButton {
                            text: (modelData.display_name || "Device") +
                                  (modelData.online ? " (Online)" : " (Offline)")
                            bgColor: view.selectedPeerId === modelData.device_id ? root.accentContainer : root.bgElevated
                            textColor: view.selectedPeerId === modelData.device_id ? root.textOnAccentContainer : root.textPrimary
                            borderWidth: view.selectedPeerId === modelData.device_id ? 1 : 0
                            borderColor: root.accent
                            onClicked: view.selectedPeerId = modelData.device_id
                        }
                    }
                }

                // Inline Live Telemetry Strip
                Rectangle {
                    Layout.fillWidth: true
                    visible: activePeer() !== null
                    implicitHeight: telemRow.implicitHeight + 16
                    radius: 16
                    color: root.bgElevated

                    RowLayout {
                        id: telemRow
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 16

                        Label {
                            property var p: activePeer()
                            text: "OS: " + (isAndroidTarget() ? "Android" : (isWindowsTarget() ? "Windows PC" : (p ? (p.platform || "unknown") : "-")))
                            color: root.accent
                            font.bold: true
                            font.pixelSize: 12
                        }
                        Label {
                            property var p: activePeer()
                            text: "Battery: " + (p && p.battery_percent !== null && p.battery_percent !== undefined
                                ? (p.battery_percent + "%" + (p.is_charging ? " (Charging)" : ""))
                                : "N/A")
                            color: root.accent
                            font.pixelSize: 12
                            font.bold: true
                        }
                        Label {
                            property var p: activePeer()
                            text: "Network: " + (p && p.network_type ? p.network_type : "local")
                            color: root.textMuted
                            font.pixelSize: 12
                        }
                        Label {
                            property var p: activePeer()
                            text: p && p.last_rtt_ms !== null && p.last_rtt_ms !== undefined
                                ? ("RTT: " + p.last_rtt_ms + "ms")
                                : ""
                            color: root.textMuted
                            font.pixelSize: 12
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
            }
        }

        // Media & Volume Card
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: mediaCol.implicitHeight + 28
            radius: 24
            color: root.bgCard

            ColumnLayout {
                id: mediaCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                Label {
                    text: "Media & Volume"
                    color: root.textPrimary
                    font.pixelSize: 15
                    font.bold: true
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 8
                    Repeater {
                        model: [
                            { label: "Previous", act: "media.control", arg: "previous" },
                            { label: "Play / Pause", act: "media.control", arg: "play_pause" },
                            { label: "Stop", act: "media.control", arg: "stop" },
                            { label: "Next", act: "media.control", arg: "next" },
                            { label: "Seek +15s", act: "media.control", arg: "seek:15000" },
                            { label: "Vol -", act: "media.volume", arg: "down" },
                            { label: "Mute", act: "media.volume", arg: "mute" },
                            { label: "Vol +", act: "media.volume", arg: "up" }
                        ]
                        delegate: SynkroButton {
                            text: modelData.label
                            enabled: view.selectedPeerId !== ""
                            bgColor: root.bgElevated
                            textColor: root.textPrimary
                            onClicked: ipc.sendRemoteAction(view.selectedPeerId, modelData.act, modelData.arg)
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Label { text: "Volume"; color: root.textMuted; font.pixelSize: 12; Layout.preferredWidth: 70 }
                    Slider {
                        id: volSlider
                        Layout.fillWidth: true
                        from: 0; to: 100; value: 50; stepSize: 5
                        enabled: view.selectedPeerId !== ""
                        onMoved: ipc.sendRemoteAction(view.selectedPeerId, "media.volume", Math.round(value).toString())
                    }
                    Label { text: Math.round(volSlider.value) + "%"; color: root.textPrimary; font.pixelSize: 12; Layout.preferredWidth: 38; horizontalAlignment: Text.AlignRight }
                }

                // 3. Brightness Slider
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Label { text: "Brightness"; color: root.textMuted; font.pixelSize: 12; Layout.preferredWidth: 70 }
                    Slider {
                        id: brightSlider
                        Layout.fillWidth: true
                        from: 5; to: 100; value: 70; stepSize: 5
                        enabled: view.selectedPeerId !== ""
                        onMoved: ipc.sendRemoteAction(view.selectedPeerId, "device.settings", "brightness:" + Math.round(value))
                    }
                    Label { text: Math.round(brightSlider.value) + "%"; color: root.textPrimary; font.pixelSize: 12; Layout.preferredWidth: 38; horizontalAlignment: Text.AlignRight }
                }
            }
        }

        // Expanded Device, Hardware, Calls & Quick Actions
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: quickCol.implicitHeight + 28
            radius: 24
            color: root.bgCard

            ColumnLayout {
                id: quickCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                Label {
                    text: "Device, Hardware & Quick Actions"
                    color: root.textPrimary
                    font.pixelSize: 15
                    font.bold: true
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 8
                    SynkroButton {
                        text: "Ring / Find"
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.accent
                        textColor: "#003828"
                        fontBold: true
                        hPad: 16
                        onClicked: ipc.sendRemoteAction(
                            view.selectedPeerId,
                            isAndroidTarget() ? "device.alert" : "device.ring",
                            isAndroidTarget() ? "ring_max" : ""
                        )
                    }
                    SynkroButton {
                        text: "Torch / Flash"
                        visible: isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.secondaryContainer
                        textColor: root.textOnAccentContainer
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "device.alert", "torch:toggle")
                    }
                    SynkroButton {
                        text: "Toggle DND"
                        visible: isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "device.settings", "dnd:toggle")
                    }
                    SynkroButton {
                        text: isWindowsTarget() ? "Lock PC" : "Lock Screen"
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "system.lock", "")
                    }
                    SynkroButton {
                        text: isWindowsTarget() ? "Sleep" : "Suspend"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "system.power", "suspend")
                    }
                    SynkroButton {
                        text: "Night Light"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "system.night_light", "toggle")
                    }
                    SynkroButton {
                        text: "Prev Desktop"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "workspace.switch", "prev")
                    }
                    SynkroButton {
                        text: "Next Desktop"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "workspace.switch", "next")
                    }
                    SynkroButton {
                        text: "Browser"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "apps.launch", "browser")
                    }
                    SynkroButton {
                        text: isWindowsTarget() ? "Explorer" : "Files"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "apps.launch", "files")
                    }
                    SynkroButton {
                        text: "Terminal"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "apps.launch", "terminal")
                    }
                    SynkroButton {
                        text: isWindowsTarget() ? "Notepad" : "Editor"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "apps.launch", "editor")
                    }
                    SynkroButton {
                        text: "Dismiss Notifs"
                        visible: isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "notifications.control", "dismiss_all")
                    }
                    SynkroButton {
                        text: "Silence Call"
                        visible: isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "telecom.control", "silence_ringer")
                    }
                    SynkroButton {
                        text: "Prev Slide"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "input.control", "slide:prev")
                    }
                    SynkroButton {
                        text: "Next Slide"
                        visible: !isAndroidTarget()
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "input.control", "slide:next")
                    }
                }

                // URL Input
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    TextField {
                        id: urlField
                        Layout.fillWidth: true
                        text: "https://"
                        placeholderText: "https://example.com"
                        color: root.textPrimary
                        background: Rectangle {
                            radius: 16; color: root.bgElevated
                            border.width: 1; border.color: root.borderSubtle
                        }
                    }
                    SynkroButton {
                        text: "Open URL"
                        enabled: view.selectedPeerId !== "" && urlField.text.indexOf("http") === 0
                        bgColor: root.secondaryContainer
                        textColor: root.textOnAccentContainer
                        onClicked: ipc.sendRemoteAction(view.selectedPeerId, "system.open_url", urlField.text.trim())
                    }
                }

                // 2. Clipboard & Quick Send Bar (directly below URL input)
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    TextField {
                        id: quickClipField
                        Layout.fillWidth: true
                        placeholderText: "Push text/link straight to clipboard..."
                        color: root.textPrimary
                        background: Rectangle {
                            radius: 16; color: root.bgElevated
                            border.width: 1; border.color: root.borderSubtle
                        }
                    }
                    SynkroButton {
                        text: "Push Clipboard"
                        enabled: quickClipField.text.trim().length > 0
                        bgColor: root.accentContainer
                        textColor: root.textOnAccentContainer
                        onClicked: {
                            ipc.pushClipboard(quickClipField.text.trim())
                            quickClipField.text = ""
                        }
                    }
                    SynkroButton {
                        text: "Send File"
                        enabled: view.selectedPeerId !== ""
                        bgColor: root.bgElevated
                        textColor: root.textPrimary
                        onClicked: quickFileDialog.open()
                    }
                }
            }
        }

        // 5. Interactive Automation Flows Card
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 24
            Layout.rightMargin: 24
            implicitHeight: flowCol.implicitHeight + 28
            radius: 24
            color: root.bgCard

            ColumnLayout {
                id: flowCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: "Automation Flows (" + ipc.workflows.length + ")"
                        color: root.textPrimary
                        font.pixelSize: 15
                        font.bold: true
                        Layout.fillWidth: true
                    }
                    SynkroButton {
                        text: "+ Sample Flow"
                        bgColor: root.secondaryContainer
                        textColor: root.textOnAccentContainer
                        vPad: 6
                        onClicked: {
                            var id = "linux-flow-" + (Date.now() % 10000)
                            var def = JSON.stringify({
                                id: id,
                                name: "Quick Clipboard Broadcast",
                                enabled: true,
                                trigger: { type: "manual", value: null },
                                conditions: [],
                                actions: [{ type: "clipboard.push", target_device_id: null, params: { text: "Flow triggered from Linux" } }],
                                cooldown_secs: 2
                            })
                            ipc.saveWorkflow(def)
                        }
                    }
                }

                Repeater {
                    model: ipc.workflows
                    delegate: Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 62
                        radius: 16
                        color: root.bgElevated
                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 10
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Label {
                                    text: modelData.name || modelData.id
                                    color: root.textPrimary
                                    font.pixelSize: 13
                                    font.bold: true
                                }
                                Label {
                                    text: "Last run: " + lastRunStatus(modelData.id)
                                    color: root.textMuted
                                    font.pixelSize: 11
                                }
                            }
                            Switch {
                                checked: modelData.enabled === true
                                onClicked: ipc.setWorkflowEnabled(modelData.id, checked)
                            }
                            SynkroButton {
                                text: "Run Now"
                                bgColor: root.accentContainer
                                textColor: root.textOnAccentContainer
                                cornerRadius: 14
                                hPad: 12
                                vPad: 6
                                onClicked: ipc.triggerWorkflow(modelData.id)
                            }
                        }
                    }
                }
            }
        }

        Item { height: 20 }
    }
}
