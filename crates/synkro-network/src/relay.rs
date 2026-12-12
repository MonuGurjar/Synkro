use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use synkro_core::{DeviceId, Result, SynkroError};
use tokio::net::UdpSocket;
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, info, warn};

const PKT_REGISTER: u8 = 0x01;
const PKT_REGISTER_ACK: u8 = 0x02;
const PKT_DATA: u8 = 0x04;
const PKT_DELIVER: u8 = 0x05;

const REGISTRATION_TTL: Duration = Duration::from_secs(90);

pub fn device_id_to_bytes(id: &DeviceId) -> Result<[u8; 32]> {
    let s = id.as_str();
    let bytes = s.as_bytes();
    if bytes.len() != 64 {
        return Err(SynkroError::InvalidDeviceId("expected 64 hex chars".into()));
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

pub fn bytes_to_device_id(raw: &[u8; 32]) -> DeviceId {
    let mut s = String::with_capacity(64);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in raw {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    DeviceId::parse(s).expect("valid 64-char hex")
}

fn hex_nibble(b: u8) -> Result<u8> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(SynkroError::InvalidDeviceId("invalid hex char".into())),
    }
}

/// Lightweight, zero-trust UDP relay server.
/// Only forwards opaque encrypted QUIC datagrams between registered DeviceIds.
pub struct RelayServer {
    socket: Arc<UdpSocket>,
    peers: Arc<RwLock<HashMap<[u8; 32], (SocketAddr, Instant)>>>,
}

impl RelayServer {
    pub async fn bind(bind_addr: SocketAddr) -> Result<Self> {
        let socket = UdpSocket::bind(bind_addr)
            .await
            .map_err(|e| SynkroError::Network(format!("relay bind failed: {e}")))?;
        Ok(Self {
            socket: Arc::new(socket),
            peers: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.socket
            .local_addr()
            .map_err(|e| SynkroError::Network(format!("relay local_addr failed: {e}")))
    }

    pub async fn run(&self) {
        let mut buf = vec![0u8; 65535];
        let mut last_prune = Instant::now();
        info!(addr = ?self.socket.local_addr(), "synkro-relay listening");

        loop {
            match self.socket.recv_from(&mut buf).await {
                Ok((len, src)) => {
                    if len == 0 {
                        continue;
                    }
                    match buf[0] {
                        PKT_REGISTER if len >= 33 => {
                            let mut id = [0u8; 32];
                            id.copy_from_slice(&buf[1..33]);
                            self.peers.write().await.insert(id, (src, Instant::now()));
                            let _ = self.socket.send_to(&[PKT_REGISTER_ACK], src).await;
                        }
                        PKT_DATA if len > 65 => {
                            let mut target = [0u8; 32];
                            let mut sender = [0u8; 32];
                            target.copy_from_slice(&buf[1..33]);
                            sender.copy_from_slice(&buf[33..65]);
                            let payload = &buf[65..len];

                            let target_addr = {
                                let guard = self.peers.read().await;
                                guard
                                    .get(&target)
                                    .filter(|(_, ts)| ts.elapsed() < REGISTRATION_TTL)
                                    .map(|(addr, _)| *addr)
                            };
                            if let Some(dst) = target_addr {
                                let mut out = Vec::with_capacity(33 + payload.len());
                                out.push(PKT_DELIVER);
                                out.extend_from_slice(&sender);
                                out.extend_from_slice(payload);
                                let _ = self.socket.send_to(&out, dst).await;
                            }
                        }
                        _ => {}
                    }

                    if last_prune.elapsed() > Duration::from_secs(30) {
                        last_prune = Instant::now();
                        let mut guard = self.peers.write().await;
                        guard.retain(|_, (_, ts)| ts.elapsed() < REGISTRATION_TTL);
                    }
                }
                Err(e) => {
                    warn!("relay recv error: {e}");
                }
            }
        }
    }
}

/// Client-side UDP bridge that tunnels QUIC datagrams through a `RelayServer`
/// while preserving 100% end-to-end mTLS between peers.
pub struct RelayClient {
    local_id_bytes: [u8; 32],
    local_quic_addr: SocketAddr,
    relay_sock: Arc<UdpSocket>,
    relay_addr: RwLock<Option<SocketAddr>>,
    bridges: Arc<Mutex<HashMap<[u8; 32], Arc<UdpSocket>>>>,
}

impl RelayClient {
    pub async fn new(local_id: &DeviceId, local_quic_addr: SocketAddr) -> Result<Arc<Self>> {
        let local_id_bytes = device_id_to_bytes(local_id)?;
        let relay_sock = UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|e| SynkroError::Network(format!("relay client bind failed: {e}")))?;
        let client = Arc::new(Self {
            local_id_bytes,
            local_quic_addr,
            relay_sock: Arc::new(relay_sock),
            relay_addr: RwLock::new(None),
            bridges: Arc::new(Mutex::new(HashMap::new())),
        });

        let c_recv = client.clone();
        tokio::spawn(async move {
            c_recv.recv_loop().await;
        });

        let c_keepalive = client.clone();
        tokio::spawn(async move {
            c_keepalive.keepalive_loop().await;
        });

        Ok(client)
    }

    pub async fn set_relay_endpoint(&self, endpoint: Option<&str>) -> Result<Option<SocketAddr>> {
        let Some(ep) = endpoint.map(str::trim).filter(|s| !s.is_empty()) else {
            *self.relay_addr.write().await = None;
            return Ok(None);
        };
        let resolved = tokio::net::lookup_host(ep)
            .await
            .map_err(|e| SynkroError::Network(format!("failed to resolve relay '{ep}': {e}")))?
            .find(|a| a.is_ipv4())
            .or_else(|| None)
            .ok_or_else(|| SynkroError::Network(format!("no IPv4 address for relay '{ep}'")))?;
        *self.relay_addr.write().await = Some(resolved);
        self.send_register(resolved).await;
        Ok(Some(resolved))
    }

    pub async fn current_relay_addr(&self) -> Option<SocketAddr> {
        *self.relay_addr.read().await
    }

    /// Returns a local `127.0.0.1:<port>` UDP address that bridges QUIC packets
    /// to/from `peer_id` via the configured relay server.
    pub async fn bridge_addr_for_peer(self: &Arc<Self>, peer_id: &DeviceId) -> Result<SocketAddr> {
        if self.relay_addr.read().await.is_none() {
            return Err(SynkroError::Network("no relay server configured".into()));
        }
        let peer_bytes = device_id_to_bytes(peer_id)?;
        let sock = self.ensure_bridge_with_forwarder(peer_bytes).await?;
        sock.local_addr()
            .map_err(|e| SynkroError::Network(format!("bridge local_addr failed: {e}")))
    }

    async fn send_register(&self, relay_addr: SocketAddr) {
        let mut pkt = [0u8; 33];
        pkt[0] = PKT_REGISTER;
        pkt[1..33].copy_from_slice(&self.local_id_bytes);
        let _ = self.relay_sock.send_to(&pkt, relay_addr).await;
    }

    async fn keepalive_loop(self: Arc<Self>) {
        let mut interval = tokio::time::interval(Duration::from_secs(20));
        loop {
            interval.tick().await;
            if let Some(addr) = *self.relay_addr.read().await {
                self.send_register(addr).await;
            }
        }
    }

    async fn recv_loop(self: Arc<Self>) {
        let mut buf = vec![0u8; 65535];
        loop {
            match self.relay_sock.recv_from(&mut buf).await {
                Ok((len, _src)) => {
                    if len == 0 {
                        continue;
                    }
                    if buf[0] == PKT_DELIVER && len > 33 {
                        let mut sender = [0u8; 32];
                        sender.copy_from_slice(&buf[1..33]);
                        let payload = &buf[33..len];
                        if let Ok(bridge) = self.ensure_bridge_with_forwarder(sender).await {
                            let _ = bridge.send_to(payload, self.local_quic_addr).await;
                        }
                    } else if buf[0] == PKT_REGISTER_ACK {
                        debug!("relay registration acknowledged");
                    }
                }
                Err(e) => {
                    warn!("relay client recv error: {e}");
                }
            }
        }
    }

    async fn ensure_bridge_with_forwarder(
        self: &Arc<Self>,
        peer_bytes: [u8; 32],
    ) -> Result<Arc<UdpSocket>> {
        let mut guard = self.bridges.lock().await;
        if let Some(existing) = guard.get(&peer_bytes) {
            return Ok(existing.clone());
        }
        let bridge = Arc::new(
            UdpSocket::bind("127.0.0.1:0")
                .await
                .map_err(|e| SynkroError::Network(format!("bridge bind failed: {e}")))?,
        );
        guard.insert(peer_bytes, bridge.clone());
        drop(guard);

        let me = self.clone();
        let b_task = bridge.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 65535];
            while let Ok((len, _src)) = b_task.recv_from(&mut buf).await {
                if let Some(relay_addr) = *me.relay_addr.read().await {
                    let mut pkt = Vec::with_capacity(65 + len);
                    pkt.push(PKT_DATA);
                    pkt.extend_from_slice(&peer_bytes);
                    pkt.extend_from_slice(&me.local_id_bytes);
                    pkt.extend_from_slice(&buf[..len]);
                    let _ = me.relay_sock.send_to(&pkt, relay_addr).await;
                }
            }
        });

        Ok(bridge)
    }
}
