use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use synkro_control::ControlManager;
use synkro_core::{now_unix_secs, DeviceId, Platform, Result, SynkroError};
use synkro_events::{EventBus, NodeEvent};
use synkro_files::FileTransferManager;
use synkro_network::{BoxFuture, InboundPayloadHandler, NetworkNode};
use synkro_protocol::v1;
use synkro_security::SecurityManager;
use synkro_storage::{Storage, WorkflowDefinitionRecord, WorkflowRunRecord};
use synkro_sync::SyncManager;
use uuid::Uuid;

pub const WORKFLOW_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowNode {
    pub id: String,
    /// "trigger", "condition", or "action"
    pub kind: String,
    /// e.g. "device.connected", "clipboard.changed", "file.received", "battery.low", "manual",
    /// "peer_online", "battery_below", "text_contains", "remote.action", "send.notification", "clipboard.push", "log.audit"
    pub node_type: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub target_device_id: Option<String>,
    #[serde(default)]
    pub config: serde_json::Value,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowEdge {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDefinition {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    pub nodes: Vec<WorkflowNode>,
    pub edges: Vec<WorkflowEdge>,
}

fn default_timeout_secs() -> u64 {
    15
}

fn default_max_retries() -> u32 {
    1
}

/// Validates workflow schema version, node types, edge references, and acyclic topology.
pub fn validate_workflow(def: &WorkflowDefinition) -> Result<()> {
    if def.schema_version != WORKFLOW_SCHEMA_VERSION {
        return Err(SynkroError::Protocol(format!(
            "unsupported workflow schema_version {} (expected {WORKFLOW_SCHEMA_VERSION})",
            def.schema_version
        )));
    }
    if def.id.trim().is_empty() || def.name.trim().is_empty() {
        return Err(SynkroError::Protocol(
            "workflow id and name must be non-empty".into(),
        ));
    }

    let mut node_map: HashMap<&str, &WorkflowNode> = HashMap::new();
    let mut trigger_count = 0usize;
    let mut action_count = 0usize;

    for node in &def.nodes {
        if node.id.trim().is_empty() {
            return Err(SynkroError::Protocol("node id cannot be empty".into()));
        }
        if node_map.insert(node.id.as_str(), node).is_some() {
            return Err(SynkroError::Protocol(format!(
                "duplicate node id '{}'",
                node.id
            )));
        }
        match node.kind.as_str() {
            "trigger" => {
                trigger_count += 1;
                match node.node_type.as_str() {
                    "device.connected" | "clipboard.changed" | "file.received" | "battery.low"
                    | "manual" => {}
                    other => {
                        return Err(SynkroError::Protocol(format!(
                            "unsupported trigger type '{other}'"
                        )));
                    }
                }
            }
            "condition" => match node.node_type.as_str() {
                "peer_online" | "battery_above" | "battery_below" | "text_contains" | "always" => {}
                other => {
                    return Err(SynkroError::Protocol(format!(
                        "unsupported condition type '{other}'"
                    )));
                }
            },
            "action" => {
                action_count += 1;
                match node.node_type.as_str() {
                    "remote.action" | "send.notification" | "clipboard.push" | "log.audit" => {}
                    other => {
                        return Err(SynkroError::Protocol(format!(
                            "unsupported action type '{other}'"
                        )));
                    }
                }
            }
            other => {
                return Err(SynkroError::Protocol(format!(
                    "unsupported node kind '{other}'"
                )));
            }
        }
    }

    if trigger_count == 0 {
        return Err(SynkroError::Protocol(
            "workflow must contain at least one trigger node".into(),
        ));
    }
    if action_count == 0 {
        return Err(SynkroError::Protocol(
            "workflow must contain at least one action node".into(),
        ));
    }

    // Validate edges and detect cycles using Kahn's topological sort
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut indegree: HashMap<&str, usize> = node_map.keys().map(|&k| (k, 0)).collect();
    for edge in &def.edges {
        if !node_map.contains_key(edge.from.as_str()) {
            return Err(SynkroError::Protocol(format!(
                "edge references unknown source node '{}'",
                edge.from
            )));
        }
        if !node_map.contains_key(edge.to.as_str()) {
            return Err(SynkroError::Protocol(format!(
                "edge references unknown target node '{}'",
                edge.to
            )));
        }
        adj.entry(edge.from.as_str())
            .or_default()
            .push(edge.to.as_str());
        *indegree.entry(edge.to.as_str()).or_insert(0) += 1;
    }

    let mut queue: VecDeque<&str> = indegree
        .iter()
        .filter_map(|(&k, &deg)| if deg == 0 { Some(k) } else { None })
        .collect();
    let mut visited = 0usize;
    while let Some(u) = queue.pop_front() {
        visited += 1;
        if let Some(neighbors) = adj.get(u) {
            for &v in neighbors {
                if let Some(deg) = indegree.get_mut(v) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(v);
                    }
                }
            }
        }
    }
    if visited != node_map.len() {
        return Err(SynkroError::Protocol(
            "workflow graph contains a cycle".into(),
        ));
    }

    Ok(())
}

pub struct WorkflowEngine {
    storage: Arc<Storage>,
    events: EventBus,
    node: Arc<NetworkNode>,
    sync: Arc<SyncManager>,
    control: Arc<ControlManager>,
}

impl WorkflowEngine {
    pub fn new(
        storage: Arc<Storage>,
        events: EventBus,
        node: Arc<NetworkNode>,
        sync: Arc<SyncManager>,
        control: Arc<ControlManager>,
    ) -> Arc<Self> {
        Arc::new(Self {
            storage,
            events,
            node,
            sync,
            control,
        })
    }

    pub fn save_workflow(&self, def: &WorkflowDefinition) -> Result<WorkflowDefinitionRecord> {
        validate_workflow(def)?;
        let json = serde_json::to_string_pretty(def)
            .map_err(|e| SynkroError::Protocol(format!("serialize workflow failed: {e}")))?;
        let now = now_unix_secs();
        let existing = self.storage.get_workflow_definition(&def.id)?;
        let rec = WorkflowDefinitionRecord {
            id: def.id.clone(),
            name: def.name.clone(),
            schema_version: def.schema_version,
            enabled: def.enabled,
            definition_json: json,
            created_at: existing.map(|r| r.created_at).unwrap_or(now),
            updated_at: now,
        };
        self.storage.upsert_workflow_definition(&rec)?;
        Ok(rec)
    }

    pub fn save_workflow_json(&self, raw_json: &str) -> Result<WorkflowDefinitionRecord> {
        let def: WorkflowDefinition = serde_json::from_str(raw_json)
            .map_err(|e| SynkroError::Protocol(format!("invalid workflow JSON: {e}")))?;
        self.save_workflow(&def)
    }

    pub fn set_enabled(&self, workflow_id: &str, enabled: bool) -> Result<bool> {
        if enabled {
            let rec = self
                .storage
                .get_workflow_definition(workflow_id)?
                .ok_or_else(|| SynkroError::Protocol("workflow not found".into()))?;
            let def: WorkflowDefinition = serde_json::from_str(&rec.definition_json)
                .map_err(|e| SynkroError::Protocol(format!("corrupt workflow JSON: {e}")))?;
            validate_workflow(&def)?;
        }
        self.storage.set_workflow_enabled(workflow_id, enabled)
    }

    pub fn delete_workflow(&self, workflow_id: &str) -> Result<bool> {
        self.storage.delete_workflow_definition(workflow_id)
    }

    pub fn list_workflows(&self) -> Result<Vec<WorkflowDefinitionRecord>> {
        self.storage.list_workflow_definitions()
    }

    pub fn list_runs(&self, limit: usize) -> Result<Vec<WorkflowRunRecord>> {
        self.storage.list_workflow_runs(limit)
    }

    /// Manually triggers a workflow by ID.
    pub async fn trigger_manual(&self, workflow_id: &str) -> Result<WorkflowRunRecord> {
        let rec = self
            .storage
            .get_workflow_definition(workflow_id)?
            .ok_or_else(|| SynkroError::Protocol("workflow not found".into()))?;
        let def: WorkflowDefinition = serde_json::from_str(&rec.definition_json)
            .map_err(|e| SynkroError::Protocol(format!("invalid workflow JSON: {e}")))?;
        self.execute_workflow(&def, "manual", serde_json::json!({}))
            .await
    }

    /// Evaluates and executes all enabled workflows matching `trigger_type`.
    pub async fn dispatch_trigger(
        &self,
        trigger_type: &str,
        context: serde_json::Value,
    ) -> Result<()> {
        let defs = self.storage.list_workflow_definitions()?;
        for rec in defs {
            if !rec.enabled {
                continue;
            }
            let Ok(def) = serde_json::from_str::<WorkflowDefinition>(&rec.definition_json) else {
                continue;
            };
            let matches_trigger = def
                .nodes
                .iter()
                .any(|n| n.kind == "trigger" && n.node_type == trigger_type);
            if matches_trigger {
                let _ = self
                    .execute_workflow(&def, trigger_type, context.clone())
                    .await;
            }
        }
        Ok(())
    }

    async fn execute_workflow(
        &self,
        def: &WorkflowDefinition,
        trigger_type: &str,
        context: serde_json::Value,
    ) -> Result<WorkflowRunRecord> {
        validate_workflow(def)?;
        let run_id = Uuid::new_v4().to_string();
        let started_at = now_unix_secs();
        let mut logs: Vec<String> = vec![format!(
            "run {run_id} started for '{}' (trigger={trigger_type})",
            def.name
        )];

        let mut run = WorkflowRunRecord {
            run_id: run_id.clone(),
            workflow_id: def.id.clone(),
            trigger_type: trigger_type.to_string(),
            status: "running".into(),
            started_at,
            finished_at: None,
            log_json: serde_json::to_string(&logs).unwrap_or_else(|_| "[]".into()),
            error: None,
        };
        let _ = self.storage.upsert_workflow_run(&run);
        self.events.publish(NodeEvent::WorkflowRunUpdated {
            run_id: run_id.clone(),
            workflow_id: def.id.clone(),
            status: "running".into(),
            error: None,
        });

        let timeout = Duration::from_secs(def.timeout_secs.clamp(1, 120));
        let exec_res = tokio::time::timeout(
            timeout,
            self.run_graph(def, trigger_type, &context, &mut logs),
        )
        .await;

        let (status, error) = match exec_res {
            Ok(Ok(())) => ("completed".to_string(), None),
            Ok(Err(e)) => ("failed".to_string(), Some(e.to_string())),
            Err(_) => (
                "timed_out".to_string(),
                Some(format!("workflow timed out after {}s", timeout.as_secs())),
            ),
        };

        run.status = status.clone();
        run.finished_at = Some(now_unix_secs());
        run.log_json = serde_json::to_string(&logs).unwrap_or_else(|_| "[]".into());
        run.error = error.clone();
        let _ = self.storage.upsert_workflow_run(&run);

        self.events.publish(NodeEvent::WorkflowRunUpdated {
            run_id,
            workflow_id: def.id.clone(),
            status,
            error,
        });
        Ok(run)
    }

    async fn run_graph(
        &self,
        def: &WorkflowDefinition,
        trigger_type: &str,
        context: &serde_json::Value,
        logs: &mut Vec<String>,
    ) -> Result<()> {
        let node_map: HashMap<&str, &WorkflowNode> =
            def.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
        for edge in &def.edges {
            adj.entry(edge.from.as_str())
                .or_default()
                .push(edge.to.as_str());
        }

        // BFS from matching trigger nodes (or all trigger nodes if manual)
        let mut queue: VecDeque<&str> = VecDeque::new();
        let mut visited: HashSet<&str> = HashSet::new();
        for node in &def.nodes {
            if node.kind == "trigger"
                && (trigger_type == "manual" || node.node_type == trigger_type)
            {
                queue.push_back(node.id.as_str());
                visited.insert(node.id.as_str());
            }
        }

        while let Some(nid) = queue.pop_front() {
            let Some(node) = node_map.get(nid) else {
                continue;
            };
            let proceed = match node.kind.as_str() {
                "trigger" => {
                    logs.push(format!("trigger '{}' fired", node.node_type));
                    true
                }
                "condition" => {
                    let ok = self.eval_condition(node, context).await;
                    logs.push(format!("condition '{}' -> {}", node.node_type, ok));
                    ok
                }
                "action" => {
                    let mut attempts = 0;
                    let max_attempts = def.max_retries.saturating_add(1).min(4);
                    let mut last_err = None;
                    while attempts < max_attempts {
                        attempts += 1;
                        match self.exec_action(node, context).await {
                            Ok(msg) => {
                                logs.push(format!(
                                    "action '{}' succeeded (attempt {attempts}): {msg}",
                                    node.node_type
                                ));
                                last_err = None;
                                break;
                            }
                            Err(e) => {
                                logs.push(format!(
                                    "action '{}' failed (attempt {attempts}): {e}",
                                    node.node_type
                                ));
                                last_err = Some(e);
                            }
                        }
                    }
                    if let Some(err) = last_err {
                        return Err(err);
                    }
                    true
                }
                _ => false,
            };

            if proceed {
                if let Some(nexts) = adj.get(nid) {
                    for &next_id in nexts {
                        if visited.insert(next_id) {
                            queue.push_back(next_id);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    async fn eval_condition(&self, node: &WorkflowNode, context: &serde_json::Value) -> bool {
        match node.node_type.as_str() {
            "always" => true,
            "peer_online" => {
                let Some(ref target) = node.target_device_id else {
                    return false;
                };
                let Ok(pid) = DeviceId::parse(target) else {
                    return false;
                };
                self.node.is_peer_connected(&pid).await
            }
            "text_contains" => {
                let needle = node
                    .config
                    .get("contains")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let hay = context.get("text").and_then(|v| v.as_str()).unwrap_or("");
                hay.contains(needle)
            }
            "battery_below" => {
                let threshold = node
                    .config
                    .get("threshold")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(20);
                let level = context
                    .get("battery_percent")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(100);
                level >= 0 && level <= threshold
            }
            "battery_above" => {
                let threshold = node
                    .config
                    .get("threshold")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(50);
                let level = context
                    .get("battery_percent")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                level >= threshold
            }
            _ => false,
        }
    }

    async fn exec_action(
        &self,
        node: &WorkflowNode,
        _context: &serde_json::Value,
    ) -> Result<String> {
        match node.node_type.as_str() {
            "log.audit" => {
                let msg = node
                    .config
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("workflow audit action");
                self.storage
                    .record_audit_event("workflow_action", None, msg)?;
                Ok(msg.to_string())
            }
            "clipboard.push" => {
                let text = node
                    .config
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let id = self.sync.push_clipboard(text).await?;
                Ok(format!("pushed clipboard update {id}"))
            }
            "send.notification" => {
                let title = node
                    .config
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Synkro Flow");
                let body = node
                    .config
                    .get("body")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Workflow triggered");
                if let Some(ref target) = node.target_device_id {
                    let pid = DeviceId::parse(target)?;
                    self.sync
                        .send_notification_to_peer(&pid, "Synkro Flow", title, body)
                        .await?;
                } else {
                    self.sync
                        .broadcast_notification("Synkro Flow", title, body)
                        .await?;
                }
                Ok("notification sent".into())
            }
            "remote.action" => {
                let target = node.target_device_id.as_deref().ok_or_else(|| {
                    SynkroError::Protocol("remote.action requires target_device_id".into())
                })?;
                let pid = DeviceId::parse(target)?;
                let action_type = node
                    .config
                    .get("action_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("device.ring");
                let target_arg = node
                    .config
                    .get("target_arg")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let (ok, msg) = self
                    .control
                    .send_remote_action(&pid, action_type, target_arg)
                    .await?;
                if ok {
                    Ok(msg)
                } else {
                    Err(SynkroError::Protocol(msg))
                }
            }
            other => Err(SynkroError::Protocol(format!(
                "unsupported action '{other}'"
            ))),
        }
    }
}

/// Unified bundle of SYNKRO Stage 5-8 managers + inbound SKP payload dispatcher.
pub struct SynkroServices {
    pub files: Arc<FileTransferManager>,
    pub sync: Arc<SyncManager>,
    pub control: Arc<ControlManager>,
    pub automation: Arc<WorkflowEngine>,
}

impl SynkroServices {
    pub fn new(
        local_device_id: DeviceId,
        local_platform: Platform,
        download_dir: PathBuf,
        storage: Arc<Storage>,
        security: Arc<SecurityManager>,
        events: EventBus,
        node: Arc<NetworkNode>,
    ) -> Arc<Self> {
        let files = FileTransferManager::new(
            download_dir,
            storage.clone(),
            security.clone(),
            events.clone(),
            node.clone(),
        );
        let sync = SyncManager::new(
            local_device_id,
            local_platform,
            storage.clone(),
            security.clone(),
            events.clone(),
            node.clone(),
        );
        let control = ControlManager::new(storage.clone(), security, events.clone(), node.clone());
        let automation = WorkflowEngine::new(storage, events, node, sync.clone(), control.clone());
        Arc::new(Self {
            files,
            sync,
            control,
            automation,
        })
    }
}

impl InboundPayloadHandler for SynkroServices {
    fn handle_payload<'a>(
        &'a self,
        peer_id: DeviceId,
        payload: v1::envelope::Payload,
    ) -> BoxFuture<'a, Result<Option<v1::envelope::Payload>>> {
        Box::pin(async move {
            match payload {
                p @ (v1::envelope::Payload::FileOffer(_)
                | v1::envelope::Payload::FileAccept(_)
                | v1::envelope::Payload::FileReject(_)
                | v1::envelope::Payload::FileChunk(_)
                | v1::envelope::Payload::FileComplete(_)) => {
                    let is_complete_ok = matches!(
                        &p,
                        v1::envelope::Payload::FileComplete(c) if c.ok
                    );
                    self.files.handle_payload(&peer_id, p).await?;
                    if is_complete_ok {
                        let auto = self.automation.clone();
                        let pid = peer_id.as_str().to_string();
                        tokio::spawn(async move {
                            let _ = auto
                                .dispatch_trigger(
                                    "file.received",
                                    serde_json::json!({ "peer_device_id": pid }),
                                )
                                .await;
                        });
                    }
                    Ok(None)
                }
                v1::envelope::Payload::ClipboardUpdate(clip) => {
                    let text = clip.text.clone();
                    self.sync
                        .handle_payload(&peer_id, v1::envelope::Payload::ClipboardUpdate(clip))
                        .await?;
                    let auto = self.automation.clone();
                    tokio::spawn(async move {
                        let _ = auto
                            .dispatch_trigger(
                                "clipboard.changed",
                                serde_json::json!({ "text": text }),
                            )
                            .await;
                    });
                    Ok(None)
                }
                v1::envelope::Payload::NotificationEvent(notif) => {
                    self.sync
                        .handle_payload(&peer_id, v1::envelope::Payload::NotificationEvent(notif))
                        .await?;
                    Ok(None)
                }
                v1::envelope::Payload::DeviceStatus(status) => {
                    let battery = status.battery_percent;
                    self.sync
                        .handle_payload(&peer_id, v1::envelope::Payload::DeviceStatus(status))
                        .await?;
                    if (0..=20).contains(&battery) {
                        let auto = self.automation.clone();
                        tokio::spawn(async move {
                            let _ = auto
                                .dispatch_trigger(
                                    "battery.low",
                                    serde_json::json!({ "battery_percent": battery }),
                                )
                                .await;
                        });
                    }
                    Ok(None)
                }
                v1::envelope::Payload::RemoteActionRequest(req) => {
                    let resp = self.control.handle_request(&peer_id, req).await?;
                    Ok(Some(v1::envelope::Payload::RemoteActionResponse(resp)))
                }
                _ => Ok(None),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_validation_rejects_cycles_and_bad_versions() {
        let mut def = WorkflowDefinition {
            schema_version: 1,
            id: "wf-1".into(),
            name: "Lock on Ring".into(),
            enabled: true,
            timeout_secs: 10,
            max_retries: 1,
            nodes: vec![
                WorkflowNode {
                    id: "t1".into(),
                    kind: "trigger".into(),
                    node_type: "manual".into(),
                    label: "Manual".into(),
                    target_device_id: None,
                    config: serde_json::json!({}),
                    x: 40.0,
                    y: 80.0,
                },
                WorkflowNode {
                    id: "a1".into(),
                    kind: "action".into(),
                    node_type: "log.audit".into(),
                    label: "Audit".into(),
                    target_device_id: None,
                    config: serde_json::json!({"message": "ok"}),
                    x: 260.0,
                    y: 80.0,
                },
            ],
            edges: vec![WorkflowEdge {
                from: "t1".into(),
                to: "a1".into(),
            }],
        };
        assert!(validate_workflow(&def).is_ok());

        // Add cycle
        def.edges.push(WorkflowEdge {
            from: "a1".into(),
            to: "t1".into(),
        });
        assert!(validate_workflow(&def).is_err());

        // Bad schema version
        def.edges.pop();
        def.schema_version = 99;
        assert!(validate_workflow(&def).is_err());
    }
}
