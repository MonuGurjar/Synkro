use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use synkro_core::{ConnectionState, DeviceId, Platform};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPeerInfo {
    pub device_id: DeviceId,
    pub display_name: String,
    pub platform: Platform,
    pub protocol_version: u32,
    pub addrs: Vec<SocketAddr>,
}

#[derive(Debug, Clone)]
pub enum NodeEvent {
    PeerDiscovered(DiscoveredPeerInfo),
    PeerLost {
        device_id: DeviceId,
    },
    PairingRequested {
        session_id: String,
        peer_device_id: DeviceId,
        peer_name: String,
        short_code: String,
    },
    PairingCompleted {
        peer_device_id: DeviceId,
        peer_name: String,
    },
    ConnectionChanged {
        peer_device_id: DeviceId,
        state: ConnectionState,
        detail: Option<String>,
    },
    Heartbeat {
        peer_device_id: DeviceId,
        rtt_ms: u64,
    },
    PeerRevoked {
        peer_device_id: DeviceId,
    },
    Diagnostic {
        level: String,
        message: String,
    },
    FileOfferReceived {
        transfer_id: String,
        peer_device_id: DeviceId,
        file_name: String,
        total_bytes: u64,
        sha256_hex: String,
    },
    FileTransferProgress {
        transfer_id: String,
        peer_device_id: DeviceId,
        file_name: String,
        transferred_bytes: u64,
        total_bytes: u64,
        status: String,
    },
    FileTransferCompleted {
        transfer_id: String,
        peer_device_id: DeviceId,
        file_name: String,
        dest_path: Option<String>,
        ok: bool,
        error: Option<String>,
    },
    ClipboardUpdated {
        origin_device_id: DeviceId,
        update_id: String,
        text: String,
    },
    NotificationReceived {
        peer_device_id: DeviceId,
        app_name: String,
        title: String,
        body: String,
        timestamp_ms: u64,
    },
    DeviceStatusUpdated {
        peer_device_id: DeviceId,
        battery_percent: i32,
        is_charging: bool,
        network_type: String,
    },
    RemoteActionRequested {
        request_id: String,
        peer_device_id: DeviceId,
        action_type: String,
        target_arg: String,
    },
    RemoteActionCompleted {
        request_id: String,
        peer_device_id: DeviceId,
        action_type: String,
        ok: bool,
        message: String,
    },
    WorkflowRunUpdated {
        run_id: String,
        workflow_id: String,
        status: String,
        error: Option<String>,
    },
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<NodeEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self { tx }
    }

    pub fn publish(&self, event: NodeEvent) {
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<NodeEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}
