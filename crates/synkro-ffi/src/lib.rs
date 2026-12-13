use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use synkro_automation::SynkroServices;
use synkro_core::{Capability, DeviceId, Platform, SynkroError, SKP_VERSION_1};
use synkro_discovery::{DiscoveryService, SYNKRO_MDNS_SERVICE_TYPE};
use synkro_events::{DiscoveredPeerInfo, EventBus, NodeEvent};
use synkro_identity::DeviceIdentity;
use synkro_network::NetworkNode;
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::Storage;
use thiserror::Error;
use tokio::runtime::Runtime;
use tokio::sync::broadcast;

uniffi::setup_scaffolding!();

#[derive(Debug, Error, uniffi::Error)]
pub enum SynkroFfiError {
    #[error("invalid argument: {reason}")]
    InvalidArgument { reason: String },
    #[error("identity error: {reason}")]
    Identity { reason: String },
    #[error("storage error: {reason}")]
    Storage { reason: String },
    #[error("network error: {reason}")]
    Network { reason: String },
    #[error("security error: {reason}")]
    Security { reason: String },
    #[error("pairing error: {reason}")]
    Pairing { reason: String },
    #[error("runtime error: {reason}")]
    Runtime { reason: String },
}

impl From<SynkroError> for SynkroFfiError {
    fn from(err: SynkroError) -> Self {
        match err {
            SynkroError::InvalidDeviceId(reason) | SynkroError::InvalidCapability(reason) => {
                Self::InvalidArgument { reason }
            }
            SynkroError::Identity(reason) => Self::Identity { reason },
            SynkroError::Storage(reason) => Self::Storage { reason },
            SynkroError::Security(reason)
            | SynkroError::Unauthorized(reason)
            | SynkroError::Revoked(reason) => Self::Security { reason },
            SynkroError::Pairing(reason) => Self::Pairing { reason },
            SynkroError::Network(reason)
            | SynkroError::Discovery(reason)
            | SynkroError::Timeout(reason)
            | SynkroError::Protocol(reason) => Self::Network { reason },
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroNodeInfo {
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

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroDiscoveredPeer {
    pub device_id: String,
    pub short_id: String,
    pub display_name: String,
    pub platform: String,
    pub protocol_version: u32,
    pub addrs: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroTrustedPeer {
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

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroFileTransfer {
    pub transfer_id: String,
    pub peer_device_id: String,
    pub direction: String,
    pub file_name: String,
    pub total_bytes: u64,
    pub transferred_bytes: u64,
    pub sha256_hex: String,
    pub dest_path: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroClipboardEvent {
    pub id: i64,
    pub origin_device_id: String,
    pub update_id: String,
    pub text: String,
    pub direction: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroNotificationEvent {
    pub id: i64,
    pub peer_device_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroDevicePolicy {
    pub device_id: String,
    pub clipboard_sync_enabled: bool,
    pub notification_sync_enabled: bool,
    pub updated_at: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroRemoteActionResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroWorkflow {
    pub id: String,
    pub name: String,
    pub schema_version: u32,
    pub enabled: bool,
    pub definition_json: String,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroWorkflowRun {
    pub run_id: String,
    pub workflow_id: String,
    pub trigger_type: String,
    pub status: String,
    pub started_at: u64,
    pub finished_at: Option<u64>,
    pub log_json: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroPairingHandle {
    pub session_id: String,
    pub short_code: String,
    pub peer_device_id: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SynkroAuditEvent {
    pub id: i64,
    pub event_type: String,
    pub peer_device_id: Option<String>,
    pub details: String,
    pub created_at: u64,
}

#[uniffi::export(with_foreign)]
pub trait SynkroEventListener: Send + Sync {
    fn on_peer_discovered(&self, peer: SynkroDiscoveredPeer);
    fn on_peer_lost(&self, device_id: String);
    fn on_pairing_requested(
        &self,
        session_id: String,
        peer_device_id: String,
        peer_name: String,
        short_code: String,
    );
    fn on_pairing_completed(&self, peer_device_id: String, peer_name: String);
    fn on_connection_changed(&self, peer_device_id: String, state: String, detail: Option<String>);
    fn on_heartbeat(&self, peer_device_id: String, rtt_ms: u64);
    fn on_peer_revoked(&self, peer_device_id: String);
    fn on_diagnostic(&self, level: String, message: String);
    fn on_file_offer(
        &self,
        transfer_id: String,
        peer_device_id: String,
        file_name: String,
        total_bytes: u64,
        sha256_hex: String,
    );
    fn on_file_progress(
        &self,
        transfer_id: String,
        peer_device_id: String,
        file_name: String,
        transferred_bytes: u64,
        total_bytes: u64,
        status: String,
    );
    fn on_file_completed(
        &self,
        transfer_id: String,
        peer_device_id: String,
        file_name: String,
        dest_path: Option<String>,
        ok: bool,
        error: Option<String>,
    );
    fn on_clipboard_updated(&self, origin_device_id: String, update_id: String, text: String);
    fn on_notification_received(
        &self,
        peer_device_id: String,
        app_name: String,
        title: String,
        body: String,
        timestamp_ms: u64,
    );
    fn on_device_status_updated(
        &self,
        peer_device_id: String,
        battery_percent: i32,
        is_charging: bool,
        network_type: String,
    );
    fn on_remote_action_requested(
        &self,
        request_id: String,
        peer_device_id: String,
        action_type: String,
        target_arg: String,
    );
    fn on_workflow_run_updated(
        &self,
        run_id: String,
        workflow_id: String,
        status: String,
        error: Option<String>,
    );
}

/// Generates a fresh 32-byte Ed25519 secret seed for AndroidKeyStore wrapping.
#[uniffi::export]
pub fn generate_ed25519_secret() -> Vec<u8> {
    DeviceIdentity::generate().secret_bytes().to_vec()
}

#[derive(uniffi::Object)]
pub struct SynkroNodeController {
    runtime: Runtime,
    display_name: String,
    platform: Platform,
    listen_port: u16,
    node: Arc<NetworkNode>,
    services: Arc<SynkroServices>,
    storage: Arc<Storage>,
    events: EventBus,
    discovery: Mutex<Option<Arc<DiscoveryService>>>,
    external_discovered: Mutex<HashMap<DeviceId, DiscoveredPeerInfo>>,
    listener: Arc<dyn SynkroEventListener>,
    started: Mutex<bool>,
}

#[uniffi::export]
impl SynkroNodeController {
    #[uniffi::constructor]
    pub fn new(
        data_dir: String,
        display_name: String,
        identity_secret_bytes: Vec<u8>,
        listen_port: u16,
        listener: Arc<dyn SynkroEventListener>,
    ) -> Result<Arc<Self>, SynkroFfiError> {
        let secret: [u8; 32] =
            identity_secret_bytes
                .try_into()
                .map_err(|_| SynkroFfiError::InvalidArgument {
                    reason: "identity_secret_bytes must be exactly 32 bytes".into(),
                })?;

        let identity = Arc::new(DeviceIdentity::from_secret_bytes(&secret)?);
        let data_path = PathBuf::from(&data_dir);
        let db_path = data_path.join("synkro.db");
        let storage = Arc::new(Storage::open(db_path)?);
        let platform = Platform::current();
        storage.upsert_local_device(
            identity.device_id(),
            &display_name,
            platform,
            &identity.public_key_bytes(),
        )?;

        let security = Arc::new(SecurityManager::new(identity.clone(), storage.clone()));
        let pairing = Arc::new(PairingManager::new(
            &display_name,
            platform,
            security.clone(),
        ));
        let events = EventBus::default();
        let node = NetworkNode::new(
            &display_name,
            platform,
            identity.clone(),
            storage.clone(),
            security.clone(),
            pairing,
            events.clone(),
        );
        let services = SynkroServices::new(
            identity.device_id().clone(),
            platform,
            data_path.join("downloads"),
            storage.clone(),
            security,
            events.clone(),
            node.clone(),
        );

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("synkro-ffi-rt")
            .build()
            .map_err(|e| SynkroFfiError::Runtime {
                reason: format!("failed to build tokio runtime: {e}"),
            })?;

        runtime.block_on(node.set_inbound_handler(services.clone()));

        Ok(Arc::new(Self {
            runtime,
            display_name,
            platform,
            listen_port,
            node,
            services,
            storage,
            events,
            discovery: Mutex::new(None),
            external_discovered: Mutex::new(HashMap::new()),
            listener,
            started: Mutex::new(false),
        }))
    }

    pub fn start(&self) -> Result<String, SynkroFfiError> {
        let mut started_guard = self.started.lock().map_err(|_| SynkroFfiError::Runtime {
            reason: "controller lock poisoned".into(),
        })?;
        if *started_guard {
            if let Some(addr) = self.runtime.block_on(self.node.local_addr()) {
                return Ok(addr.to_string());
            }
        }

        let bind_addr: SocketAddr =
            format!("0.0.0.0:{}", self.listen_port)
                .parse()
                .map_err(|e| SynkroFfiError::InvalidArgument {
                    reason: format!("invalid listen_port: {e}"),
                })?;

        let _ = self.storage.clear_revoked_devices();
        let listen_addr = self
            .runtime
            .block_on(self.node.start(bind_addr, true))
            .map_err(SynkroFfiError::from)?;
        let _guard = self.runtime.enter();
        self.node.start_auto_reconnect_loop();

        let mut rx = self.events.subscribe();
        let listener = self.listener.clone();
        self.runtime.spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => dispatch_event(&*listener, ev),
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        listener.on_diagnostic(
                            "warn".into(),
                            format!("event stream lagged by {skipped} events"),
                        );
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        let discovery_res = self.runtime.block_on(async {
            let disc = DiscoveryService::new(self.node.device_id().clone(), self.events.clone())?;
            disc.advertise(&self.display_name, self.platform, listen_addr.port())?;
            disc.start_browsing()?;
            Ok::<_, SynkroError>(Arc::new(disc))
        });

        match discovery_res {
            Ok(disc) => {
                if let Ok(mut guard) = self.discovery.lock() {
                    *guard = Some(disc);
                }
            }
            Err(e) => {
                self.listener
                    .on_diagnostic("warn".into(), format!("mDNS discovery unavailable: {e}"));
            }
        }

        *started_guard = true;
        Ok(listen_addr.to_string())
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.discovery.lock() {
            if let Some(disc) = guard.take() {
                disc.shutdown();
            }
        }
        self.runtime.block_on(self.node.shutdown());
        if let Ok(mut started_guard) = self.started.lock() {
            *started_guard = false;
        }
    }

    pub fn node_info(&self) -> SynkroNodeInfo {
        let listen_addr = self
            .runtime
            .block_on(self.node.local_addr())
            .map(|a| a.to_string());
        let external_addr = self
            .runtime
            .block_on(self.node.external_addr())
            .map(|a| a.to_string());
        let relay_addr = self.node.relay_endpoint();
        SynkroNodeInfo {
            device_id: self.node.device_id().as_str().to_string(),
            short_id: self.node.device_id().short().to_string(),
            display_name: self.display_name.clone(),
            platform: self.platform.as_str().to_string(),
            listen_addr,
            external_addr,
            relay_addr,
            protocol_version: SKP_VERSION_1,
            mdns_service: SYNKRO_MDNS_SERVICE_TYPE.to_string(),
        }
    }

    pub fn discovered_peers(&self) -> Vec<SynkroDiscoveredPeer> {
        let mut by_id: HashMap<String, SynkroDiscoveredPeer> = HashMap::new();
        if let Some(disc) = self.discovery.lock().ok().and_then(|g| g.clone()) {
            for p in disc.discovered_peers() {
                let id = p.device_id.as_str().to_string();
                by_id.insert(
                    id.clone(),
                    SynkroDiscoveredPeer {
                        short_id: p.device_id.short().to_string(),
                        device_id: id,
                        display_name: p.display_name,
                        platform: p.platform.as_str().to_string(),
                        protocol_version: p.protocol_version,
                        addrs: p.addrs.into_iter().map(|a| a.to_string()).collect(),
                    },
                );
            }
        }
        if let Ok(ext) = self.external_discovered.lock() {
            for (did, p) in ext.iter() {
                let id = did.as_str().to_string();
                by_id.insert(
                    id.clone(),
                    SynkroDiscoveredPeer {
                        short_id: did.short().to_string(),
                        device_id: id,
                        display_name: p.display_name.clone(),
                        platform: p.platform.as_str().to_string(),
                        protocol_version: p.protocol_version,
                        addrs: p.addrs.iter().map(|a| a.to_string()).collect(),
                    },
                );
            }
        }
        by_id.into_values().collect()
    }

    pub fn register_discovered_peer(
        &self,
        device_id: String,
        display_name: String,
        platform: String,
        protocol_version: u32,
        addrs: Vec<String>,
    ) -> Result<(), SynkroFfiError> {
        let parsed_id = DeviceId::parse(&device_id)?;
        if &parsed_id == self.node.device_id() {
            return Ok(());
        }
        let parsed_addrs: Vec<SocketAddr> = addrs
            .into_iter()
            .filter_map(|a| a.parse::<SocketAddr>().ok())
            .collect();
        if parsed_addrs.is_empty() {
            return Ok(());
        }
        let parsed_platform = Platform::from_str(&platform).unwrap_or(Platform::Unknown);
        let info = DiscoveredPeerInfo {
            device_id: parsed_id.clone(),
            display_name,
            platform: parsed_platform,
            protocol_version,
            addrs: parsed_addrs,
        };
        if let Ok(mut ext) = self.external_discovered.lock() {
            ext.insert(parsed_id, info.clone());
        }
        self.events.publish(NodeEvent::PeerDiscovered(info));
        Ok(())
    }

    pub fn unregister_discovered_peer(&self, device_id: String) -> Result<(), SynkroFfiError> {
        let parsed_id = DeviceId::parse(&device_id)?;
        if let Ok(mut ext) = self.external_discovered.lock() {
            ext.remove(&parsed_id);
        }
        self.events.publish(NodeEvent::PeerLost {
            device_id: parsed_id,
        });
        Ok(())
    }

    pub fn trusted_peers(&self) -> Result<Vec<SynkroTrustedPeer>, SynkroFfiError> {
        let records = self.storage.list_trusted_devices()?;
        let diags = self.node.diagnostics();
        let mut out = Vec::with_capacity(records.len());

        for rec in records {
            let online = self
                .runtime
                .block_on(self.node.is_peer_connected(&rec.device_id));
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
            let status_opt = self.services.sync.get_peer_status(&rec.device_id);
            let policy = self.storage.get_device_policy(&rec.device_id).ok();

            out.push(SynkroTrustedPeer {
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
        Ok(out)
    }

    pub fn pair_with_addr(&self, addr: String) -> Result<SynkroPairingHandle, SynkroFfiError> {
        let trimmed = addr.trim();
        let parsed: SocketAddr = match trimmed.parse() {
            Ok(a) => a,
            Err(_) => self
                .runtime
                .block_on(tokio::net::lookup_host(trimmed))
                .map_err(|e| SynkroFfiError::InvalidArgument {
                    reason: format!("failed to resolve '{trimmed}': {e}"),
                })?
                .find(|a| a.is_ipv4())
                .ok_or_else(|| SynkroFfiError::InvalidArgument {
                    reason: format!("no IPv4 address for '{trimmed}'"),
                })?,
        };
        let handle = self.runtime.block_on(
            self.node
                .pair_with_addr(parsed, Capability::standard_pairing_set()),
        )?;

        let dto = SynkroPairingHandle {
            session_id: handle.session_id,
            short_code: handle.short_code,
            peer_device_id: handle.peer_device_id.as_str().to_string(),
        };

        let listener = self.listener.clone();
        self.runtime.spawn(async move {
            match handle.completion.await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => {
                    listener.on_diagnostic("error".into(), format!("Pairing failed: {e}"));
                }
                Err(_) => {
                    listener.on_diagnostic("warn".into(), "Pairing cancelled".into());
                }
            }
        });

        Ok(dto)
    }

    pub fn approve_pairing(
        &self,
        session_id: String,
        short_code: String,
    ) -> Result<(), SynkroFfiError> {
        self.node.approve_pairing(&session_id, &short_code, None)?;
        Ok(())
    }

    pub fn reject_pairing(&self, session_id: String, reason: String) -> Result<(), SynkroFfiError> {
        self.node.reject_pairing(&session_id, &reason)?;
        Ok(())
    }

    pub fn connect_trusted(&self, device_id: String, addr: String) -> Result<(), SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        self.runtime
            .block_on(self.node.connect_trusted_endpoint(&peer_id, &addr))?;
        Ok(())
    }

    pub fn set_peer_remote_endpoint(
        &self,
        device_id: String,
        remote_endpoint: Option<String>,
    ) -> Result<(), SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let cleaned = remote_endpoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        self.storage.set_peer_remote_endpoint(&peer_id, cleaned)?;
        if let Some(ep) = cleaned {
            let n = self.node.clone();
            let ep_s = ep.to_string();
            self.runtime.spawn(async move {
                let _ = n.connect_trusted_endpoint(&peer_id, &ep_s).await;
            });
        }
        Ok(())
    }

    pub fn set_relay_addr(&self, relay_addr: Option<String>) -> Result<(), SynkroFfiError> {
        let cleaned = relay_addr
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        self.runtime
            .block_on(self.node.set_relay_endpoint(cleaned))?;
        Ok(())
    }

    pub fn connect_via_relay(&self, device_id: String) -> Result<(), SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        self.runtime
            .block_on(self.node.connect_via_relay(&peer_id))?;
        Ok(())
    }

    pub fn pair_via_relay(&self, device_id: String) -> Result<SynkroPairingHandle, SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let handle = self.runtime.block_on(
            self.node
                .pair_via_relay(&peer_id, Capability::standard_pairing_set()),
        )?;
        let dto = SynkroPairingHandle {
            session_id: handle.session_id,
            short_code: handle.short_code,
            peer_device_id: handle.peer_device_id.as_str().to_string(),
        };
        let listener = self.listener.clone();
        self.runtime.spawn(async move {
            match handle.completion.await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => {
                    listener.on_diagnostic("error".into(), format!("Relay pairing failed: {e}"));
                }
                Err(_) => {
                    listener.on_diagnostic("warn".into(), "Relay pairing cancelled".into());
                }
            }
        });
        Ok(dto)
    }

    pub fn on_network_changed(&self) -> Result<(), SynkroFfiError> {
        let disc = self
            .discovery
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(d) = disc {
            let _ = d.refresh();
        }
        self.runtime.block_on(self.node.on_network_changed());
        Ok(())
    }

    pub fn ping_peer(&self, device_id: String) -> Result<u64, SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let rtt = self.runtime.block_on(self.node.ping_peer(&peer_id))?;
        Ok(rtt)
    }

    pub fn revoke_peer(&self, device_id: String, reason: String) -> Result<bool, SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let revoked = self
            .runtime
            .block_on(self.node.revoke_peer(&peer_id, &reason))?;
        Ok(revoked)
    }

    pub fn set_capability(
        &self,
        device_id: String,
        capability: String,
        granted: bool,
    ) -> Result<(), SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let cap = Capability::from_str(&capability)?;
        self.storage.set_capability(&peer_id, cap, granted)?;
        let _ = self.storage.record_audit_event(
            "capability_updated",
            Some(&peer_id),
            &format!("{}={}", cap.as_str(), granted),
        );
        Ok(())
    }

    pub fn audit_events(&self, limit: u32) -> Result<Vec<SynkroAuditEvent>, SynkroFfiError> {
        let events = self.storage.list_audit_events(limit.min(500) as usize)?;
        Ok(events
            .into_iter()
            .map(|e| SynkroAuditEvent {
                id: e.id,
                event_type: e.event_type,
                peer_device_id: e.peer_device_id,
                details: e.details,
                created_at: e.created_at,
            })
            .collect())
    }

    pub fn set_download_dir(&self, path: String) -> Result<(), SynkroFfiError> {
        self.services.files.set_download_dir(PathBuf::from(path))?;
        Ok(())
    }

    pub fn send_file(
        &self,
        device_id: String,
        file_path: String,
    ) -> Result<String, SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let tid = self.runtime.block_on(
            self.services
                .files
                .send_file(&peer_id, std::path::Path::new(&file_path)),
        )?;
        Ok(tid)
    }

    pub fn accept_transfer(
        &self,
        transfer_id: String,
        dest_dir: Option<String>,
    ) -> Result<String, SynkroFfiError> {
        let dir_path = dest_dir.map(PathBuf::from);
        let path = self.runtime.block_on(
            self.services
                .files
                .accept_transfer(&transfer_id, dir_path.as_deref()),
        )?;
        Ok(path.display().to_string())
    }

    pub fn reject_transfer(
        &self,
        transfer_id: String,
        reason: String,
    ) -> Result<(), SynkroFfiError> {
        self.runtime
            .block_on(self.services.files.reject_transfer(&transfer_id, &reason))?;
        Ok(())
    }

    pub fn list_transfers(&self, limit: u32) -> Result<Vec<SynkroFileTransfer>, SynkroFfiError> {
        let rows = self.storage.list_file_transfers(limit.min(500) as usize)?;
        Ok(rows
            .into_iter()
            .map(|r| SynkroFileTransfer {
                transfer_id: r.transfer_id,
                peer_device_id: r.peer_device_id,
                direction: r.direction,
                file_name: r.file_name,
                total_bytes: r.total_bytes,
                transferred_bytes: r.transferred_bytes,
                sha256_hex: r.sha256_hex,
                dest_path: r.dest_path,
                status: r.status,
                error: r.error,
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
            .collect())
    }

    pub fn push_clipboard(&self, text: String) -> Result<String, SynkroFfiError> {
        let uid = self
            .runtime
            .block_on(self.services.sync.push_clipboard(&text))?;
        Ok(uid)
    }

    pub fn list_clipboard_events(
        &self,
        limit: u32,
    ) -> Result<Vec<SynkroClipboardEvent>, SynkroFfiError> {
        let rows = self
            .storage
            .list_clipboard_events(limit.min(500) as usize)?;
        Ok(rows
            .into_iter()
            .map(|r| SynkroClipboardEvent {
                id: r.id,
                origin_device_id: r.origin_device_id,
                update_id: r.update_id,
                text: r.text,
                direction: r.direction,
                created_at: r.created_at,
            })
            .collect())
    }

    pub fn get_device_policy(
        &self,
        device_id: String,
    ) -> Result<SynkroDevicePolicy, SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let p = self.storage.get_device_policy(&peer_id)?;
        Ok(SynkroDevicePolicy {
            device_id: p.device_id,
            clipboard_sync_enabled: p.clipboard_sync_enabled,
            notification_sync_enabled: p.notification_sync_enabled,
            updated_at: p.updated_at,
        })
    }

    pub fn set_device_policy(
        &self,
        device_id: String,
        clipboard_sync_enabled: Option<bool>,
        notification_sync_enabled: Option<bool>,
    ) -> Result<SynkroDevicePolicy, SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let p = self.storage.set_device_policy(
            &peer_id,
            clipboard_sync_enabled,
            notification_sync_enabled,
        )?;
        Ok(SynkroDevicePolicy {
            device_id: p.device_id,
            clipboard_sync_enabled: p.clipboard_sync_enabled,
            notification_sync_enabled: p.notification_sync_enabled,
            updated_at: p.updated_at,
        })
    }

    pub fn send_notification(
        &self,
        device_id: String,
        app_name: String,
        title: String,
        body: String,
    ) -> Result<(), SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        self.runtime.block_on(
            self.services
                .sync
                .send_notification_to_peer(&peer_id, &app_name, &title, &body),
        )?;
        Ok(())
    }

    pub fn broadcast_notification(
        &self,
        app_name: String,
        title: String,
        body: String,
    ) -> Result<(), SynkroFfiError> {
        self.runtime.block_on(
            self.services
                .sync
                .broadcast_notification(&app_name, &title, &body),
        )?;
        Ok(())
    }

    pub fn list_notifications(
        &self,
        limit: u32,
    ) -> Result<Vec<SynkroNotificationEvent>, SynkroFfiError> {
        let rows = self
            .storage
            .list_notification_events(limit.min(500) as usize)?;
        Ok(rows
            .into_iter()
            .map(|r| SynkroNotificationEvent {
                id: r.id,
                peer_device_id: r.peer_device_id,
                app_name: r.app_name,
                title: r.title,
                body: r.body,
                created_at: r.created_at,
            })
            .collect())
    }

    pub fn broadcast_status(
        &self,
        battery_percent: i32,
        is_charging: bool,
        network_type: String,
    ) -> Result<(), SynkroFfiError> {
        self.runtime
            .block_on(self.services.sync.broadcast_device_status(
                battery_percent,
                is_charging,
                &network_type,
            ))?;
        Ok(())
    }

    pub fn send_remote_action(
        &self,
        device_id: String,
        action_type: String,
        target_arg: String,
    ) -> Result<SynkroRemoteActionResult, SynkroFfiError> {
        let peer_id = DeviceId::parse(device_id)?;
        let (ok, message) = self
            .runtime
            .block_on(self.services.control.send_remote_action(
                &peer_id,
                &action_type,
                &target_arg,
            ))?;
        Ok(SynkroRemoteActionResult { ok, message })
    }

    pub fn save_workflow(&self, definition_json: String) -> Result<SynkroWorkflow, SynkroFfiError> {
        let rec = self
            .services
            .automation
            .save_workflow_json(&definition_json)?;
        Ok(SynkroWorkflow {
            id: rec.id,
            name: rec.name,
            schema_version: rec.schema_version,
            enabled: rec.enabled,
            definition_json: rec.definition_json,
            created_at: rec.created_at,
            updated_at: rec.updated_at,
        })
    }

    pub fn list_workflows(&self) -> Result<Vec<SynkroWorkflow>, SynkroFfiError> {
        let rows = self.services.automation.list_workflows()?;
        Ok(rows
            .into_iter()
            .map(|r| SynkroWorkflow {
                id: r.id,
                name: r.name,
                schema_version: r.schema_version,
                enabled: r.enabled,
                definition_json: r.definition_json,
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
            .collect())
    }

    pub fn set_workflow_enabled(
        &self,
        workflow_id: String,
        enabled: bool,
    ) -> Result<bool, SynkroFfiError> {
        let updated = self
            .services
            .automation
            .set_enabled(&workflow_id, enabled)?;
        Ok(updated)
    }

    pub fn delete_workflow(&self, workflow_id: String) -> Result<bool, SynkroFfiError> {
        let deleted = self.services.automation.delete_workflow(&workflow_id)?;
        Ok(deleted)
    }

    pub fn trigger_workflow(
        &self,
        workflow_id: String,
    ) -> Result<SynkroWorkflowRun, SynkroFfiError> {
        let run = self
            .runtime
            .block_on(self.services.automation.trigger_manual(&workflow_id))?;
        Ok(SynkroWorkflowRun {
            run_id: run.run_id,
            workflow_id: run.workflow_id,
            trigger_type: run.trigger_type,
            status: run.status,
            started_at: run.started_at,
            finished_at: run.finished_at,
            log_json: run.log_json,
            error: run.error,
        })
    }

    pub fn list_workflow_runs(&self, limit: u32) -> Result<Vec<SynkroWorkflowRun>, SynkroFfiError> {
        let rows = self
            .services
            .automation
            .list_runs(limit.min(500) as usize)?;
        Ok(rows
            .into_iter()
            .map(|r| SynkroWorkflowRun {
                run_id: r.run_id,
                workflow_id: r.workflow_id,
                trigger_type: r.trigger_type,
                status: r.status,
                started_at: r.started_at,
                finished_at: r.finished_at,
                log_json: r.log_json,
                error: r.error,
            })
            .collect())
    }
}

fn dispatch_event(listener: &dyn SynkroEventListener, ev: NodeEvent) {
    match ev {
        NodeEvent::PeerDiscovered(p) => {
            listener.on_peer_discovered(SynkroDiscoveredPeer {
                short_id: p.device_id.short().to_string(),
                device_id: p.device_id.as_str().to_string(),
                display_name: p.display_name,
                platform: p.platform.as_str().to_string(),
                protocol_version: p.protocol_version,
                addrs: p.addrs.into_iter().map(|a| a.to_string()).collect(),
            });
        }
        NodeEvent::PeerLost { device_id } => {
            listener.on_peer_lost(device_id.as_str().to_string());
        }
        NodeEvent::PairingRequested {
            session_id,
            peer_device_id,
            peer_name,
            short_code,
        } => {
            listener.on_pairing_requested(
                session_id,
                peer_device_id.as_str().to_string(),
                peer_name,
                short_code,
            );
        }
        NodeEvent::PairingCompleted {
            peer_device_id,
            peer_name,
        } => {
            listener.on_pairing_completed(peer_device_id.as_str().to_string(), peer_name);
        }
        NodeEvent::ConnectionChanged {
            peer_device_id,
            state,
            detail,
        } => {
            listener.on_connection_changed(
                peer_device_id.as_str().to_string(),
                state.as_str().to_string(),
                detail,
            );
        }
        NodeEvent::Heartbeat {
            peer_device_id,
            rtt_ms,
        } => {
            listener.on_heartbeat(peer_device_id.as_str().to_string(), rtt_ms);
        }
        NodeEvent::PeerRevoked { peer_device_id } => {
            listener.on_peer_revoked(peer_device_id.as_str().to_string());
        }
        NodeEvent::Diagnostic { level, message } => {
            listener.on_diagnostic(level, message);
        }
        NodeEvent::FileOfferReceived {
            transfer_id,
            peer_device_id,
            file_name,
            total_bytes,
            sha256_hex,
        } => {
            listener.on_file_offer(
                transfer_id,
                peer_device_id.as_str().to_string(),
                file_name,
                total_bytes,
                sha256_hex,
            );
        }
        NodeEvent::FileTransferProgress {
            transfer_id,
            peer_device_id,
            file_name,
            transferred_bytes,
            total_bytes,
            status,
        } => {
            listener.on_file_progress(
                transfer_id,
                peer_device_id.as_str().to_string(),
                file_name,
                transferred_bytes,
                total_bytes,
                status,
            );
        }
        NodeEvent::FileTransferCompleted {
            transfer_id,
            peer_device_id,
            file_name,
            dest_path,
            ok,
            error,
        } => {
            listener.on_file_completed(
                transfer_id,
                peer_device_id.as_str().to_string(),
                file_name,
                dest_path,
                ok,
                error,
            );
        }
        NodeEvent::ClipboardUpdated {
            origin_device_id,
            update_id,
            text,
        } => {
            listener.on_clipboard_updated(origin_device_id.as_str().to_string(), update_id, text);
        }
        NodeEvent::NotificationReceived {
            peer_device_id,
            app_name,
            title,
            body,
            timestamp_ms,
        } => {
            listener.on_notification_received(
                peer_device_id.as_str().to_string(),
                app_name,
                title,
                body,
                timestamp_ms,
            );
        }
        NodeEvent::DeviceStatusUpdated {
            peer_device_id,
            battery_percent,
            is_charging,
            network_type,
        } => {
            listener.on_device_status_updated(
                peer_device_id.as_str().to_string(),
                battery_percent,
                is_charging,
                network_type,
            );
        }
        NodeEvent::RemoteActionRequested {
            request_id,
            peer_device_id,
            action_type,
            target_arg,
        } => {
            listener.on_remote_action_requested(
                request_id,
                peer_device_id.as_str().to_string(),
                action_type,
                target_arg,
            );
        }
        NodeEvent::RemoteActionCompleted { .. } => {}
        NodeEvent::WorkflowRunUpdated {
            run_id,
            workflow_id,
            status,
            error,
        } => {
            listener.on_workflow_run_updated(run_id, workflow_id, status, error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Condvar;
    use std::time::Duration;

    struct TestListener {
        pairing_req: Mutex<Option<(String, String)>>,
        completed_count: Mutex<usize>,
        cv: Condvar,
    }

    impl TestListener {
        fn new() -> Self {
            Self {
                pairing_req: Mutex::new(None),
                completed_count: Mutex::new(0),
                cv: Condvar::new(),
            }
        }

        fn wait_for_pairing_request(&self) -> (String, String) {
            let mut guard = self.pairing_req.lock().unwrap();
            let timeout = Duration::from_secs(5);
            while guard.is_none() {
                let (g, res) = self.cv.wait_timeout(guard, timeout).unwrap();
                guard = g;
                if res.timed_out() && guard.is_none() {
                    panic!("timed out waiting for on_pairing_requested");
                }
            }
            guard.clone().unwrap()
        }

        fn wait_for_completed(&self) {
            let mut guard = self.completed_count.lock().unwrap();
            let timeout = Duration::from_secs(5);
            while *guard == 0 {
                let (g, res) = self.cv.wait_timeout(guard, timeout).unwrap();
                guard = g;
                if res.timed_out() && *guard == 0 {
                    panic!("timed out waiting for on_pairing_completed");
                }
            }
        }
    }

    impl SynkroEventListener for TestListener {
        fn on_peer_discovered(&self, _peer: SynkroDiscoveredPeer) {}
        fn on_peer_lost(&self, _device_id: String) {}
        fn on_pairing_requested(
            &self,
            session_id: String,
            _peer_device_id: String,
            _peer_name: String,
            short_code: String,
        ) {
            *self.pairing_req.lock().unwrap() = Some((session_id, short_code));
            self.cv.notify_all();
        }
        fn on_pairing_completed(&self, _peer_device_id: String, _peer_name: String) {
            *self.completed_count.lock().unwrap() += 1;
            self.cv.notify_all();
        }
        fn on_connection_changed(
            &self,
            _peer_device_id: String,
            _state: String,
            _detail: Option<String>,
        ) {
        }
        fn on_heartbeat(&self, _peer_device_id: String, _rtt_ms: u64) {}
        fn on_peer_revoked(&self, _peer_device_id: String) {}
        fn on_diagnostic(&self, _level: String, _message: String) {}
        fn on_file_offer(
            &self,
            _transfer_id: String,
            _peer_device_id: String,
            _file_name: String,
            _total_bytes: u64,
            _sha256_hex: String,
        ) {
        }
        fn on_file_progress(
            &self,
            _transfer_id: String,
            _peer_device_id: String,
            _file_name: String,
            _transferred_bytes: u64,
            _total_bytes: u64,
            _status: String,
        ) {
        }
        fn on_file_completed(
            &self,
            _transfer_id: String,
            _peer_device_id: String,
            _file_name: String,
            _dest_path: Option<String>,
            _ok: bool,
            _error: Option<String>,
        ) {
        }
        fn on_clipboard_updated(
            &self,
            _origin_device_id: String,
            _update_id: String,
            _text: String,
        ) {
        }
        fn on_notification_received(
            &self,
            _peer_device_id: String,
            _app_name: String,
            _title: String,
            _body: String,
            _timestamp_ms: u64,
        ) {
        }
        fn on_device_status_updated(
            &self,
            _peer_device_id: String,
            _battery_percent: i32,
            _is_charging: bool,
            _network_type: String,
        ) {
        }
        fn on_remote_action_requested(
            &self,
            _request_id: String,
            _peer_device_id: String,
            _action_type: String,
            _target_arg: String,
        ) {
        }
        fn on_workflow_run_updated(
            &self,
            _run_id: String,
            _workflow_id: String,
            _status: String,
            _error: Option<String>,
        ) {
        }
    }

    #[test]
    fn ffi_controller_pairing_ping_and_revoke() {
        let dir_a = std::env::temp_dir().join(format!("synkro-ffi-a-{}", std::process::id()));
        let dir_b = std::env::temp_dir().join(format!("synkro-ffi-b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);

        let listener_a = Arc::new(TestListener::new());
        let listener_b = Arc::new(TestListener::new());

        let secret_a = generate_ed25519_secret();
        let secret_b = generate_ed25519_secret();

        let ctrl_a = SynkroNodeController::new(
            dir_a.to_string_lossy().into_owned(),
            "FFI-Node-A".into(),
            secret_a,
            0,
            listener_a.clone(),
        )
        .unwrap();
        let ctrl_b = SynkroNodeController::new(
            dir_b.to_string_lossy().into_owned(),
            "FFI-Node-B".into(),
            secret_b,
            0,
            listener_b.clone(),
        )
        .unwrap();

        let _addr_a = ctrl_a.start().unwrap();
        let addr_b = ctrl_b.start().unwrap();
        let port_b = addr_b.rsplit(':').next().unwrap();
        let loopback_b = format!("127.0.0.1:{port_b}");

        let info_b = ctrl_b.node_info();
        assert_eq!(info_b.display_name, "FFI-Node-B");

        let handle = ctrl_a.pair_with_addr(loopback_b.clone()).unwrap();
        let (sess_id, code) = listener_b.wait_for_pairing_request();
        assert_eq!(sess_id, handle.session_id);
        assert_eq!(code, handle.short_code);

        ctrl_b.approve_pairing(sess_id, code).unwrap();
        listener_a.wait_for_completed();
        listener_b.wait_for_completed();

        ctrl_a
            .connect_trusted(info_b.device_id.clone(), loopback_b.clone())
            .unwrap();
        let rtt = ctrl_a.ping_peer(info_b.device_id.clone()).unwrap();
        assert!(rtt < 5000);

        // External discovery while already connected must not overwrite SQLite state to Disconnected
        ctrl_a
            .register_discovered_peer(
                info_b.device_id.clone(),
                "FFI-Node-B".into(),
                "android".into(),
                1,
                vec![loopback_b],
            )
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(ctrl_a
            .discovered_peers()
            .iter()
            .any(|p| p.device_id == info_b.device_id));
        let parsed_b = DeviceId::parse(&info_b.device_id).unwrap();
        assert_eq!(
            ctrl_a
                .storage
                .get_connection_state(&parsed_b)
                .unwrap()
                .unwrap()
                .state,
            synkro_core::ConnectionState::Connected
        );
        ctrl_a
            .unregister_discovered_peer(info_b.device_id.clone())
            .unwrap();
        assert!(!ctrl_a
            .discovered_peers()
            .iter()
            .any(|p| p.device_id == info_b.device_id));

        ctrl_a
            .set_capability(info_b.device_id.clone(), "files.send".into(), true)
            .unwrap();
        let peers = ctrl_a.trusted_peers().unwrap();
        assert_eq!(peers.len(), 1);
        assert!(peers[0].online);
        assert!(peers[0].capabilities.contains(&"files.send".to_string()));

        assert!(ctrl_a
            .revoke_peer(info_b.device_id.clone(), "ffi test".into())
            .unwrap());
        assert!(!ctrl_a.audit_events(10).unwrap().is_empty());

        ctrl_a.shutdown();
        ctrl_b.shutdown();
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
    }
}
