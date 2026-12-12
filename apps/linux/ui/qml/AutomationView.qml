import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: page
    property int selectedWorkflowIndex: 0

    function currentParsedWorkflow() {
        if (ipc.workflows.length === 0) return null
        var idx = Math.min(Math.max(0, selectedWorkflowIndex), ipc.workflows.length - 1)
        try {
            return JSON.parse(ipc.workflows[idx].definition_json)
        } catch (e) {
            return null
        }
    }

    ScrollView {
        anchors.fill: parent
        contentWidth: availableWidth

        ColumnLayout {
            width: parent.width
            spacing: 20

            RowLayout {
                Layout.fillWidth: true
                Label {
                    text: "Synkro Flow — Visual Automation"
                    color: textPrimary
                    font.pixelSize: 22
                    font.bold: true
                    Layout.fillWidth: true
                }
                Button {
                    text: "+ New Template Flow"
                    onClicked: {
                        var id = "flow-" + Date.now()
                        var targetId = ipc.trustedPeers.length > 0 ? ipc.trustedPeers[0].device_id : null
                        var actionNode = targetId ? {
                            "id": "a1",
                            "kind": "action",
                            "node_type": "remote.action",
                            "label": "Ring Target Device",
                            "target_device_id": targetId,
                            "config": { "action_type": "device.ring", "target_arg": "" },
                            "x": 420,
                            "y": 90
                        } : {
                            "id": "a1",
                            "kind": "action",
                            "node_type": "log.audit",
                            "label": "Record Audit Log",
                            "config": { "message": "Synkro Flow executed" },
                            "x": 420,
                            "y": 90
                        }
                        var def = {
                            "schema_version": 1,
                            "id": id,
                            "name": targetId ? "Notify & Ring Peer" : "Manual Audit Flow",
                            "enabled": true,
                            "timeout_secs": 15,
                            "max_retries": 1,
                            "nodes": [
                                { "id": "t1", "kind": "trigger", "node_type": "manual", "label": "Manual Trigger", "config": {}, "x": 30, "y": 90 },
                                { "id": "c1", "kind": "condition", "node_type": "always", "label": "Always Allow", "config": {}, "x": 225, "y": 90 },
                                actionNode
                            ],
                            "edges": [
                                { "from": "t1", "to": "c1" },
                                { "from": "c1", "to": "a1" }
                            ]
                        }
                        ipc.saveWorkflow(JSON.stringify(def, null, 2))
                    }
                }
            }

            // Visual Node Graph Viewer
            Rectangle {
                Layout.fillWidth: true
                height: 240
                radius: 8
                color: bgSurface
                border.width: 1
                border.color: borderSubtle
                clip: true

                Label {
                    anchors.top: parent.top
                    anchors.left: parent.left
                    anchors.margins: 12
                    text: {
                        var wf = page.currentParsedWorkflow()
                        return wf ? ("Graph: " + wf.name + " (v" + wf.schema_version + ")") : "Select or create a workflow to inspect its node graph"
                    }
                    color: textMuted
                    font.pixelSize: 12
                    font.bold: true
                }

                Item {
                    anchors.fill: parent
                    anchors.topMargin: 28

                    Repeater {
                        model: {
                            var wf = page.currentParsedWorkflow()
                            return wf ? wf.nodes : []
                        }
                        delegate: Rectangle {
                            x: modelData.x || (index * 190 + 30)
                            y: modelData.y || 70
                            width: 165
                            height: 68
                            radius: 8
                            color: bgElevated
                            border.width: 1
                            border.color: modelData.kind === "trigger" ? accent : (modelData.kind === "condition" ? warning : "#3B82F6")

                            ColumnLayout {
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 2
                                Label {
                                    text: modelData.kind.toUpperCase()
                                    color: modelData.kind === "trigger" ? accent : (modelData.kind === "condition" ? warning : "#60A5FA")
                                    font.pixelSize: 10
                                    font.bold: true
                                }
                                Label {
                                    text: modelData.label || modelData.node_type
                                    color: textPrimary
                                    font.bold: true
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                                Label {
                                    text: modelData.node_type
                                    color: textMuted
                                    font.pixelSize: 10
                                }
                            }
                        }
                    }
                }
            }

            // Workflow List
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: wfCol.implicitHeight + 32
                radius: 8
                color: bgSurface
                border.width: 1
                border.color: borderSubtle

                ColumnLayout {
                    id: wfCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 10

                    Label { text: "Workflows"; color: textPrimary; font.pixelSize: 15; font.bold: true }
                    Label { visible: ipc.workflows.length === 0; text: "No workflows created yet."; color: textMuted }

                    Repeater {
                        model: ipc.workflows
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 56
                            radius: 6
                            color: page.selectedWorkflowIndex === index ? "#232931" : bgElevated
                            border.width: 1
                            border.color: page.selectedWorkflowIndex === index ? accent : borderSubtle

                            MouseArea {
                                anchors.fill: parent
                                onClicked: page.selectedWorkflowIndex = index
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 10
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: modelData.name; color: textPrimary; font.bold: true }
                                    Label { text: "ID: " + modelData.id + " • schema v" + modelData.schema_version; color: textMuted; font.pixelSize: 11 }
                                }
                                Switch {
                                    checked: modelData.enabled === true
                                    onToggled: ipc.setWorkflowEnabled(modelData.id, checked)
                                }
                                Button {
                                    text: "Run Now"
                                    onClicked: ipc.triggerWorkflow(modelData.id)
                                }
                                Button {
                                    text: "Delete"
                                    onClicked: ipc.deleteWorkflow(modelData.id)
                                }
                            }
                        }
                    }
                }
            }

            // Execution History
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: runCol.implicitHeight + 32
                radius: 8
                color: bgSurface
                border.width: 1
                border.color: borderSubtle

                ColumnLayout {
                    id: runCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 8

                    Label { text: "Execution History"; color: textPrimary; font.pixelSize: 15; font.bold: true }
                    Label { visible: ipc.workflowRuns.length === 0; text: "No workflow runs yet."; color: textMuted }

                    Repeater {
                        model: ipc.workflowRuns
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 50
                            radius: 6
                            color: bgElevated
                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 10
                                Label {
                                    text: modelData.status.toUpperCase()
                                    color: modelData.status === "completed" ? accent : danger
                                    font.bold: true
                                    font.pixelSize: 11
                                }
                                Label {
                                    text: modelData.workflow_id + " (" + modelData.trigger_type + ")"
                                    color: textPrimary
                                    Layout.fillWidth: true
                                }
                                Label {
                                    text: modelData.error ? modelData.error : modelData.run_id.substring(0, 8)
                                    color: textMuted
                                    font.pixelSize: 11
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
