use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use synkro_core::{
    now_unix_millis, Capability, ConnectionState, DeviceId, Platform, Result, SynkroError,
    TrustStatus, SKP_MAX_VERSION, SKP_MIN_VERSION, SKP_VERSION_1,
};
use synkro_events::{EventBus, NodeEvent};
use synkro_identity::DeviceIdentity;
use synkro_protocol::{build_envelope, error_payload, negotiate_version, v1};
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::Storage;
use tokio::sync::{oneshot, RwLock};
use tracing::{debug, info, warn};

use crate::backoff::BackoffPolicy;
use crate::framing::{recv_envelope, send_envelope};
use crate::tls::{
    build_quinn_client_config, build_quinn_server_config, peer_device_id_from_connection,
};

pub const DEFAULT_RELAY_URL: &str = "https://synkro-i4ot.onrender.com";

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait InboundPayloadHandler: Send + Sync {
    fn handle_payload<'a>(
        &'a self,
        peer_id: DeviceId,
        payload: v1::envelope::Payload,
    ) -> BoxFuture<'a, Result<Option<v1::envelope::Payload>>>;
}

#[derive(Debug, Clone)]
pub struct PeerDiagnostics {
    pub device_id: DeviceId,
    pub state: ConnectionState,
    pub remote_addr: Option<SocketAddr>,
    pub last_rtt_ms: Option<u64>,
    pub last_error: Option<String>,
}

pub struct PairingHandle {
    pub session_id: String,
    pub short_code: String,
    pub peer_device_id: DeviceId,
    pub completion: oneshot::Receiver<Result<DeviceId>>,
}

struct ActivePeer {
    conn: quinn::Connection,
    last_rtt_ms: Option<u64>,
    is_relay: bool,
}

/// Asynchronous QUIC + mTLS 1.3 mesh node.
pub struct NetworkNode {
    display_name: String,
    platform: Platform,
    identity: Arc<DeviceIdentity>,
    storage: Arc<Storage>,
    security: Arc<SecurityManager>,
    pairing: Arc<PairingManager>,
    events: EventBus,
    endpoint: RwLock<Option<quinn::Endpoint>>,
    local_addr: RwLock<Option<SocketAddr>>,
    active_peers: Arc<RwLock<HashMap<DeviceId, ActivePeer>>>,
    diagnostics: Arc<Mutex<HashMap<DeviceId, PeerDiagnostics>>>,
    pending_approvals: Arc<Mutex<HashMap<String, oneshot::Sender<v1::PairResponse>>>>,
    ping_seq: AtomicU64,
    inbound_handler: RwLock<Option<Arc<dyn InboundPayloadHandler>>>,
    connect_locks: Mutex<HashMap<DeviceId, Arc<tokio::sync::Mutex<()>>>>,
    auto_reconnect_started: Arc<Mutex<bool>>,
    reconnect_notify: Arc<tokio::sync::Notify>,
    external_addr: Arc<RwLock<Option<SocketAddr>>>,
    relay_client: RwLock<Option<Arc<crate::relay::RelayClient>>>,
}

impl NetworkNode {
    pub fn new(
        display_name: impl Into<String>,
        platform: Platform,
        identity: Arc<DeviceIdentity>,
        storage: Arc<Storage>,
        security: Arc<SecurityManager>,
        pairing: Arc<PairingManager>,
        events: EventBus,
    ) -> Arc<Self> {
        Arc::new(Self {
            display_name: display_name.into(),
            platform,
            identity,
            storage,
            security,
            pairing,
            events,
            endpoint: RwLock::new(None),
            local_addr: RwLock::new(None),
            active_peers: Arc::new(RwLock::new(HashMap::new())),
            diagnostics: Arc::new(Mutex::new(HashMap::new())),
            pending_approvals: Arc::new(Mutex::new(HashMap::new())),
            ping_seq: AtomicU64::new(1),
            inbound_handler: RwLock::new(None),
            connect_locks: Mutex::new(HashMap::new()),
            auto_reconnect_started: Arc::new(Mutex::new(false)),
            reconnect_notify: Arc::new(tokio::sync::Notify::new()),
            external_addr: Arc::new(RwLock::new(None)),
            relay_client: RwLock::new(None),
        })
    }

    pub async fn set_inbound_handler(&self, handler: Arc<dyn InboundPayloadHandler>) {
        *self.inbound_handler.write().await = Some(handler);
    }

    pub fn device_id(&self) -> &DeviceId {
        self.identity.device_id()
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    pub fn security(&self) -> &Arc<SecurityManager> {
        &self.security
    }

    pub fn pairing(&self) -> &Arc<PairingManager> {
        &self.pairing
    }

    pub fn storage(&self) -> &Arc<Storage> {
        &self.storage
    }

    pub fn events(&self) -> &EventBus {
        &self.events
    }

    /// Starts the QUIC + mTLS 1.3 listener on `bind_addr`.
    pub async fn start(
        self: &Arc<Self>,
        bind_addr: SocketAddr,
        allow_pairing_connections: bool,
    ) -> Result<SocketAddr> {
        let server_config = build_quinn_server_config(
            &self.identity,
            self.security.clone(),
            allow_pairing_connections,
        )?;
        let endpoint = quinn::Endpoint::server(server_config, bind_addr)
            .map_err(|e| SynkroError::Network(format!("failed to bind QUIC endpoint: {e}")))?;
        let local = endpoint
            .local_addr()
            .map_err(|e| SynkroError::Network(format!("failed to get local_addr: {e}")))?;

        *self.endpoint.write().await = Some(endpoint.clone());
        *self.local_addr.write().await = Some(local);

        // Initialize RelayClient on 127.0.0.1:<port> so any configured relay can bridge QUIC packets.
        let quic_target = SocketAddr::new(
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            local.port(),
        );
        if let Ok(rc) = crate::relay::RelayClient::new(self.identity.clone(), quic_target).await
        {
            let saved_relay = self
                .storage
                .get_setting("relay_addr")
                .ok()
                .flatten()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let initial_relay = saved_relay
                .as_deref()
                .unwrap_or(DEFAULT_RELAY_URL);
            let _ = rc.set_relay_endpoint(Some(initial_relay)).await;
            *self.relay_client.write().await = Some(rc);
        }

        // Attempt automatic UPnP IGD port mapping in background (non-blocking).
        if !bind_addr.ip().is_loopback() && local.port() != 0 {
            let ext_slot = self.external_addr.clone();
            let events = self.events.clone();
            let port = local.port();
            tokio::spawn(async move {
                if let Some(lan_ip) = crate::upnp::detect_lan_ipv4() {
                    if let Some(mapped) = crate::upnp::try_map_udp_port(lan_ip, port).await {
                        let ext = mapped.external_addr();
                        *ext_slot.write().await = Some(ext);
                        events.publish(NodeEvent::Diagnostic {
                            level: "info".into(),
                            message: format!("UPnP mapped UDP {port} -> {ext}"),
                        });
                    }
                }
            });
        }

        let node = self.clone();
        tokio::spawn(async move {
            while let Some(incoming) = endpoint.accept().await {
                let node_clone = node.clone();
                tokio::spawn(async move {
                    match incoming.await {
                        Ok(conn) => {
                            if let Err(e) = node_clone.handle_incoming_connection(conn).await {
                                debug!("incoming connection ended: {e}");
                            }
                        }
                        Err(e) => {
                            debug!("incoming QUIC handshake failed: {e}");
                        }
                    }
                });
            }
        });

        info!(
            device_id = %self.identity.device_id().short(),
            addr = %local,
            "QUIC mTLS listener started"
        );
        Ok(local)
    }

    pub async fn local_addr(&self) -> Option<SocketAddr> {
        *self.local_addr.read().await
    }

    pub async fn external_addr(&self) -> Option<SocketAddr> {
        *self.external_addr.read().await
    }

    pub fn relay_endpoint(&self) -> Option<String> {
        let saved = self
            .storage
            .get_setting("relay_addr")
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Some(saved.unwrap_or_else(|| DEFAULT_RELAY_URL.to_string()))
    }

    pub async fn set_relay_endpoint(&self, endpoint: Option<&str>) -> Result<Option<SocketAddr>> {
        let cleaned = endpoint.map(str::trim).filter(|s| !s.is_empty());
        let effective = cleaned.unwrap_or(DEFAULT_RELAY_URL);
        let resolved = if let Some(rc) = self.relay_client.read().await.as_ref() {
            rc.set_relay_endpoint(Some(effective)).await?
        } else {
            None
        };
        self.storage.set_setting("relay_addr", cleaned)?;
        Ok(resolved)
    }

    /// Resolves a hostname/DDNS/Tailscale/IP endpoint (e.g. `home.duckdns.org:51001`)
    /// and connects with strict mTLS pinning.
    pub async fn connect_trusted_endpoint(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        endpoint: &str,
    ) -> Result<()> {
        let ep = endpoint.trim();
        let addr = tokio::net::lookup_host(ep)
            .await
            .map_err(|e| SynkroError::Network(format!("failed to resolve '{ep}': {e}")))?
            .find(|a| a.is_ipv4())
            .ok_or_else(|| SynkroError::Network(format!("no IPv4 address resolved for '{ep}'")))?;
        self.connect_trusted(peer_id, addr).await
    }

    /// Connects to a trusted peer through the configured `synkro-relay` server
    /// while preserving full end-to-end mTLS 1.3 authentication.
    pub async fn connect_via_relay(self: &Arc<Self>, peer_id: &DeviceId) -> Result<()> {
        let rc = self
            .relay_client
            .read()
            .await
            .clone()
            .ok_or_else(|| SynkroError::Network("relay client not initialized".into()))?;
        let bridge_addr = rc.bridge_addr_for_peer(peer_id).await?;
        self.connect_trusted_with_mode(peer_id, bridge_addr, true)
            .await
    }

    /// Initiates pairing with a peer through the configured relay server by its `DeviceId`.
    pub async fn pair_via_relay(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        requested_caps: Vec<Capability>,
    ) -> Result<PairingHandle> {
        let rc = self
            .relay_client
            .read()
            .await
            .clone()
            .ok_or_else(|| SynkroError::Network("relay client not initialized".into()))?;
        let bridge_addr = rc.bridge_addr_for_peer(peer_id).await?;
        self.pair_with_addr_mode(bridge_addr, requested_caps, true)
            .await
    }

    /// Notifies the node that the host network changed (e.g. Wi-Fi <-> Cellular).
    /// Resets the relay socket, probes existing connections to evict dead interfaces,
    /// and triggers an immediate reconnect pass.
    pub async fn on_network_changed(self: &Arc<Self>) {
        if let Some(rc) = self.relay_client.read().await.as_ref() {
            rc.reset_connection().await;
        }
        let peers: Vec<(DeviceId, quinn::Connection)> = {
            let guard = self.active_peers.read().await;
            guard
                .iter()
                .map(|(id, ap)| (id.clone(), ap.conn.clone()))
                .collect()
        };
        for (pid, conn) in peers {
            let node = self.clone();
            tokio::spawn(async move {
                let alive = tokio::time::timeout(Duration::from_millis(1500), node.ping_peer(&pid))
                    .await
                    .map(|r| r.is_ok())
                    .unwrap_or(false);
                if !alive {
                    let stable_id = conn.stable_id();
                    conn.close(0u32.into(), b"network changed");
                    node.record_peer_disconnected(
                        &pid,
                        stable_id,
                        Some("network interface changed".into()),
                    )
                    .await;
                    node.reconnect_notify.notify_waiters();
                }
            });
        }
        self.reconnect_notify.notify_waiters();
    }

    async fn handle_incoming_connection(self: &Arc<Self>, conn: quinn::Connection) -> Result<()> {
        let peer_id = peer_device_id_from_connection(&conn)?;
        if self.security.is_revoked(&peer_id)? {
            conn.close(403u32.into(), b"device revoked");
            return Err(SynkroError::Revoked(format!(
                "rejected revoked peer {}",
                peer_id.short()
            )));
        }

        let is_trusted = matches!(
            self.storage.get_trusted_device(&peer_id)?,
            Some(ref r) if r.status == TrustStatus::Trusted
        );

        let remote_addr = conn.remote_address();
        let is_relay = if let Some(rc) = self.relay_client.read().await.as_ref() {
            rc.is_bridge_addr(remote_addr).await
        } else {
            false
        };
        if is_trusted {
            self.register_active_peer(&peer_id, conn.clone(), remote_addr, is_relay)
                .await;
        }

        self.run_connection_loop(peer_id, conn, is_trusted).await;
        Ok(())
    }

    async fn run_connection_loop(
        self: &Arc<Self>,
        peer_id: DeviceId,
        conn: quinn::Connection,
        is_trusted: bool,
    ) {
        let conn_id = conn.stable_id();
        let mut disconnect_err = None;

        loop {
            match conn.accept_bi().await {
                Ok((send, recv)) => {
                    let node = self.clone();
                    let pid = peer_id.clone();
                    let c = conn.clone();
                    tokio::spawn(async move {
                        if let Err(e) = node.handle_stream(pid, c, send, recv).await {
                            debug!("stream handler error: {e}");
                        }
                    });
                }
                Err(quinn::ConnectionError::ApplicationClosed(_))
                | Err(quinn::ConnectionError::LocallyClosed) => {
                    break;
                }
                Err(e) => {
                    disconnect_err = Some(e.to_string());
                    break;
                }
            }
        }

        if is_trusted {
            self.record_peer_disconnected(&peer_id, conn_id, disconnect_err)
                .await;
        }
    }

    async fn handle_stream(
        self: &Arc<Self>,
        peer_id: DeviceId,
        conn: quinn::Connection,
        mut send: quinn::SendStream,
        mut recv: quinn::RecvStream,
    ) -> Result<()> {
        // Re-check revocation on every stream.
        if self.security.is_revoked(&peer_id)? {
            let err_env = build_envelope(
                self.identity.device_id(),
                Some(&peer_id),
                None,
                error_payload(v1::ErrorCode::DeviceRevoked, "device revoked", false),
            );
            let _ = send_envelope(&mut send, &err_env).await;
            conn.close(403u32.into(), b"device revoked");
            return Err(SynkroError::Revoked("device revoked".into()));
        }

        let env = recv_envelope(&mut recv).await?;
        let now_ms = now_unix_millis();
        if let Err(e) = self.security.validate_incoming_envelope(&env, now_ms) {
            let err_env = build_envelope(
                self.identity.device_id(),
                Some(&peer_id),
                Some(env.message_id.clone()),
                error_payload(v1::ErrorCode::MalformedMessage, e.to_string(), false),
            );
            let _ = send_envelope(&mut send, &err_env).await;
            return Err(e);
        }

        if env.source_device_id != peer_id.as_str() {
            let err_env = build_envelope(
                self.identity.device_id(),
                Some(&peer_id),
                Some(env.message_id.clone()),
                error_payload(
                    v1::ErrorCode::Unauthorized,
                    "source_device_id does not match mTLS identity",
                    false,
                ),
            );
            let _ = send_envelope(&mut send, &err_env).await;
            return Err(SynkroError::Security(
                "envelope source_device_id mismatch".into(),
            ));
        }

        if !env.destination_device_id.is_empty()
            && env.destination_device_id != self.identity.device_id().as_str()
        {
            let err_env = build_envelope(
                self.identity.device_id(),
                Some(&peer_id),
                Some(env.message_id.clone()),
                error_payload(
                    v1::ErrorCode::Unauthorized,
                    "destination_device_id mismatch",
                    false,
                ),
            );
            let _ = send_envelope(&mut send, &err_env).await;
            return Err(SynkroError::Security(
                "envelope destination_device_id mismatch".into(),
            ));
        }

        let payload = env
            .payload
            .ok_or_else(|| SynkroError::Protocol("missing payload".into()))?;

        match payload {
            v1::envelope::Payload::Hello(hello) => {
                if hello.device_id != peer_id.as_str() {
                    let ack = v1::HelloAck {
                        accepted: false,
                        negotiated_version: 0,
                        device_id: self.identity.device_id().as_str().to_string(),
                        display_name: self.display_name.clone(),
                        platform: self.platform.as_str().to_string(),
                        app_version: env!("CARGO_PKG_VERSION").to_string(),
                        supported_capabilities: Vec::new(),
                        error_reason: "device_id mismatch".into(),
                    };
                    let ack_env = build_envelope(
                        self.identity.device_id(),
                        Some(&peer_id),
                        Some(env.message_id),
                        v1::envelope::Payload::HelloAck(ack),
                    );
                    send_envelope(&mut send, &ack_env).await?;
                    return Err(SynkroError::Security("Hello device_id mismatch".into()));
                }

                let ack =
                    match negotiate_version(hello.min_protocol_version, hello.max_protocol_version)
                    {
                        Ok(ver) => v1::HelloAck {
                            accepted: true,
                            negotiated_version: ver,
                            device_id: self.identity.device_id().as_str().to_string(),
                            display_name: self.display_name.clone(),
                            platform: self.platform.as_str().to_string(),
                            app_version: env!("CARGO_PKG_VERSION").to_string(),
                            supported_capabilities: vec![Capability::DeviceRead
                                .as_str()
                                .to_string()],
                            error_reason: String::new(),
                        },
                        Err(e) => v1::HelloAck {
                            accepted: false,
                            negotiated_version: 0,
                            device_id: self.identity.device_id().as_str().to_string(),
                            display_name: self.display_name.clone(),
                            platform: self.platform.as_str().to_string(),
                            app_version: env!("CARGO_PKG_VERSION").to_string(),
                            supported_capabilities: Vec::new(),
                            error_reason: e.to_string(),
                        },
                    };
                let ack_env = build_envelope(
                    self.identity.device_id(),
                    Some(&peer_id),
                    Some(env.message_id),
                    v1::envelope::Payload::HelloAck(ack),
                );
                send_envelope(&mut send, &ack_env).await?;

                // If the stream continues with a PairRequest (pairing flow), handle it on the same stream.
                if let Ok(next_env) = recv_envelope(&mut recv).await {
                    let now_ms = now_unix_millis();
                    self.security
                        .validate_incoming_envelope(&next_env, now_ms)?;
                    if next_env.source_device_id != peer_id.as_str() {
                        return Err(SynkroError::Security("source_device_id mismatch".into()));
                    }
                    if let Some(v1::envelope::Payload::PairRequest(req)) = next_env.payload {
                        self.handle_pairing_stream(
                            &peer_id,
                            req,
                            next_env.message_id,
                            &mut send,
                            &mut recv,
                        )
                        .await?;
                    }
                }
            }
            v1::envelope::Payload::PairRequest(req) => {
                self.handle_pairing_stream(&peer_id, req, env.message_id, &mut send, &mut recv)
                    .await?;
            }
            v1::envelope::Payload::Ping(ping) => {
                if let Err(e) = self.security.authorize(&peer_id, Capability::DeviceRead) {
                    let code = match e {
                        SynkroError::Revoked(_) => v1::ErrorCode::DeviceRevoked,
                        _ => v1::ErrorCode::Unauthorized,
                    };
                    let err_env = build_envelope(
                        self.identity.device_id(),
                        Some(&peer_id),
                        Some(env.message_id),
                        error_payload(code, e.to_string(), false),
                    );
                    let _ = send_envelope(&mut send, &err_env).await;
                    return Err(e);
                }

                let pong = v1::Pong {
                    sequence: ping.sequence,
                    echoed_sent_at_ms: ping.sent_at_ms,
                    responded_at_ms: now_unix_millis(),
                };
                let pong_env = build_envelope(
                    self.identity.device_id(),
                    Some(&peer_id),
                    Some(env.message_id),
                    v1::envelope::Payload::Pong(pong),
                );
                send_envelope(&mut send, &pong_env).await?;
            }
            v1::envelope::Payload::DeviceStatus(status) => {
                self.security.authorize(&peer_id, Capability::DeviceRead)?;
                self.events.publish(NodeEvent::DeviceStatusUpdated {
                    peer_device_id: peer_id.clone(),
                    battery_percent: status.battery_percent,
                    is_charging: status.is_charging,
                    network_type: status.network_type.clone(),
                });
                if let Some(handler) = self.inbound_handler.read().await.as_ref().cloned() {
                    let _ = handler
                        .handle_payload(
                            peer_id.clone(),
                            v1::envelope::Payload::DeviceStatus(status),
                        )
                        .await;
                }
            }
            payload @ (v1::envelope::Payload::FileOffer(_)
            | v1::envelope::Payload::FileAccept(_)
            | v1::envelope::Payload::FileReject(_)
            | v1::envelope::Payload::FileChunk(_)
            | v1::envelope::Payload::FileComplete(_)
            | v1::envelope::Payload::ClipboardUpdate(_)
            | v1::envelope::Payload::NotificationEvent(_)
            | v1::envelope::Payload::RemoteActionRequest(_)
            | v1::envelope::Payload::RemoteActionResponse(_)) => {
                if let Err(e) = self.security.authorize(&peer_id, Capability::DeviceRead) {
                    let err_env = build_envelope(
                        self.identity.device_id(),
                        Some(&peer_id),
                        Some(env.message_id),
                        error_payload(v1::ErrorCode::Unauthorized, e.to_string(), false),
                    );
                    let _ = send_envelope(&mut send, &err_env).await;
                    return Err(e);
                }
                if let Some(handler) = self.inbound_handler.read().await.as_ref().cloned() {
                    match handler.handle_payload(peer_id.clone(), payload).await {
                        Ok(Some(reply_payload)) => {
                            let reply_env = build_envelope(
                                self.identity.device_id(),
                                Some(&peer_id),
                                Some(env.message_id),
                                reply_payload,
                            );
                            send_envelope(&mut send, &reply_env).await?;
                        }
                        Ok(None) => {}
                        Err(e) => {
                            let code = match e {
                                SynkroError::Revoked(_) => v1::ErrorCode::DeviceRevoked,
                                SynkroError::Unauthorized(_) => v1::ErrorCode::Unauthorized,
                                _ => v1::ErrorCode::MalformedMessage,
                            };
                            let err_env = build_envelope(
                                self.identity.device_id(),
                                Some(&peer_id),
                                Some(env.message_id),
                                error_payload(code, e.to_string(), false),
                            );
                            let _ = send_envelope(&mut send, &err_env).await;
                        }
                    }
                }
            }
            v1::envelope::Payload::PairRevoke(rev) => {
                if rev.revoker_device_id != peer_id.as_str()
                    || rev.target_device_id != self.identity.device_id().as_str()
                {
                    return Err(SynkroError::Security(
                        "PairRevoke device_id mismatch".into(),
                    ));
                }
                let is_delete = rev.reason.contains("deleted");
                let reason = if rev.reason.is_empty() {
                    "revoked by peer".to_string()
                } else {
                    format!("revoked by peer: {}", rev.reason)
                };
                if is_delete {
                    let _ = self.storage.delete_trusted_device(&peer_id);
                } else {
                    let _ = self.security.revoke_device(&peer_id, &reason);
                }
                if let Some(active) = self.active_peers.write().await.remove(&peer_id) {
                    active.conn.close(403u32.into(), b"device removed");
                }
                if let Ok(mut diag) = self.diagnostics.lock() {
                    if is_delete {
                        diag.remove(&peer_id);
                    } else {
                        diag.insert(
                            peer_id.clone(),
                            PeerDiagnostics {
                                device_id: peer_id.clone(),
                                state: ConnectionState::Revoked,
                                remote_addr: None,
                                last_rtt_ms: None,
                                last_error: Some(reason),
                            },
                        );
                    }
                }
                self.events.publish(NodeEvent::PeerRevoked {
                    peer_device_id: peer_id.clone(),
                });
            }
            _ => {
                let err_env = build_envelope(
                    self.identity.device_id(),
                    Some(&peer_id),
                    Some(env.message_id),
                    error_payload(
                        v1::ErrorCode::Unauthorized,
                        "unsupported or unauthorized message type",
                        false,
                    ),
                );
                let _ = send_envelope(&mut send, &err_env).await;
            }
        }

        let _ = send.finish();
        Ok(())
    }

    async fn handle_pairing_stream(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        req: v1::PairRequest,
        req_msg_id: String,
        send: &mut quinn::SendStream,
        recv: &mut quinn::RecvStream,
    ) -> Result<()> {
        if req.initiator_device_id != peer_id.as_str() {
            return Err(SynkroError::Security(
                "PairRequest initiator_device_id does not match mTLS identity".into(),
            ));
        }
        let now_ms = now_unix_millis();
        let (challenge, short_code) = self.pairing.handle_pair_request(&req, now_ms)?;
        let session_id = req.session_id.clone();
        let peer_name = req.initiator_display_name.clone();

        let chal_env = build_envelope(
            self.identity.device_id(),
            Some(peer_id),
            Some(req_msg_id),
            v1::envelope::Payload::PairChallenge(challenge),
        );
        send_envelope(send, &chal_env).await?;

        // Expect PairVerify
        let verify_env = recv_envelope(recv).await?;
        let now_ms = now_unix_millis();
        self.security
            .validate_incoming_envelope(&verify_env, now_ms)?;
        if verify_env.source_device_id != peer_id.as_str() {
            return Err(SynkroError::Security("source_device_id mismatch".into()));
        }
        let verify = match verify_env.payload {
            Some(v1::envelope::Payload::PairVerify(v)) => v,
            _ => return Err(SynkroError::Pairing("expected PairVerify".into())),
        };
        let _view = self.pairing.handle_pair_verify(&verify, now_ms)?;

        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self
                .pending_approvals
                .lock()
                .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
            pending.insert(session_id.clone(), tx);
        }

        self.events.publish(NodeEvent::PairingRequested {
            session_id: session_id.clone(),
            peer_device_id: peer_id.clone(),
            peer_name: peer_name.clone(),
            short_code,
        });

        let pair_resp = match tokio::time::timeout(Duration::from_secs(120), rx).await {
            Ok(Ok(resp)) => resp,
            _ => {
                if let Ok(mut pending) = self.pending_approvals.lock() {
                    pending.remove(&session_id);
                }
                self.pairing
                    .reject_pairing(&session_id, "pairing approval timed out")?
            }
        };

        let resp_env = build_envelope(
            self.identity.device_id(),
            Some(peer_id),
            Some(verify_env.message_id),
            v1::envelope::Payload::PairResponse(pair_resp.clone()),
        );
        send_envelope(send, &resp_env).await?;

        if pair_resp.accepted {
            let _ = self.storage.update_connection_state(
                peer_id,
                None,
                ConnectionState::Disconnected,
                None,
            );
            self.events.publish(NodeEvent::PairingCompleted {
                peer_device_id: peer_id.clone(),
                peer_name,
            });
        }
        Ok(())
    }

    /// Initiates pairing with a peer at `addr` (scoped pairing-mode mTLS connection).
    pub async fn pair_with_addr(
        self: &Arc<Self>,
        addr: SocketAddr,
        requested_caps: Vec<Capability>,
    ) -> Result<PairingHandle> {
        self.pair_with_addr_mode(addr, requested_caps, false).await
    }

    async fn pair_with_addr_mode(
        self: &Arc<Self>,
        addr: SocketAddr,
        requested_caps: Vec<Capability>,
        is_relay: bool,
    ) -> Result<PairingHandle> {
        let client_config =
            build_quinn_client_config(&self.identity, self.security.clone(), None, true)?;
        let endpoint = self.get_or_create_client_endpoint()?;
        let connecting = endpoint
            .connect_with(client_config, addr, "synkro.local")
            .map_err(|e| SynkroError::Network(format!("connect error: {e}")))?;
        let conn = tokio::time::timeout(Duration::from_secs(6), connecting)
            .await
            .map_err(|_| {
                SynkroError::Network(format!(
                    "connection timed out (peer unreachable at {addr})"
                ))
            })?
            .map_err(|e| SynkroError::Network(format!("mTLS handshake failed: {e}")))?;

        let peer_id = peer_device_id_from_connection(&conn)?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| SynkroError::Network(format!("open_bi failed: {e}")))?;

        self.perform_hello(&mut send, &mut recv, Some(&peer_id))
            .await?;

        let now_ms = now_unix_millis();
        let req = self.pairing.start_pairing(requested_caps, now_ms)?;
        let session_id = req.session_id.clone();

        let req_env = build_envelope(
            self.identity.device_id(),
            Some(&peer_id),
            None,
            v1::envelope::Payload::PairRequest(req),
        );
        send_envelope(&mut send, &req_env).await?;

        let chal_env = recv_envelope(&mut recv).await?;
        let now_ms = now_unix_millis();
        self.security
            .validate_incoming_envelope(&chal_env, now_ms)?;
        let challenge = match chal_env.payload {
            Some(v1::envelope::Payload::PairChallenge(c)) => c,
            _ => return Err(SynkroError::Pairing("expected PairChallenge".into())),
        };
        let peer_name = challenge.responder_display_name.clone();

        let (verify, short_code) = self.pairing.handle_pair_challenge(&challenge, now_ms)?;
        let verify_env = build_envelope(
            self.identity.device_id(),
            Some(&peer_id),
            Some(chal_env.message_id),
            v1::envelope::Payload::PairVerify(verify),
        );
        send_envelope(&mut send, &verify_env).await?;

        let (done_tx, done_rx) = oneshot::channel();
        let node = self.clone();
        tokio::spawn(async move {
            let res = async {
                let resp_env = recv_envelope(&mut recv).await?;
                let now_ms = now_unix_millis();
                node.security
                    .validate_incoming_envelope(&resp_env, now_ms)?;
                let resp = match resp_env.payload {
                    Some(v1::envelope::Payload::PairResponse(r)) => r,
                    _ => return Err(SynkroError::Pairing("expected PairResponse".into())),
                };
                let paired_id = node.pairing.handle_pair_response(&resp, now_ms)?;
                let persisted_addr = if is_relay {
                    None
                } else {
                    Some(addr.to_string())
                };
                let _ = node.storage.update_connection_state(
                    &paired_id,
                    persisted_addr.as_deref(),
                    ConnectionState::Disconnected,
                    None,
                );
                node.events.publish(NodeEvent::PairingCompleted {
                    peer_device_id: paired_id.clone(),
                    peer_name,
                });
                let _ = send.finish();
                conn.close(0u32.into(), b"pairing complete");
                let node_for_connect = node.clone();
                let pid_for_connect = paired_id.clone();
                tokio::spawn(async move {
                    if is_relay {
                        let _ = node_for_connect.connect_via_relay(&pid_for_connect).await;
                    } else {
                        let _ = node_for_connect
                            .connect_with_backoff(&pid_for_connect, addr, 3, &BackoffPolicy::default())
                            .await;
                    }
                });
                Ok(paired_id)
            }
            .await;
            let _ = done_tx.send(res);
        });

        Ok(PairingHandle {
            session_id,
            short_code,
            peer_device_id: peer_id,
            completion: done_rx,
        })
    }

    /// Approves an incoming pairing request with the user-verified 6-digit short code.
    pub fn approve_pairing(
        &self,
        session_id: &str,
        short_code: &str,
        granted_caps: Option<Vec<Capability>>,
    ) -> Result<()> {
        let now_ms = now_unix_millis();
        let resp = self
            .pairing
            .approve_pairing(session_id, short_code, granted_caps, now_ms)?;
        let mut pending = self
            .pending_approvals
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        if let Some(tx) = pending.remove(session_id) {
            let _ = tx.send(resp);
        }
        Ok(())
    }

    /// Rejects an incoming pairing request explicitly.
    pub fn reject_pairing(&self, session_id: &str, reason: &str) -> Result<()> {
        let resp = self.pairing.reject_pairing(session_id, reason)?;
        let mut pending = self
            .pending_approvals
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        if let Some(tx) = pending.remove(session_id) {
            let _ = tx.send(resp);
        }
        Ok(())
    }

    /// Connects to an already-trusted peer with strict mTLS pinning (`allow_untrusted_for_pairing = false`).
    pub async fn connect_trusted(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        addr: SocketAddr,
    ) -> Result<()> {
        self.connect_trusted_with_mode(peer_id, addr, false).await
    }

    async fn connect_trusted_with_mode(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        addr: SocketAddr,
        is_relay: bool,
    ) -> Result<()> {
        if self.security.is_revoked(peer_id)? {
            return Err(SynkroError::Revoked(format!(
                "cannot connect to revoked peer {}",
                peer_id.short()
            )));
        }
        let peer_lock = {
            let mut guard = self
                .connect_locks
                .lock()
                .map_err(|_| SynkroError::Network("connect_locks poisoned".into()))?;
            guard
                .entry(peer_id.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let _guard = peer_lock.lock().await;
        if self.is_peer_connected(peer_id).await {
            let upgrading_to_direct = !is_relay && self.is_peer_connected_via_relay(peer_id).await;
            if !upgrading_to_direct {
                return Ok(());
            }
        }
        self.connect_trusted_inner(peer_id, addr, is_relay).await
    }

    async fn connect_trusted_inner(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        addr: SocketAddr,
        is_relay: bool,
    ) -> Result<()> {
        let client_config = build_quinn_client_config(
            &self.identity,
            self.security.clone(),
            Some(peer_id.clone()),
            false,
        )?;
        let endpoint = self.get_or_create_client_endpoint()?;
        let connecting = endpoint
            .connect_with(client_config, addr, "synkro.local")
            .map_err(|e| SynkroError::Network(format!("connect error: {e}")))?;
        let conn = tokio::time::timeout(Duration::from_secs(6), connecting)
            .await
            .map_err(|_| {
                SynkroError::Network(format!(
                    "connection timed out (peer unreachable at {addr})"
                ))
            })?
            .map_err(|e| SynkroError::Network(format!("mTLS handshake failed: {e}")))?;

        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| SynkroError::Network(format!("open_bi failed: {e}")))?;
        self.perform_hello(&mut send, &mut recv, Some(peer_id))
            .await?;
        let _ = send.finish();

        self.register_active_peer(peer_id, conn.clone(), addr, is_relay)
            .await;
        let node = self.clone();
        let pid = peer_id.clone();
        tokio::spawn(async move {
            node.run_connection_loop(pid, conn, true).await;
        });
        Ok(())
    }

    /// Connects to a trusted peer using bounded exponential backoff with jitter.
    pub async fn connect_with_backoff(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        addr: SocketAddr,
        max_attempts: u32,
        policy: &BackoffPolicy,
    ) -> Result<()> {
        let mut last_err = None;
        for attempt in 0..max_attempts {
            match self.connect_trusted(peer_id, addr).await {
                Ok(()) => return Ok(()),
                Err(e @ SynkroError::Revoked(_)) => return Err(e),
                Err(e) => {
                    warn!(
                        peer = %peer_id.short(),
                        attempt,
                        error = %e,
                        "reconnect attempt failed"
                    );
                    last_err = Some(e);
                    if attempt + 1 < max_attempts {
                        tokio::time::sleep(policy.next_delay(attempt)).await;
                    }
                }
            }
        }
        Err(last_err.unwrap_or_else(|| SynkroError::Network("reconnect exhausted".into())))
    }

    /// Sends an SKP `Ping` to an active peer and returns round-trip time in milliseconds.
    pub async fn ping_peer(&self, peer_id: &DeviceId) -> Result<u64> {
        if self.security.is_revoked(peer_id)? {
            return Err(SynkroError::Revoked("peer is revoked".into()));
        }
        let conn = {
            let guard = self.active_peers.read().await;
            guard
                .get(peer_id)
                .map(|p| p.conn.clone())
                .ok_or_else(|| SynkroError::Network("peer is not connected".into()))?
        };

        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| SynkroError::Network(format!("open_bi failed: {e}")))?;
        let seq = self.ping_seq.fetch_add(1, Ordering::Relaxed);
        let started = Instant::now();
        let ping_env = build_envelope(
            self.identity.device_id(),
            Some(peer_id),
            None,
            v1::envelope::Payload::Ping(v1::Ping {
                sequence: seq,
                sent_at_ms: now_unix_millis(),
            }),
        );
        send_envelope(&mut send, &ping_env).await?;
        let _ = send.finish();

        let pong_env = recv_envelope(&mut recv).await?;
        let now_ms = now_unix_millis();
        self.security
            .validate_incoming_envelope(&pong_env, now_ms)?;
        match pong_env.payload {
            Some(v1::envelope::Payload::Pong(p)) if p.sequence == seq => {
                let rtt_ms = started.elapsed().as_millis() as u64;
                if let Some(peer) = self.active_peers.write().await.get_mut(peer_id) {
                    peer.last_rtt_ms = Some(rtt_ms);
                }
                if let Ok(mut diag) = self.diagnostics.lock() {
                    if let Some(d) = diag.get_mut(peer_id) {
                        d.last_rtt_ms = Some(rtt_ms);
                    }
                }
                self.events.publish(NodeEvent::Heartbeat {
                    peer_device_id: peer_id.clone(),
                    rtt_ms,
                });
                Ok(rtt_ms)
            }
            Some(v1::envelope::Payload::ErrorResponse(err)) => Err(SynkroError::Protocol(format!(
                "peer error: {}",
                err.message
            ))),
            _ => Err(SynkroError::Protocol("expected Pong".into())),
        }
    }

    /// Revokes or deletes a peer, notifies it best-effort via `PairRevoke`, closes any active QUIC connection, and updates storage.
    pub async fn revoke_peer(&self, peer_id: &DeviceId, reason: &str) -> Result<bool> {
        let is_delete = reason.contains("deleted");
        let revoked = if is_delete {
            self.storage.delete_trusted_device(peer_id)?
        } else {
            self.security.revoke_device(peer_id, reason)?
        };
        if let Some(active) = self.active_peers.write().await.remove(peer_id) {
            let revoke_env = build_envelope(
                self.identity.device_id(),
                Some(peer_id),
                None,
                v1::envelope::Payload::PairRevoke(v1::PairRevoke {
                    revoker_device_id: self.identity.device_id().as_str().to_string(),
                    target_device_id: peer_id.as_str().to_string(),
                    reason: reason.to_string(),
                    revoked_at_ms: now_unix_millis(),
                }),
            );
            let _ = tokio::time::timeout(Duration::from_millis(200), async {
                if let Ok((mut send, _recv)) = active.conn.open_bi().await {
                    let _ = send_envelope(&mut send, &revoke_env).await;
                    let _ = send.finish();
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
            })
            .await;
            active.conn.close(403u32.into(), b"device removed");
        }
        if let Ok(mut diag) = self.diagnostics.lock() {
            if is_delete {
                diag.remove(peer_id);
            } else {
                diag.insert(
                    peer_id.clone(),
                    PeerDiagnostics {
                        device_id: peer_id.clone(),
                        state: ConnectionState::Revoked,
                        remote_addr: None,
                        last_rtt_ms: None,
                        last_error: Some(reason.to_string()),
                    },
                );
            }
        }
        self.events.publish(NodeEvent::PeerRevoked {
            peer_device_id: peer_id.clone(),
        });
        Ok(revoked)
    }

    pub fn diagnostics(&self) -> Vec<PeerDiagnostics> {
        self.diagnostics
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    pub async fn is_peer_connected(&self, peer_id: &DeviceId) -> bool {
        self.active_peers.read().await.contains_key(peer_id)
    }

    pub async fn is_peer_connected_via_relay(&self, peer_id: &DeviceId) -> bool {
        self.active_peers
            .read()
            .await
            .get(peer_id)
            .map(|p| p.is_relay)
            .unwrap_or(false)
    }

    pub async fn shutdown(&self) {
        if let Some(ep) = self.endpoint.write().await.take() {
            ep.close(0u32.into(), b"node shutdown");
        }
        self.active_peers.write().await.clear();
    }

    async fn perform_hello(
        &self,
        send: &mut quinn::SendStream,
        recv: &mut quinn::RecvStream,
        peer_id: Option<&DeviceId>,
    ) -> Result<u32> {
        let hello = v1::Hello {
            min_protocol_version: SKP_MIN_VERSION,
            max_protocol_version: SKP_MAX_VERSION,
            device_id: self.identity.device_id().as_str().to_string(),
            display_name: self.display_name.clone(),
            platform: self.platform.as_str().to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_capabilities: vec![Capability::DeviceRead.as_str().to_string()],
        };
        let env = build_envelope(
            self.identity.device_id(),
            peer_id,
            None,
            v1::envelope::Payload::Hello(hello),
        );
        send_envelope(send, &env).await?;

        let ack_env = recv_envelope(recv).await?;
        self.security
            .validate_incoming_envelope(&ack_env, now_unix_millis())?;
        match ack_env.payload {
            Some(v1::envelope::Payload::HelloAck(ack)) => {
                if !ack.accepted {
                    return Err(SynkroError::Protocol(format!(
                        "handshake rejected: {}",
                        ack.error_reason
                    )));
                }
                Ok(ack.negotiated_version)
            }
            _ => Err(SynkroError::Protocol("expected HelloAck".into())),
        }
    }

    fn get_or_create_client_endpoint(&self) -> Result<quinn::Endpoint> {
        if let Ok(guard) = self.endpoint.try_read() {
            if let Some(ep) = guard.as_ref() {
                return Ok(ep.clone());
            }
        }
        let addr: SocketAddr = "0.0.0.0:0".parse().unwrap();
        quinn::Endpoint::client(addr)
            .map_err(|e| SynkroError::Network(format!("failed to create client endpoint: {e}")))
    }

    async fn register_active_peer(
        &self,
        peer_id: &DeviceId,
        conn: quinn::Connection,
        addr: SocketAddr,
        is_relay: bool,
    ) {
        let new_stable_id = conn.stable_id();
        let old_conn = {
            let mut active = self.active_peers.write().await;
            let prev = active.insert(
                peer_id.clone(),
                ActivePeer {
                    conn,
                    last_rtt_ms: None,
                    is_relay,
                },
            );
            prev.map(|p| p.conn)
        };
        if let Some(old) = old_conn {
            if old.stable_id() != new_stable_id {
                old.close(0u32.into(), b"replaced by newer connection");
            }
        }
        // Never overwrite persisted LAN `last_addr` with an ephemeral local relay bridge (127.0.0.1:<port>).
        let persisted_addr = if is_relay {
            None
        } else {
            Some(addr.to_string())
        };
        let _ = self.storage.update_connection_state(
            peer_id,
            persisted_addr.as_deref(),
            ConnectionState::Connected,
            None,
        );
        if let Ok(mut diag) = self.diagnostics.lock() {
            diag.insert(
                peer_id.clone(),
                PeerDiagnostics {
                    device_id: peer_id.clone(),
                    state: ConnectionState::Connected,
                    remote_addr: Some(addr),
                    last_rtt_ms: None,
                    last_error: None,
                },
            );
        }
        self.events.publish(NodeEvent::ConnectionChanged {
            peer_device_id: peer_id.clone(),
            state: ConnectionState::Connected,
            detail: Some(addr.to_string()),
        });
    }

    async fn record_peer_disconnected(
        &self,
        peer_id: &DeviceId,
        conn_stable_id: usize,
        err: Option<String>,
    ) {
        {
            let mut active = self.active_peers.write().await;
            match active.get(peer_id) {
                Some(current) if current.conn.stable_id() == conn_stable_id => {
                    active.remove(peer_id);
                }
                _ => return,
            }
        }
        let _ = self.storage.update_connection_state(
            peer_id,
            None,
            ConnectionState::Disconnected,
            err.as_deref(),
        );
        if let Ok(mut diag) = self.diagnostics.lock() {
            if let Some(d) = diag.get_mut(peer_id) {
                d.state = ConnectionState::Disconnected;
                d.last_error = err.clone();
            }
        }
        self.events.publish(NodeEvent::ConnectionChanged {
            peer_device_id: peer_id.clone(),
            state: ConnectionState::Disconnected,
            detail: err,
        });
    }

    /// Sends an SKP payload to an active peer without awaiting a response.
    pub async fn send_payload(
        &self,
        peer_id: &DeviceId,
        payload: v1::envelope::Payload,
    ) -> Result<()> {
        if self.security.is_revoked(peer_id)? {
            return Err(SynkroError::Revoked("peer is revoked".into()));
        }
        let conn = {
            let guard = self.active_peers.read().await;
            guard
                .get(peer_id)
                .map(|p| p.conn.clone())
                .ok_or_else(|| SynkroError::Network("peer is not connected".into()))?
        };
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| SynkroError::Network(format!("open_bi failed: {e}")))?;
        let env = build_envelope(self.identity.device_id(), Some(peer_id), None, payload);
        send_envelope(&mut send, &env).await?;
        let _ = send.finish();
        let mut ack_buf = [0u8; 64];
        let _ = recv.read(&mut ack_buf).await;
        Ok(())
    }

    /// Sends an SKP payload to an active peer and awaits a response envelope.
    pub async fn send_request(
        &self,
        peer_id: &DeviceId,
        payload: v1::envelope::Payload,
    ) -> Result<v1::envelope::Payload> {
        if self.security.is_revoked(peer_id)? {
            return Err(SynkroError::Revoked("peer is revoked".into()));
        }
        let conn = {
            let guard = self.active_peers.read().await;
            guard
                .get(peer_id)
                .map(|p| p.conn.clone())
                .ok_or_else(|| SynkroError::Network("peer is not connected".into()))?
        };
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| SynkroError::Network(format!("open_bi failed: {e}")))?;
        let env = build_envelope(self.identity.device_id(), Some(peer_id), None, payload);
        send_envelope(&mut send, &env).await?;
        let _ = send.finish();

        let resp_env = recv_envelope(&mut recv).await?;
        self.security
            .validate_incoming_envelope(&resp_env, now_unix_millis())?;
        match resp_env.payload {
            Some(v1::envelope::Payload::ErrorResponse(err)) => {
                Err(SynkroError::Protocol(err.message))
            }
            Some(p) => Ok(p),
            None => Err(SynkroError::Protocol("empty response payload".into())),
        }
    }

    /// Starts a background auto-connect / reconnect loop that connects to trusted peers
    /// whenever they are discovered or have a persisted `last_addr`.
    pub fn start_auto_reconnect_loop(self: &Arc<Self>) {
        {
            let Ok(mut started) = self.auto_reconnect_started.lock() else {
                return;
            };
            if *started {
                return;
            }
            *started = true;
        }

        let node = self.clone();
        let mut rx = self.events.subscribe();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(6));
            loop {
                tokio::select! {
                    ev_res = rx.recv() => {
                        if let Ok(NodeEvent::PeerDiscovered(peer)) = ev_res {
                            if let Ok(Some(trusted)) = node.storage.get_trusted_device(&peer.device_id) {
                                if trusted.status == TrustStatus::Trusted {
                                    if let Some(addr) = peer.addrs.iter().copied().find(|a| !a.ip().is_loopback()) {
                                        let connected = node.is_peer_connected(&peer.device_id).await;
                                        let via_relay = node.is_peer_connected_via_relay(&peer.device_id).await;
                                        if !connected || via_relay {
                                            let _ = node.storage.update_connection_state(
                                                &peer.device_id,
                                                Some(&addr.to_string()),
                                                if connected { ConnectionState::Connected } else { ConnectionState::Disconnected },
                                                None,
                                            );
                                            let n = node.clone();
                                            let pid = peer.device_id.clone();
                                            tokio::spawn(async move {
                                                let _ = tokio::time::timeout(
                                                    Duration::from_secs(4),
                                                    n.connect_with_backoff(&pid, addr, 2, &BackoffPolicy::default()),
                                                ).await;
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ = node.reconnect_notify.notified() => {
                        node.run_reconnect_pass().await;
                    }
                    _ = interval.tick() => {
                        node.run_reconnect_pass().await;
                    }
                }
            }
        });
    }

    async fn run_reconnect_pass(self: &Arc<Self>) {
        let Ok(trusted_list) = self.storage.list_trusted_devices() else {
            return;
        };
        for peer in trusted_list {
            if peer.status != TrustStatus::Trusted {
                continue;
            }
            let connected = self.is_peer_connected(&peer.device_id).await;
            let via_relay = self.is_peer_connected_via_relay(&peer.device_id).await;
            if connected && !via_relay {
                continue;
            }

            let node = self.clone();
            let pid = peer.device_id.clone();
            let remote_ep = peer.remote_endpoint.clone();
            tokio::spawn(async move {
                // 1. Always prefer direct LAN address (including upgrading from relay -> LAN)
                if let Ok(Some(conn_rec)) = node.storage.get_connection_state(&pid) {
                    if let Some(addr_str) = conn_rec.last_addr {
                        if let Ok(addr) = addr_str.parse::<SocketAddr>() {
                            if !addr.ip().is_loopback() {
                                let res = tokio::time::timeout(
                                    Duration::from_millis(2500),
                                    node.connect_trusted(&pid, addr),
                                )
                                .await;
                                if matches!(res, Ok(Ok(()))) {
                                    return;
                                }
                            }
                        }
                    }
                }

                // If already connected via relay and direct LAN wasn't reachable, keep relay alive
                if via_relay {
                    return;
                }

                // 2. Try explicit remote endpoint (DDNS / Tailscale / port-forward)
                if let Some(ep) = remote_ep {
                    let res = tokio::time::timeout(
                        Duration::from_secs(3),
                        node.connect_trusted_endpoint(&pid, &ep),
                    )
                    .await;
                    if matches!(res, Ok(Ok(()))) {
                        return;
                    }
                }

                // 3. Fall back to configured cloud/UDP relay
                if node.relay_endpoint().is_some() {
                    let _ = tokio::time::timeout(
                        Duration::from_secs(5),
                        node.connect_via_relay(&pid),
                    )
                    .await;
                }
            });
        }
    }

    pub fn skp_version(&self) -> u32 {
        SKP_VERSION_1
    }
}
