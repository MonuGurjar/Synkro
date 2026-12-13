use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use synkro_automation::SynkroServices;
use synkro_core::{Capability, DeviceId, Platform, SKP_VERSION_1};
use synkro_discovery::{DiscoveryService, SYNKRO_MDNS_SERVICE_TYPE};
use synkro_events::{EventBus, NodeEvent};
use synkro_network::NetworkNode;
use synkro_storage::Storage;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::broadcast;
use tracing::{debug, info, warn};

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("rpc error ({code}): {message}")]
    Rpc { code: i32, message: String },
    #[error("invalid response from daemon")]
    InvalidResponse,
}

pub type IpcResult<T> = std::result::Result<T, IpcError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcErrorPayload {
    pub code: i32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcErrorPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcEventNotification {
    pub event: String,
    pub data: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeInfoDto {
    pub device_id: String,
    pub short_id: String,
    pub display_name: String,
    pub platform: String,
    pub listen_addr: Option<String>,
    pub external_addr: Option<String>,
    pub relay_addr: Option<String>,
    pub protocol_version: u32,
    pub mdns_service: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPeerDto {
    pub device_id: String,
    pub short_id: String,
    pub display_name: String,
    pub platform: String,
    pub protocol_version: u32,
    pub addrs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrustedPeerDto {
    pub device_id: String,
    pub short_id: String,
    pub display_name: String,
    pub platform: String,
    pub status: String,
    pub online: bool,
    pub paired_at: u64,
    pub last_seen_at: Option<u64>,
    pub revoked_at: Option<u64>,
    pub capabilities: Vec<String>,
    pub last_addr: Option<String>,
    pub last_rtt_ms: Option<u64>,
    pub last_error: Option<String>,
    pub battery_percent: Option<i32>,
    pub is_charging: Option<bool>,
    pub network_type: Option<String>,
    pub clipboard_sync_enabled: bool,
    pub notification_sync_enabled: bool,
    pub remote_endpoint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairInitiatedDto {
    pub session_id: String,
    pub short_code: String,
    pub peer_device_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEventDto {
    pub id: i64,
    pub event_type: String,
    pub peer_device_id: Option<String>,
    pub details: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerDiagnosticsDto {
    pub device_id: String,
    pub state: String,
    pub remote_addr: Option<String>,
    pub last_rtt_ms: Option<u64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PairWithAddrParams {
    addr: String,
    #[serde(default)]
    capabilities: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct ApprovePairingParams {
    session_id: String,
    short_code: String,
    #[serde(default)]
    capabilities: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct RejectPairingParams {
    session_id: String,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ConnectTrustedParams {
    device_id: String,
    addr: String,
}

#[derive(Debug, Deserialize)]
struct DeviceIdParams {
    device_id: String,
}

#[derive(Debug, Deserialize)]
struct RevokePeerParams {
    device_id: String,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SetCapabilityParams {
    device_id: String,
    capability: String,
    granted: bool,
}

#[derive(Debug, Deserialize)]
struct AuditEventsParams {
    #[serde(default)]
    limit: Option<usize>,
}

pub struct IpcServer {
    socket_path: PathBuf,
    node: Arc<NetworkNode>,
    discovery: Arc<DiscoveryService>,
    storage: Arc<Storage>,
    events: EventBus,
    services: Option<Arc<SynkroServices>>,
}

impl IpcServer {
    pub fn new(
        socket_path: impl AsRef<Path>,
        node: Arc<NetworkNode>,
        discovery: Arc<DiscoveryService>,
        storage: Arc<Storage>,
        events: EventBus,
    ) -> Self {
        Self {
            socket_path: socket_path.as_ref().to_path_buf(),
            node,
            discovery,
            storage,
            events,
            services: None,
        }
    }

    pub fn with_services(mut self, services: Arc<SynkroServices>) -> Self {
        self.services = Some(services);
        self
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Binds the Unix domain socket and spawns the accept loop.
    /// Removes a stale socket file if present and sets `0600` permissions on the socket.
    pub fn start(self: Arc<Self>) -> IpcResult<tokio::task::JoinHandle<()>> {
        if let Some(parent) = self.socket_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if self.socket_path.exists() {
            let _ = std::fs::remove_file(&self.socket_path);
        }

        let listener = UnixListener::bind(&self.socket_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&self.socket_path, std::fs::Permissions::from_mode(0o600));
        }

        info!(path = %self.socket_path.display(), "IPC Unix socket listening");

        let server = self.clone();
        let handle = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _addr)) => {
                        let srv = server.clone();
                        tokio::spawn(async move {
                            if let Err(e) = srv.handle_client(stream).await {
                                debug!("IPC client disconnected: {e}");
                            }
                        });
                    }
                    Err(e) => {
                        warn!("IPC accept error: {e}");
                        break;
                    }
                }
            }
        });

        Ok(handle)
    }

    async fn handle_client(&self, stream: UnixStream) -> IpcResult<()> {
        let (read_half, write_half) = stream.into_split();
        let writer = Arc::new(tokio::sync::Mutex::new(write_half));
        let mut lines = BufReader::new(read_half).lines();
        let mut event_task: Option<tokio::task::JoinHandle<()>> = None;

        while let Some(line) = lines.next_line().await? {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let req: RpcRequest = match serde_json::from_str(trimmed) {
                Ok(r) => r,
                Err(e) => {
                    let err_resp = RpcResponse {
                        id: 0,
                        result: None,
                        error: Some(RpcErrorPayload {
                            code: -32700,
                            message: format!("parse error: {e}"),
                        }),
                    };
                    send_json_line(&writer, &err_resp).await?;
                    continue;
                }
            };

            if req.method == "subscribe" {
                let ack = RpcResponse {
                    id: req.id,
                    result: Some(serde_json::json!({ "subscribed": true })),
                    error: None,
                };
                send_json_line(&writer, &ack).await?;

                if event_task.is_none() {
                    let mut rx = self.events.subscribe();
                    let ev_writer = writer.clone();
                    event_task = Some(tokio::spawn(async move {
                        loop {
                            match rx.recv().await {
                                Ok(ev) => {
                                    let notif = node_event_to_notification(&ev);
                                    if send_json_line(&ev_writer, &notif).await.is_err() {
                                        break;
                                    }
                                }
                                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                                    let notif = IpcEventNotification {
                                        event: "Diagnostic".into(),
                                        data: serde_json::json!({
                                            "level": "warn",
                                            "message": format!("IPC event stream lagged by {skipped} events"),
                                        }),
                                    };
                                    if send_json_line(&ev_writer, &notif).await.is_err() {
                                        break;
                                    }
                                }
                                Err(broadcast::error::RecvError::Closed) => break,
                            }
                        }
                    }));
                }
                continue;
            }

            let resp = self.dispatch(req).await;
            send_json_line(&writer, &resp).await?;
        }

        if let Some(handle) = event_task {
            handle.abort();
        }

        Ok(())
    }

    async fn dispatch(&self, req: RpcRequest) -> RpcResponse {
        let id = req.id;
        let res = match req.method.as_str() {
            "node_info" => self.rpc_node_info().await,
            "discovered_peers" => self.rpc_discovered_peers().await,
            "trusted_peers" => self.rpc_trusted_peers().await,
            "pair_with_addr" => self.rpc_pair_with_addr(req.params).await,
            "approve_pairing" => self.rpc_approve_pairing(req.params).await,
            "reject_pairing" => self.rpc_reject_pairing(req.params).await,
            "connect_trusted" => self.rpc_connect_trusted(req.params).await,
            "ping_peer" => self.rpc_ping_peer(req.params).await,
            "revoke_peer" => self.rpc_revoke_peer(req.params).await,
            "set_capability" => self.rpc_set_capability(req.params).await,
            "audit_events" => self.rpc_audit_events(req.params).await,
            "diagnostics" => self.rpc_diagnostics().await,
            "send_file" => self.rpc_send_file(req.params).await,
            "accept_transfer" => self.rpc_accept_transfer(req.params).await,
            "reject_transfer" => self.rpc_reject_transfer(req.params).await,
            "list_transfers" => self.rpc_list_transfers(req.params).await,
            "push_clipboard" => self.rpc_push_clipboard(req.params).await,
            "list_clipboard_events" => self.rpc_list_clipboard_events(req.params).await,
            "get_device_policy" => self.rpc_get_device_policy(req.params).await,
            "set_device_policy" => self.rpc_set_device_policy(req.params).await,
            "send_notification" => self.rpc_send_notification(req.params).await,
            "list_notifications" => self.rpc_list_notifications(req.params).await,
            "broadcast_status" => self.rpc_broadcast_status(req.params).await,
            "send_remote_action" => self.rpc_send_remote_action(req.params).await,
            "save_workflow" => self.rpc_save_workflow(req.params).await,
            "list_workflows" => self.rpc_list_workflows().await,
            "set_workflow_enabled" => self.rpc_set_workflow_enabled(req.params).await,
            "delete_workflow" => self.rpc_delete_workflow(req.params).await,
            "trigger_workflow" => self.rpc_trigger_workflow(req.params).await,
            "list_workflow_runs" => self.rpc_list_workflow_runs(req.params).await,
            "set_peer_remote_endpoint" => self.rpc_set_peer_remote_endpoint(req.params).await,
            "set_relay_addr" => self.rpc_set_relay_addr(req.params).await,
            "connect_via_relay" => self.rpc_connect_via_relay(req.params).await,
            "pair_via_relay" => self.rpc_pair_via_relay(req.params).await,
            "on_network_changed" => self.rpc_on_network_changed().await,
            other => Err((-32601, format!("unknown method '{other}'"))),
        };

        match res {
            Ok(val) => RpcResponse {
                id,
                result: Some(val),
                error: None,
            },
            Err((code, message)) => RpcResponse {
                id,
                result: None,
                error: Some(RpcErrorPayload { code, message }),
            },
        }
    }

    async fn rpc_node_info(&self) -> Result<serde_json::Value, (i32, String)> {
        let listen_addr = self.node.local_addr().await.map(|a| {
            if a.ip().is_unspecified() {
                if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
                    if sock.connect("8.8.8.8:80").is_ok() {
                        if let Ok(local) = sock.local_addr() {
                            return format!("{}:{}", local.ip(), a.port());
                        }
                    }
                }
            }
            a.to_string()
        });
        let external_addr = self.node.external_addr().await.map(|a| a.to_string());
        let relay_addr = self.node.relay_endpoint();
        let dto = NodeInfoDto {
            device_id: self.node.device_id().as_str().to_string(),
            short_id: self.node.device_id().short().to_string(),
            display_name: self.node.display_name().to_string(),
            platform: Platform::current().as_str().to_string(),
            listen_addr,
            external_addr,
            relay_addr,
            protocol_version: SKP_VERSION_1,
            mdns_service: SYNKRO_MDNS_SERVICE_TYPE.to_string(),
        };
        serde_json::to_value(dto).map_err(internal_err)
    }

    async fn rpc_discovered_peers(&self) -> Result<serde_json::Value, (i32, String)> {
        let peers: Vec<DiscoveredPeerDto> = self
            .discovery
            .discovered_peers()
            .into_iter()
            .map(|p| DiscoveredPeerDto {
                short_id: p.device_id.short().to_string(),
                device_id: p.device_id.as_str().to_string(),
                display_name: p.display_name,
                platform: p.platform.as_str().to_string(),
                protocol_version: p.protocol_version,
                addrs: p.addrs.into_iter().map(|a| a.to_string()).collect(),
            })
            .collect();
        serde_json::to_value(peers).map_err(internal_err)
    }

    async fn rpc_trusted_peers(&self) -> Result<serde_json::Value, (i32, String)> {
        let records = self.storage.list_trusted_devices().map_err(internal_err)?;
        let diags = self.node.diagnostics();
        let mut out = Vec::with_capacity(records.len());

        for rec in records {
            if rec.status != synkro_core::TrustStatus::Trusted {
                continue;
            }
            let online = self.node.is_peer_connected(&rec.device_id).await;
            let caps = self
                .storage
                .get_capabilities(&rec.device_id)
                .unwrap_or_default()
                .into_iter()
                .map(|c| c.as_str().to_string())
                .collect();
            let conn_rec = self
                .storage
                .get_connection_state(&rec.device_id)
                .ok()
                .flatten();
            let diag = diags.iter().find(|d| d.device_id == rec.device_id);
            let status_opt = self
                .services
                .as_ref()
                .and_then(|s| s.sync.get_peer_status(&rec.device_id));
            let policy = self.storage.get_device_policy(&rec.device_id).ok();

            out.push(TrustedPeerDto {
                short_id: rec.device_id.short().to_string(),
                device_id: rec.device_id.as_str().to_string(),
                display_name: rec.display_name,
                platform: rec.platform.as_str().to_string(),
                status: rec.status.as_str().to_string(),
                online,
                paired_at: rec.paired_at,
                last_seen_at: rec.last_seen_at,
                revoked_at: rec.revoked_at,
                capabilities: caps,
                last_addr: diag
                    .and_then(|d| d.remote_addr.map(|a| a.to_string()))
                    .or_else(|| conn_rec.as_ref().and_then(|c| c.last_addr.clone())),
                last_rtt_ms: diag.and_then(|d| d.last_rtt_ms),
                last_error: diag
                    .and_then(|d| d.last_error.clone())
                    .or_else(|| conn_rec.and_then(|c| c.last_error)),
                battery_percent: status_opt.as_ref().map(|s| s.battery_percent),
                is_charging: status_opt.as_ref().map(|s| s.is_charging),
                network_type: status_opt.map(|s| s.network_type),
                clipboard_sync_enabled: policy
                    .as_ref()
                    .map(|p| p.clipboard_sync_enabled)
                    .unwrap_or(false),
                notification_sync_enabled: policy
                    .as_ref()
                    .map(|p| p.notification_sync_enabled)
                    .unwrap_or(false),
                remote_endpoint: rec.remote_endpoint,
            });
        }

        serde_json::to_value(out).map_err(internal_err)
    }

    async fn rpc_pair_with_addr(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: PairWithAddrParams = serde_json::from_value(params).map_err(invalid_params)?;
        let addr: SocketAddr = match p.addr.trim().parse() {
            Ok(a) => a,
            Err(_) => tokio::net::lookup_host(p.addr.trim())
                .await
                .map_err(invalid_params)?
                .find(|a| a.is_ipv4())
                .ok_or_else(|| (-32602, format!("could not resolve '{}'", p.addr)))?,
        };
        let caps = match p.capabilities {
            Some(list) if !list.is_empty() => list
                .iter()
                .map(|s| Capability::from_str(s))
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(invalid_params)?,
            _ => Capability::standard_pairing_set(),
        };

        let handle = self.node.pair_with_addr(addr, caps).await.map_err(op_err)?;
        let dto = PairInitiatedDto {
            session_id: handle.session_id,
            short_code: handle.short_code,
            peer_device_id: handle.peer_device_id.as_str().to_string(),
        };

        let events = self.events.clone();
        tokio::spawn(async move {
            match handle.completion.await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => {
                    events.publish(NodeEvent::Diagnostic {
                        level: "error".into(),
                        message: format!("Pairing failed: {e}"),
                    });
                }
                Err(_) => {
                    events.publish(NodeEvent::Diagnostic {
                        level: "warn".into(),
                        message: "Pairing cancelled".into(),
                    });
                }
            }
        });

        serde_json::to_value(dto).map_err(internal_err)
    }

    async fn rpc_approve_pairing(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: ApprovePairingParams = serde_json::from_value(params).map_err(invalid_params)?;
        let caps = match p.capabilities {
            Some(list) if !list.is_empty() => Some(
                list.iter()
                    .map(|s| Capability::from_str(s))
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(invalid_params)?,
            ),
            _ => None,
        };
        self.node
            .approve_pairing(&p.session_id, &p.short_code, caps)
            .map_err(op_err)?;
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn rpc_reject_pairing(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: RejectPairingParams = serde_json::from_value(params).map_err(invalid_params)?;
        let reason = p.reason.unwrap_or_else(|| "rejected by user".to_string());
        self.node
            .reject_pairing(&p.session_id, &reason)
            .map_err(op_err)?;
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn rpc_connect_trusted(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: ConnectTrustedParams = serde_json::from_value(params).map_err(invalid_params)?;
        let peer_id = self.resolve_device_id(&p.device_id)?;
        self.node
            .connect_trusted_endpoint(&peer_id, &p.addr)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn rpc_set_peer_remote_endpoint(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let device_id = params
            .get("device_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing device_id".to_string()))?;
        let peer_id = self.resolve_device_id(device_id)?;
        let endpoint = params
            .get("remote_endpoint")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        self.storage
            .set_peer_remote_endpoint(&peer_id, endpoint)
            .map_err(internal_err)?;
        if let Some(ep) = endpoint {
            let n = self.node.clone();
            let pid = peer_id.clone();
            let ep_s = ep.to_string();
            tokio::spawn(async move {
                let _ = n.connect_trusted_endpoint(&pid, &ep_s).await;
            });
        }
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn rpc_set_relay_addr(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let relay_addr = params
            .get("relay_addr")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let resolved = self
            .node
            .set_relay_endpoint(relay_addr)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({
            "ok": true,
            "relay_addr": relay_addr,
            "resolved": resolved.map(|a| a.to_string()),
        }))
    }

    async fn rpc_connect_via_relay(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: DeviceIdParams = serde_json::from_value(params).map_err(invalid_params)?;
        let peer_id = self.resolve_device_id(&p.device_id)?;
        self.node.connect_via_relay(&peer_id).await.map_err(op_err)?;
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn rpc_pair_via_relay(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: DeviceIdParams = serde_json::from_value(params).map_err(invalid_params)?;
        let peer_id = DeviceId::parse(p.device_id.trim()).map_err(op_err)?;
        let handle = self
            .node
            .pair_via_relay(&peer_id, Capability::standard_pairing_set())
            .await
            .map_err(op_err)?;
        let dto = PairInitiatedDto {
            session_id: handle.session_id,
            short_code: handle.short_code,
            peer_device_id: handle.peer_device_id.as_str().to_string(),
        };
        let events = self.events.clone();
        tokio::spawn(async move {
            match handle.completion.await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => {
                    events.publish(NodeEvent::Diagnostic {
                        level: "error".into(),
                        message: format!("Relay pairing failed: {e}"),
                    });
                }
                Err(_) => {
                    events.publish(NodeEvent::Diagnostic {
                        level: "warn".into(),
                        message: "Relay pairing cancelled".into(),
                    });
                }
            }
        });
        serde_json::to_value(dto).map_err(op_err)
    }

    async fn rpc_on_network_changed(&self) -> Result<serde_json::Value, (i32, String)> {
        let _ = self.discovery.refresh();
        self.node.on_network_changed().await;
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn rpc_ping_peer(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: DeviceIdParams = serde_json::from_value(params).map_err(invalid_params)?;
        let peer_id = self.resolve_device_id(&p.device_id)?;
        let rtt_ms = self.node.ping_peer(&peer_id).await.map_err(op_err)?;
        Ok(serde_json::json!({ "rtt_ms": rtt_ms }))
    }

    async fn rpc_revoke_peer(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: RevokePeerParams = serde_json::from_value(params).map_err(invalid_params)?;
        let peer_id = self.resolve_device_id(&p.device_id)?;
        let reason = p
            .reason
            .unwrap_or_else(|| "revoked via desktop UI".to_string());
        let revoked = self
            .node
            .revoke_peer(&peer_id, &reason)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "revoked": revoked }))
    }

    async fn rpc_set_capability(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: SetCapabilityParams = serde_json::from_value(params).map_err(invalid_params)?;
        let peer_id = self.resolve_device_id(&p.device_id)?;
        let cap = Capability::from_str(&p.capability).map_err(invalid_params)?;
        self.storage
            .set_capability(&peer_id, cap, p.granted)
            .map_err(op_err)?;
        let _ = self.storage.record_audit_event(
            "capability_updated",
            Some(&peer_id),
            &format!("{}={}", cap.as_str(), p.granted),
        );
        Ok(serde_json::json!({ "ok": true }))
    }

    async fn rpc_audit_events(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let p: AuditEventsParams =
            serde_json::from_value(params).unwrap_or(AuditEventsParams { limit: None });
        let limit = p.limit.unwrap_or(50).min(500);
        let events: Vec<AuditEventDto> = self
            .storage
            .list_audit_events(limit)
            .map_err(internal_err)?
            .into_iter()
            .map(|e| AuditEventDto {
                id: e.id,
                event_type: e.event_type,
                peer_device_id: e.peer_device_id,
                details: e.details,
                created_at: e.created_at,
            })
            .collect();
        serde_json::to_value(events).map_err(internal_err)
    }

    async fn rpc_diagnostics(&self) -> Result<serde_json::Value, (i32, String)> {
        let diags: Vec<PeerDiagnosticsDto> = self
            .node
            .diagnostics()
            .into_iter()
            .map(|d| PeerDiagnosticsDto {
                device_id: d.device_id.as_str().to_string(),
                state: d.state.as_str().to_string(),
                remote_addr: d.remote_addr.map(|a| a.to_string()),
                last_rtt_ms: d.last_rtt_ms,
                last_error: d.last_error,
            })
            .collect();
        serde_json::to_value(diags).map_err(internal_err)
    }

    fn require_services(&self) -> Result<&Arc<SynkroServices>, (i32, String)> {
        self.services
            .as_ref()
            .ok_or_else(|| (-32601, "services not attached".into()))
    }

    async fn rpc_send_file(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let device_id_str = params
            .get("device_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing device_id".into()))?;
        let file_path_str = params
            .get("file_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing file_path".into()))?;
        let pid = self.resolve_device_id(device_id_str)?;
        let tid = services
            .files
            .send_file(&pid, Path::new(file_path_str))
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "transfer_id": tid }))
    }

    async fn rpc_accept_transfer(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let transfer_id = params
            .get("transfer_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing transfer_id".into()))?;
        let dest_dir = params
            .get("dest_dir")
            .and_then(|v| v.as_str())
            .map(Path::new);
        let path = services
            .files
            .accept_transfer(transfer_id, dest_dir)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "dest_path": path.display().to_string() }))
    }

    async fn rpc_reject_transfer(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let transfer_id = params
            .get("transfer_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing transfer_id".into()))?;
        let reason = params
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("rejected by user");
        services
            .files
            .reject_transfer(transfer_id, reason)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "rejected": true }))
    }

    async fn rpc_list_transfers(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        let rows = self
            .storage
            .list_file_transfers(limit)
            .map_err(internal_err)?;
        let out: Vec<_> = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "transfer_id": r.transfer_id,
                    "peer_device_id": r.peer_device_id,
                    "direction": r.direction,
                    "file_name": r.file_name,
                    "total_bytes": r.total_bytes,
                    "transferred_bytes": r.transferred_bytes,
                    "sha256_hex": r.sha256_hex,
                    "dest_path": r.dest_path,
                    "status": r.status,
                    "error": r.error,
                    "created_at": r.created_at,
                    "updated_at": r.updated_at,
                })
            })
            .collect();
        Ok(serde_json::json!(out))
    }

    async fn rpc_push_clipboard(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let text = params
            .get("text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing text".into()))?;
        let update_id = services.sync.push_clipboard(text).await.map_err(op_err)?;
        Ok(serde_json::json!({ "update_id": update_id }))
    }

    async fn rpc_list_clipboard_events(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        let rows = self
            .storage
            .list_clipboard_events(limit)
            .map_err(internal_err)?;
        let out: Vec<_> = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.id,
                    "origin_device_id": r.origin_device_id,
                    "update_id": r.update_id,
                    "text": r.text,
                    "direction": r.direction,
                    "created_at": r.created_at,
                })
            })
            .collect();
        Ok(serde_json::json!(out))
    }

    async fn rpc_get_device_policy(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let device_id_str = params
            .get("device_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing device_id".into()))?;
        let pid = self.resolve_device_id(device_id_str)?;
        let p = self.storage.get_device_policy(&pid).map_err(internal_err)?;
        Ok(serde_json::json!({
            "device_id": p.device_id,
            "clipboard_sync_enabled": p.clipboard_sync_enabled,
            "notification_sync_enabled": p.notification_sync_enabled,
            "updated_at": p.updated_at,
        }))
    }

    async fn rpc_set_device_policy(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let device_id_str = params
            .get("device_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing device_id".into()))?;
        let pid = self.resolve_device_id(device_id_str)?;
        let clip = params
            .get("clipboard_sync_enabled")
            .and_then(|v| v.as_bool());
        let notif = params
            .get("notification_sync_enabled")
            .and_then(|v| v.as_bool());
        let p = self
            .storage
            .set_device_policy(&pid, clip, notif)
            .map_err(internal_err)?;
        Ok(serde_json::json!({
            "device_id": p.device_id,
            "clipboard_sync_enabled": p.clipboard_sync_enabled,
            "notification_sync_enabled": p.notification_sync_enabled,
            "updated_at": p.updated_at,
        }))
    }

    async fn rpc_send_notification(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let device_id_str = params
            .get("device_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing device_id".into()))?;
        let app_name = params
            .get("app_name")
            .and_then(|v| v.as_str())
            .unwrap_or("SYNKRO");
        let title = params
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Notification");
        let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
        let pid = self.resolve_device_id(device_id_str)?;
        services
            .sync
            .send_notification_to_peer(&pid, app_name, title, body)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "sent": true }))
    }

    async fn rpc_list_notifications(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        let rows = self
            .storage
            .list_notification_events(limit)
            .map_err(internal_err)?;
        let out: Vec<_> = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.id,
                    "peer_device_id": r.peer_device_id,
                    "app_name": r.app_name,
                    "title": r.title,
                    "body": r.body,
                    "created_at": r.created_at,
                })
            })
            .collect();
        Ok(serde_json::json!(out))
    }

    async fn rpc_broadcast_status(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let battery = params
            .get("battery_percent")
            .and_then(|v| v.as_i64())
            .unwrap_or(-1) as i32;
        let charging = params
            .get("is_charging")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let network_type = params
            .get("network_type")
            .and_then(|v| v.as_str())
            .unwrap_or("lan");
        services
            .sync
            .broadcast_device_status(battery, charging, network_type)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "broadcast": true }))
    }

    async fn rpc_send_remote_action(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let device_id_str = params
            .get("device_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing device_id".into()))?;
        let action_type = params
            .get("action_type")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing action_type".into()))?;
        let target_arg = params
            .get("target_arg")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let pid = self.resolve_device_id(device_id_str)?;
        let (ok, message) = services
            .control
            .send_remote_action(&pid, action_type, target_arg)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({ "ok": ok, "message": message }))
    }

    async fn rpc_save_workflow(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let def_json = params
            .get("definition_json")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing definition_json".into()))?;
        let rec = services
            .automation
            .save_workflow_json(def_json)
            .map_err(op_err)?;
        Ok(serde_json::json!({
            "id": rec.id,
            "name": rec.name,
            "schema_version": rec.schema_version,
            "enabled": rec.enabled,
            "definition_json": rec.definition_json,
            "created_at": rec.created_at,
            "updated_at": rec.updated_at,
        }))
    }

    async fn rpc_list_workflows(&self) -> Result<serde_json::Value, (i32, String)> {
        let rows = self
            .storage
            .list_workflow_definitions()
            .map_err(internal_err)?;
        let out: Vec<_> = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.id,
                    "name": r.name,
                    "schema_version": r.schema_version,
                    "enabled": r.enabled,
                    "definition_json": r.definition_json,
                    "created_at": r.created_at,
                    "updated_at": r.updated_at,
                })
            })
            .collect();
        Ok(serde_json::json!(out))
    }

    async fn rpc_set_workflow_enabled(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let workflow_id = params
            .get("workflow_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing workflow_id".into()))?;
        let enabled = params
            .get("enabled")
            .and_then(|v| v.as_bool())
            .ok_or_else(|| (-32602, "missing enabled".into()))?;
        let updated = services
            .automation
            .set_enabled(workflow_id, enabled)
            .map_err(op_err)?;
        Ok(serde_json::json!({ "updated": updated }))
    }

    async fn rpc_delete_workflow(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let workflow_id = params
            .get("workflow_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing workflow_id".into()))?;
        let deleted = services
            .automation
            .delete_workflow(workflow_id)
            .map_err(op_err)?;
        Ok(serde_json::json!({ "deleted": deleted }))
    }

    async fn rpc_trigger_workflow(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let services = self.require_services()?;
        let workflow_id = params
            .get("workflow_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| (-32602, "missing workflow_id".into()))?;
        let run = services
            .automation
            .trigger_manual(workflow_id)
            .await
            .map_err(op_err)?;
        Ok(serde_json::json!({
            "run_id": run.run_id,
            "workflow_id": run.workflow_id,
            "trigger_type": run.trigger_type,
            "status": run.status,
            "started_at": run.started_at,
            "finished_at": run.finished_at,
            "log_json": run.log_json,
            "error": run.error,
        }))
    }

    async fn rpc_list_workflow_runs(
        &self,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, (i32, String)> {
        let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        let rows = self
            .storage
            .list_workflow_runs(limit)
            .map_err(internal_err)?;
        let out: Vec<_> = rows
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "run_id": r.run_id,
                    "workflow_id": r.workflow_id,
                    "trigger_type": r.trigger_type,
                    "status": r.status,
                    "started_at": r.started_at,
                    "finished_at": r.finished_at,
                    "log_json": r.log_json,
                    "error": r.error,
                })
            })
            .collect();
        Ok(serde_json::json!(out))
    }

    fn resolve_device_id(&self, id_or_prefix: &str) -> Result<DeviceId, (i32, String)> {
        if let Ok(full) = DeviceId::parse(id_or_prefix) {
            return Ok(full);
        }
        if let Ok(trusted) = self.storage.list_trusted_devices() {
            if let Some(m) = trusted
                .into_iter()
                .find(|d| d.device_id.as_str().starts_with(id_or_prefix))
            {
                return Ok(m.device_id);
            }
        }
        if let Some(p) = self
            .discovery
            .discovered_peers()
            .into_iter()
            .find(|p| p.device_id.as_str().starts_with(id_or_prefix))
        {
            return Ok(p.device_id);
        }
        Err((-32602, format!("unknown device '{id_or_prefix}'")))
    }
}

fn node_event_to_notification(ev: &NodeEvent) -> IpcEventNotification {
    match ev {
        NodeEvent::PeerDiscovered(p) => IpcEventNotification {
            event: "PeerDiscovered".into(),
            data: serde_json::json!({
                "device_id": p.device_id.as_str(),
                "short_id": p.device_id.short(),
                "display_name": p.display_name,
                "platform": p.platform.as_str(),
                "protocol_version": p.protocol_version,
                "addrs": p.addrs.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
            }),
        },
        NodeEvent::PeerLost { device_id } => IpcEventNotification {
            event: "PeerLost".into(),
            data: serde_json::json!({
                "device_id": device_id.as_str(),
                "short_id": device_id.short(),
            }),
        },
        NodeEvent::PairingRequested {
            session_id,
            peer_device_id,
            peer_name,
            short_code,
        } => IpcEventNotification {
            event: "PairingRequested".into(),
            data: serde_json::json!({
                "session_id": session_id,
                "peer_device_id": peer_device_id.as_str(),
                "peer_short_id": peer_device_id.short(),
                "peer_name": peer_name,
                "short_code": short_code,
            }),
        },
        NodeEvent::PairingCompleted {
            peer_device_id,
            peer_name,
        } => IpcEventNotification {
            event: "PairingCompleted".into(),
            data: serde_json::json!({
                "peer_device_id": peer_device_id.as_str(),
                "peer_short_id": peer_device_id.short(),
                "peer_name": peer_name,
            }),
        },
        NodeEvent::ConnectionChanged {
            peer_device_id,
            state,
            detail,
        } => IpcEventNotification {
            event: "ConnectionChanged".into(),
            data: serde_json::json!({
                "peer_device_id": peer_device_id.as_str(),
                "peer_short_id": peer_device_id.short(),
                "state": state.as_str(),
                "detail": detail,
            }),
        },
        NodeEvent::Heartbeat {
            peer_device_id,
            rtt_ms,
        } => IpcEventNotification {
            event: "Heartbeat".into(),
            data: serde_json::json!({
                "peer_device_id": peer_device_id.as_str(),
                "peer_short_id": peer_device_id.short(),
                "rtt_ms": rtt_ms,
            }),
        },
        NodeEvent::PeerRevoked { peer_device_id } => IpcEventNotification {
            event: "PeerRevoked".into(),
            data: serde_json::json!({
                "peer_device_id": peer_device_id.as_str(),
                "peer_short_id": peer_device_id.short(),
            }),
        },
        NodeEvent::Diagnostic { level, message } => IpcEventNotification {
            event: "Diagnostic".into(),
            data: serde_json::json!({
                "level": level,
                "message": message,
            }),
        },
        NodeEvent::FileOfferReceived {
            transfer_id,
            peer_device_id,
            file_name,
            total_bytes,
            sha256_hex,
        } => IpcEventNotification {
            event: "FileOfferReceived".into(),
            data: serde_json::json!({
                "transfer_id": transfer_id,
                "peer_device_id": peer_device_id.as_str(),
                "file_name": file_name,
                "total_bytes": total_bytes,
                "sha256_hex": sha256_hex,
            }),
        },
        NodeEvent::FileTransferProgress {
            transfer_id,
            peer_device_id,
            file_name,
            transferred_bytes,
            total_bytes,
            status,
        } => IpcEventNotification {
            event: "FileTransferProgress".into(),
            data: serde_json::json!({
                "transfer_id": transfer_id,
                "peer_device_id": peer_device_id.as_str(),
                "file_name": file_name,
                "transferred_bytes": transferred_bytes,
                "total_bytes": total_bytes,
                "status": status,
            }),
        },
        NodeEvent::FileTransferCompleted {
            transfer_id,
            peer_device_id,
            file_name,
            dest_path,
            ok,
            error,
        } => IpcEventNotification {
            event: "FileTransferCompleted".into(),
            data: serde_json::json!({
                "transfer_id": transfer_id,
                "peer_device_id": peer_device_id.as_str(),
                "file_name": file_name,
                "dest_path": dest_path,
                "ok": ok,
                "error": error,
            }),
        },
        NodeEvent::ClipboardUpdated {
            origin_device_id,
            update_id,
            text,
        } => IpcEventNotification {
            event: "ClipboardUpdated".into(),
            data: serde_json::json!({
                "origin_device_id": origin_device_id.as_str(),
                "update_id": update_id,
                "text": text,
            }),
        },
        NodeEvent::NotificationReceived {
            peer_device_id,
            app_name,
            title,
            body,
            timestamp_ms,
        } => IpcEventNotification {
            event: "NotificationReceived".into(),
            data: serde_json::json!({
                "peer_device_id": peer_device_id.as_str(),
                "app_name": app_name,
                "title": title,
                "body": body,
                "timestamp_ms": timestamp_ms,
            }),
        },
        NodeEvent::DeviceStatusUpdated {
            peer_device_id,
            battery_percent,
            is_charging,
            network_type,
        } => IpcEventNotification {
            event: "DeviceStatusUpdated".into(),
            data: serde_json::json!({
                "peer_device_id": peer_device_id.as_str(),
                "battery_percent": battery_percent,
                "is_charging": is_charging,
                "network_type": network_type,
            }),
        },
        NodeEvent::RemoteActionRequested {
            request_id,
            peer_device_id,
            action_type,
            target_arg,
        } => IpcEventNotification {
            event: "RemoteActionRequested".into(),
            data: serde_json::json!({
                "request_id": request_id,
                "peer_device_id": peer_device_id.as_str(),
                "action_type": action_type,
                "target_arg": target_arg,
            }),
        },
        NodeEvent::RemoteActionCompleted {
            request_id,
            peer_device_id,
            action_type,
            ok,
            message,
        } => IpcEventNotification {
            event: "RemoteActionCompleted".into(),
            data: serde_json::json!({
                "request_id": request_id,
                "peer_device_id": peer_device_id.as_str(),
                "action_type": action_type,
                "ok": ok,
                "message": message,
            }),
        },
        NodeEvent::WorkflowRunUpdated {
            run_id,
            workflow_id,
            status,
            error,
        } => IpcEventNotification {
            event: "WorkflowRunUpdated".into(),
            data: serde_json::json!({
                "run_id": run_id,
                "workflow_id": workflow_id,
                "status": status,
                "error": error,
            }),
        },
    }
}

async fn send_json_line<T: Serialize>(
    writer: &Arc<tokio::sync::Mutex<tokio::net::unix::OwnedWriteHalf>>,
    value: &T,
) -> IpcResult<()> {
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    let mut guard = writer.lock().await;
    guard.write_all(line.as_bytes()).await?;
    guard.flush().await?;
    Ok(())
}

fn invalid_params<E: std::fmt::Display>(err: E) -> (i32, String) {
    (-32602, format!("invalid params: {err}"))
}

fn op_err<E: std::fmt::Display>(err: E) -> (i32, String) {
    (-32000, err.to_string())
}

fn internal_err<E: std::fmt::Display>(err: E) -> (i32, String) {
    (-32603, err.to_string())
}

/// Async JSON-RPC client for `synkro-ipc`.
pub struct IpcClient {
    reader: BufReader<tokio::net::unix::OwnedReadHalf>,
    writer: tokio::net::unix::OwnedWriteHalf,
    next_id: u64,
}

impl IpcClient {
    pub async fn connect(socket_path: impl AsRef<Path>) -> IpcResult<Self> {
        let stream = UnixStream::connect(socket_path).await?;
        let (read_half, write_half) = stream.into_split();
        Ok(Self {
            reader: BufReader::new(read_half),
            writer: write_half,
            next_id: 1,
        })
    }

    pub async fn call<R: for<'de> Deserialize<'de>>(
        &mut self,
        method: &str,
        params: serde_json::Value,
    ) -> IpcResult<R> {
        let id = self.next_id;
        self.next_id += 1;
        let req = RpcRequest {
            id,
            method: method.to_string(),
            params,
        };
        let mut line = serde_json::to_string(&req)?;
        line.push('\n');
        self.writer.write_all(line.as_bytes()).await?;
        self.writer.flush().await?;

        let mut resp_line = String::new();
        loop {
            resp_line.clear();
            let n = self.reader.read_line(&mut resp_line).await?;
            if n == 0 {
                return Err(IpcError::InvalidResponse);
            }
            if let Ok(resp) = serde_json::from_str::<RpcResponse>(&resp_line) {
                if resp.id == id {
                    if let Some(err) = resp.error {
                        return Err(IpcError::Rpc {
                            code: err.code,
                            message: err.message,
                        });
                    }
                    let val = resp.result.unwrap_or(serde_json::Value::Null);
                    return Ok(serde_json::from_value(val)?);
                }
            }
        }
    }

    pub async fn subscribe(&mut self) -> IpcResult<()> {
        let _: serde_json::Value = self.call("subscribe", serde_json::json!({})).await?;
        Ok(())
    }

    pub async fn next_event(&mut self) -> IpcResult<Option<IpcEventNotification>> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line).await?;
        if n == 0 {
            return Ok(None);
        }
        let notif: IpcEventNotification = serde_json::from_str(&line)?;
        Ok(Some(notif))
    }
}
