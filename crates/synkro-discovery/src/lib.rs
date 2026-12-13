use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use synkro_core::{DeviceId, Platform, Result, SynkroError, SKP_VERSION_1};
use synkro_events::{DiscoveredPeerInfo, EventBus, NodeEvent};

pub const SYNKRO_MDNS_SERVICE_TYPE: &str = "_synkro._udp.local.";

/// Pure-Rust mDNS/DNS-SD discovery service.
/// Discovery NEVER implies trust; peers discovered here must still be explicitly paired or verified.
pub struct DiscoveryService {
    daemon: ServiceDaemon,
    local_device_id: DeviceId,
    service_fullname: Mutex<Option<String>>,
    last_advertise: Mutex<Option<(String, Platform, u16)>>,
    peers: Arc<Mutex<HashMap<DeviceId, DiscoveredPeerInfo>>>,
    events: EventBus,
}

impl DiscoveryService {
    pub fn new(local_device_id: DeviceId, events: EventBus) -> Result<Self> {
        let daemon = ServiceDaemon::new()
            .map_err(|e| SynkroError::Discovery(format!("failed to start mDNS daemon: {e}")))?;
        Ok(Self {
            daemon,
            local_device_id,
            service_fullname: Mutex::new(None),
            last_advertise: Mutex::new(None),
            peers: Arc::new(Mutex::new(HashMap::new())),
            events,
        })
    }

    /// Advertises this SYNKRO node on the local network with minimized metadata (DEV-010).
    pub fn advertise(&self, display_name: &str, platform: Platform, port: u16) -> Result<()> {
        if let Ok(mut guard) = self.last_advertise.lock() {
            *guard = Some((display_name.to_string(), platform, port));
        }
        let instance_name = format!("synkro-{}", self.local_device_id.short());
        let host_name = format!("{instance_name}.local.");

        let properties = [
            ("device_id", self.local_device_id.as_str()),
            ("name", display_name),
            ("platform", platform.as_str()),
            ("proto_ver", &SKP_VERSION_1.to_string()),
        ];

        let service_info = ServiceInfo::new(
            SYNKRO_MDNS_SERVICE_TYPE,
            &instance_name,
            &host_name,
            "",
            port,
            &properties[..],
        )
        .map_err(|e| SynkroError::Discovery(format!("invalid mDNS ServiceInfo: {e}")))?
        .enable_addr_auto();

        let fullname = service_info.get_fullname().to_string();
        self.daemon
            .register(service_info)
            .map_err(|e| SynkroError::Discovery(format!("mDNS register failed: {e}")))?;

        if let Ok(mut guard) = self.service_fullname.lock() {
            *guard = Some(fullname);
        }
        Ok(())
    }

    /// Starts browsing for nearby `_synkro._udp.local.` peers in a background Tokio task.
    pub fn start_browsing(&self) -> Result<()> {
        let receiver = self
            .daemon
            .browse(SYNKRO_MDNS_SERVICE_TYPE)
            .map_err(|e| SynkroError::Discovery(format!("mDNS browse failed: {e}")))?;

        let local_id = self.local_device_id.clone();
        let peers = self.peers.clone();
        let events = self.events.clone();

        tokio::spawn(async move {
            while let Ok(event) = receiver.recv_async().await {
                match event {
                    ServiceEvent::ServiceResolved(info) => {
                        if let Some(peer) = parse_service_info(&info) {
                            if peer.device_id == local_id {
                                continue;
                            }
                            if let Ok(mut map) = peers.lock() {
                                map.insert(peer.device_id.clone(), peer.clone());
                            }
                            events.publish(NodeEvent::PeerDiscovered(peer));
                        }
                    }
                    ServiceEvent::ServiceRemoved(_ty, fullname) => {
                        let mut removed_id = None;
                        if let Ok(mut map) = peers.lock() {
                            // Match by short prefix in instance name `synkro-<short8>....`
                            let short_match = fullname
                                .strip_prefix("synkro-")
                                .and_then(|rest| rest.split('.').next())
                                .map(|s| s.to_string());
                            if let Some(short) = short_match {
                                if let Some(id) = map.keys().find(|k| k.short() == short).cloned() {
                                    map.remove(&id);
                                    removed_id = Some(id);
                                }
                            }
                        }
                        if let Some(id) = removed_id {
                            events.publish(NodeEvent::PeerLost { device_id: id });
                        }
                    }
                    _ => {}
                }
            }
        });

        Ok(())
    }

    pub fn discovered_peers(&self) -> Vec<DiscoveredPeerInfo> {
        self.peers
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    /// Refreshes mDNS advertisement and browsing after a network interface change
    /// (e.g. Wi-Fi disconnect/reconnect).
    pub fn refresh(&self) -> Result<()> {
        if let Ok(mut map) = self.peers.lock() {
            map.clear();
        }
        if let Ok(mut guard) = self.service_fullname.lock() {
            if let Some(fullname) = guard.take() {
                let _ = self.daemon.unregister(&fullname);
            }
        }
        if let Ok(guard) = self.last_advertise.lock() {
            if let Some((ref name, platform, port)) = *guard {
                self.advertise(name, platform, port)?;
            }
        }
        let _ = self.daemon.stop_browse(SYNKRO_MDNS_SERVICE_TYPE);
        self.start_browsing()?;
        Ok(())
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.service_fullname.lock() {
            if let Some(fullname) = guard.take() {
                let _ = self.daemon.unregister(&fullname);
            }
        }
        let _ = self.daemon.shutdown();
    }
}

impl Drop for DiscoveryService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn parse_service_info(info: &ServiceInfo) -> Option<DiscoveredPeerInfo> {
    let props = info.get_properties();
    let device_id_str = props.get_property_val_str("device_id")?;
    let device_id = DeviceId::parse(device_id_str).ok()?;
    let display_name = props
        .get_property_val_str("name")
        .unwrap_or("Unknown")
        .to_string();
    let platform = props
        .get_property_val_str("platform")
        .and_then(|p| Platform::from_str(p).ok())
        .unwrap_or(Platform::Unknown);
    let protocol_version = props
        .get_property_val_str("proto_ver")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(SKP_VERSION_1);

    let port = info.get_port();
    let mut addrs: Vec<SocketAddr> = info
        .get_addresses()
        .iter()
        .map(|ip| SocketAddr::new(*ip, port))
        .collect();

    // Prefer IPv4 addresses first for predictable local LAN connectivity.
    addrs.sort_by_key(|a| match a.ip() {
        IpAddr::V4(_) => 0,
        IpAddr::V6(_) => 1,
    });

    if addrs.is_empty() {
        return None;
    }

    Some(DiscoveredPeerInfo {
        device_id,
        display_name,
        platform,
        protocol_version,
        addrs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_service_can_initialize_and_shutdown() {
        let id = DeviceId::parse("a".repeat(64)).unwrap();
        let events = EventBus::default();
        let svc = DiscoveryService::new(id, events).expect("mDNS daemon init");
        svc.shutdown();
    }
}
