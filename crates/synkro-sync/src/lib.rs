use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use synkro_core::{
    now_unix_millis, now_unix_secs, Capability, DeviceId, Platform, Result, SynkroError,
    TrustStatus,
};
use synkro_events::{EventBus, NodeEvent};
use synkro_network::NetworkNode;
use synkro_protocol::v1;
use synkro_security::SecurityManager;
use synkro_storage::Storage;
use uuid::Uuid;

const MAX_SEEN_UPDATES: usize = 256;

#[derive(Debug, Clone)]
pub struct PeerDeviceStatus {
    pub battery_percent: i32,
    pub is_charging: bool,
    pub network_type: String,
    pub updated_at: u64,
}

pub struct SyncManager {
    local_device_id: DeviceId,
    local_platform: Platform,
    storage: Arc<Storage>,
    security: Arc<SecurityManager>,
    events: EventBus,
    node: Arc<NetworkNode>,
    seen_order: Mutex<VecDeque<String>>,
    seen_set: Mutex<HashSet<String>>,
    peer_statuses: Mutex<HashMap<DeviceId, PeerDeviceStatus>>,
}

impl SyncManager {
    pub fn new(
        local_device_id: DeviceId,
        local_platform: Platform,
        storage: Arc<Storage>,
        security: Arc<SecurityManager>,
        events: EventBus,
        node: Arc<NetworkNode>,
    ) -> Arc<Self> {
        Arc::new(Self {
            local_device_id,
            local_platform,
            storage,
            security,
            events,
            node,
            seen_order: Mutex::new(VecDeque::with_capacity(MAX_SEEN_UPDATES)),
            seen_set: Mutex::new(HashSet::with_capacity(MAX_SEEN_UPDATES)),
            peer_statuses: Mutex::new(HashMap::new()),
        })
    }

    fn mark_seen_update(&self, update_id: &str) -> bool {
        let Ok(mut set) = self.seen_set.lock() else {
            return false;
        };
        if set.contains(update_id) {
            return false;
        }
        if let Ok(mut order) = self.seen_order.lock() {
            if order.len() >= MAX_SEEN_UPDATES {
                if let Some(old) = order.pop_front() {
                    set.remove(&old);
                }
            }
            order.push_back(update_id.to_string());
        }
        set.insert(update_id.to_string());
        true
    }

    pub fn set_clipboard_sync_enabled(&self, peer_id: &DeviceId, enabled: bool) -> Result<()> {
        self.storage
            .set_device_policy(peer_id, Some(enabled), None)?;
        Ok(())
    }

    pub fn set_notification_sync_enabled(&self, peer_id: &DeviceId, enabled: bool) -> Result<()> {
        self.storage
            .set_device_policy(peer_id, None, Some(enabled))?;
        Ok(())
    }

    /// Pushes clipboard text to all connected, trusted peers that have clipboard sync enabled.
    pub async fn push_clipboard(&self, text: &str) -> Result<String> {
        let update_id = Uuid::new_v4().to_string();
        self.mark_seen_update(&update_id);
        let _ = self.storage.record_clipboard_event(
            self.local_device_id.as_str(),
            &update_id,
            text,
            "outgoing",
        );

        let payload = v1::envelope::Payload::ClipboardUpdate(v1::ClipboardUpdate {
            origin_device_id: self.local_device_id.as_str().to_string(),
            update_id: update_id.clone(),
            text: text.to_string(),
            timestamp_ms: now_unix_millis(),
        });

        let peers = self.storage.list_trusted_devices()?;
        for peer in peers {
            if peer.status != TrustStatus::Trusted {
                continue;
            }
            let policy = self.storage.get_device_policy(&peer.device_id)?;
            if !policy.clipboard_sync_enabled {
                continue;
            }
            if self.node.is_peer_connected(&peer.device_id).await {
                let _ = self
                    .node
                    .send_payload(&peer.device_id, payload.clone())
                    .await;
            }
        }
        Ok(update_id)
    }

    /// Broadcasts a notification to all connected peers with notification sync enabled.
    pub async fn broadcast_notification(
        &self,
        app_name: &str,
        title: &str,
        body: &str,
    ) -> Result<()> {
        let payload = v1::envelope::Payload::NotificationEvent(v1::NotificationEvent {
            notification_id: Uuid::new_v4().to_string(),
            app_name: app_name.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            timestamp_ms: now_unix_millis(),
        });

        let peers = self.storage.list_trusted_devices()?;
        for peer in peers {
            if peer.status != TrustStatus::Trusted {
                continue;
            }
            let policy = self.storage.get_device_policy(&peer.device_id)?;
            if !policy.notification_sync_enabled {
                continue;
            }
            if self.node.is_peer_connected(&peer.device_id).await {
                let _ = self
                    .node
                    .send_payload(&peer.device_id, payload.clone())
                    .await;
            }
        }
        Ok(())
    }

    /// Sends a notification directly to a specific connected peer.
    pub async fn send_notification_to_peer(
        &self,
        peer_id: &DeviceId,
        app_name: &str,
        title: &str,
        body: &str,
    ) -> Result<()> {
        let payload = v1::envelope::Payload::NotificationEvent(v1::NotificationEvent {
            notification_id: Uuid::new_v4().to_string(),
            app_name: app_name.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            timestamp_ms: now_unix_millis(),
        });
        self.node.send_payload(peer_id, payload).await
    }

    /// Broadcasts local device status (battery/charging/network) to all connected trusted peers.
    pub async fn broadcast_device_status(
        &self,
        battery_percent: i32,
        is_charging: bool,
        network_type: &str,
    ) -> Result<()> {
        let payload = v1::envelope::Payload::DeviceStatus(v1::DeviceStatus {
            device_id: self.local_device_id.as_str().to_string(),
            availability: v1::Availability::Online as i32,
            platform: self.local_platform.as_str().to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            capabilities: Vec::new(),
            battery_percent,
            is_charging,
            network_type: network_type.to_string(),
        });
        let peers = self.storage.list_trusted_devices()?;
        for peer in peers {
            if peer.status == TrustStatus::Trusted
                && self.node.is_peer_connected(&peer.device_id).await
            {
                let _ = self
                    .node
                    .send_payload(&peer.device_id, payload.clone())
                    .await;
            }
        }
        Ok(())
    }

    pub fn get_peer_status(&self, peer_id: &DeviceId) -> Option<PeerDeviceStatus> {
        self.peer_statuses
            .lock()
            .ok()
            .and_then(|m| m.get(peer_id).cloned())
    }

    pub async fn handle_payload(
        &self,
        peer_id: &DeviceId,
        payload: v1::envelope::Payload,
    ) -> Result<()> {
        match payload {
            v1::envelope::Payload::ClipboardUpdate(clip) => {
                let policy = self.storage.get_device_policy(peer_id)?;
                if !policy.clipboard_sync_enabled {
                    return Err(SynkroError::Unauthorized(
                        "clipboard sync disabled for this peer".into(),
                    ));
                }
                if clip.origin_device_id == self.local_device_id.as_str() {
                    return Ok(());
                }
                if !self.mark_seen_update(&clip.update_id) {
                    return Ok(());
                }
                let inserted = self.storage.record_clipboard_event(
                    &clip.origin_device_id,
                    &clip.update_id,
                    &clip.text,
                    "incoming",
                )?;
                if !inserted {
                    return Ok(());
                }
                let origin =
                    DeviceId::parse(&clip.origin_device_id).unwrap_or_else(|_| peer_id.clone());
                self.events.publish(NodeEvent::ClipboardUpdated {
                    origin_device_id: origin,
                    update_id: clip.update_id,
                    text: clip.text,
                });
                Ok(())
            }
            v1::envelope::Payload::NotificationEvent(notif) => {
                let policy = self.storage.get_device_policy(peer_id)?;
                if !policy.notification_sync_enabled {
                    // Also allow if NotificationsSend capability is explicitly granted
                    self.security
                        .authorize(peer_id, Capability::NotificationsSend)?;
                }
                self.storage.record_notification_event(
                    peer_id.as_str(),
                    &notif.app_name,
                    &notif.title,
                    &notif.body,
                )?;
                self.events.publish(NodeEvent::NotificationReceived {
                    peer_device_id: peer_id.clone(),
                    app_name: notif.app_name,
                    title: notif.title,
                    body: notif.body,
                    timestamp_ms: notif.timestamp_ms,
                });
                Ok(())
            }
            v1::envelope::Payload::DeviceStatus(status) => {
                if let Ok(mut map) = self.peer_statuses.lock() {
                    map.insert(
                        peer_id.clone(),
                        PeerDeviceStatus {
                            battery_percent: status.battery_percent,
                            is_charging: status.is_charging,
                            network_type: status.network_type,
                            updated_at: now_unix_secs(),
                        },
                    );
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_loop_prevention_deduplicates_update_ids() {
        let storage = Arc::new(Storage::open_in_memory().unwrap());
        let id = DeviceId::parse("a".repeat(64)).unwrap();
        let inserted1 = storage
            .record_clipboard_event(id.as_str(), "u-1", "hello", "incoming")
            .unwrap();
        let inserted2 = storage
            .record_clipboard_event(id.as_str(), "u-1", "hello", "incoming")
            .unwrap();
        assert!(inserted1);
        assert!(!inserted2);
    }
}
