use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use synkro_core::{DeviceId, Result, SynkroError};
use synkro_identity::DeviceIdentity;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, Mutex, Notify, RwLock};
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};

const PKT_REGISTER: u8 = 0x01;
const PKT_REGISTER_ACK: u8 = 0x02;
const PKT_PING: u8 = 0x03;
const PKT_DATA: u8 = 0x04;
const PKT_DELIVER: u8 = 0x05;
const PKT_PONG: u8 = 0x06;
const PKT_CHALLENGE: u8 = 0x07;
const PKT_REGISTER_SIGNED: u8 = 0x08;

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

/// Normalizes a user-supplied relay endpoint into a WebSocket URL if it uses
/// `ws://`, `wss://`, `http://`, `https://`, or looks like an HTTPS host without port.
pub fn parse_ws_relay_url(endpoint: &str) -> Option<String> {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("wss://") || trimmed.starts_with("ws://") {
        return Some(trimmed.to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("https://") {
        return Some(format!("wss://{rest}"));
    }
    if let Some(rest) = trimmed.strip_prefix("http://") {
        return Some(format!("ws://{rest}"));
    }
    // If there's no port (e.g. `synkro-relay.onrender.com`), default to wss://
    if !trimmed.contains(':') {
        return Some(format!("wss://{trimmed}"));
    }
    None
}

#[derive(Debug, Clone)]
enum RelayTarget {
    Udp(SocketAddr),
    Ws(String),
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
                        PKT_PING => {
                            let _ = self.socket.send_to(&[PKT_PONG], src).await;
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

/// Client-side bridge that tunnels QUIC datagrams through either a WebSocket
/// (`wss://`/`ws://`, e.g. Render `server/`) or legacy UDP `RelayServer`
/// while preserving 100% end-to-end mTLS between peers.
pub struct RelayClient {
    identity: Arc<DeviceIdentity>,
    local_id_bytes: [u8; 32],
    local_quic_addr: SocketAddr,
    relay_sock: Arc<UdpSocket>,
    target: RwLock<Option<RelayTarget>>,
    ws_tx: RwLock<Option<mpsc::Sender<Vec<u8>>>>,
    ws_notify: Arc<Notify>,
    bridges: Arc<Mutex<HashMap<[u8; 32], Arc<UdpSocket>>>>,
}

impl RelayClient {
    pub async fn new(
        identity: Arc<DeviceIdentity>,
        local_quic_addr: SocketAddr,
    ) -> Result<Arc<Self>> {
        let local_id_bytes = device_id_to_bytes(identity.device_id())?;
        let relay_sock = UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|e| SynkroError::Network(format!("relay client bind failed: {e}")))?;
        let client = Arc::new(Self {
            identity,
            local_id_bytes,
            local_quic_addr,
            relay_sock: Arc::new(relay_sock),
            target: RwLock::new(None),
            ws_tx: RwLock::new(None),
            ws_notify: Arc::new(Notify::new()),
            bridges: Arc::new(Mutex::new(HashMap::new())),
        });

        let c_recv = client.clone();
        tokio::spawn(async move {
            c_recv.udp_recv_loop().await;
        });

        let c_keepalive = client.clone();
        tokio::spawn(async move {
            c_keepalive.udp_keepalive_loop().await;
        });

        let c_ws = client.clone();
        tokio::spawn(async move {
            c_ws.ws_manager_loop().await;
        });

        Ok(client)
    }

    pub async fn set_relay_endpoint(&self, endpoint: Option<&str>) -> Result<Option<SocketAddr>> {
        let Some(ep) = endpoint.map(str::trim).filter(|s| !s.is_empty()) else {
            *self.target.write().await = None;
            *self.ws_tx.write().await = None;
            self.ws_notify.notify_waiters();
            return Ok(None);
        };

        if let Some(ws_url) = parse_ws_relay_url(ep) {
            *self.target.write().await = Some(RelayTarget::Ws(ws_url));
            *self.ws_tx.write().await = None;
            self.ws_notify.notify_waiters();
            return Ok(None);
        }

        let resolved = tokio::net::lookup_host(ep)
            .await
            .map_err(|e| SynkroError::Network(format!("failed to resolve relay '{ep}': {e}")))?
            .find(|a| a.is_ipv4())
            .ok_or_else(|| SynkroError::Network(format!("no IPv4 address for relay '{ep}'")))?;
        *self.target.write().await = Some(RelayTarget::Udp(resolved));
        *self.ws_tx.write().await = None;
        self.ws_notify.notify_waiters();
        self.send_udp_register(resolved).await;
        Ok(Some(resolved))
    }

    pub async fn current_relay_addr(&self) -> Option<SocketAddr> {
        let target = self.target.read().await.clone();
        match target {
            Some(RelayTarget::Udp(addr)) => Some(addr),
            _ => None,
        }
    }

    pub async fn is_configured(&self) -> bool {
        self.target.read().await.is_some()
    }

    pub async fn is_bridge_addr(&self, addr: SocketAddr) -> bool {
        let guard = self.bridges.lock().await;
        guard
            .values()
            .any(|sock| sock.local_addr().ok() == Some(addr))
    }

    /// Forces the relay client to drop any stale WebSocket/UDP state and re-register
    /// immediately (called when the host switches networks, e.g. Wi-Fi <-> Cellular).
    pub async fn reset_connection(&self) {
        let current = self.target.read().await.clone();
        match current {
            Some(RelayTarget::Udp(addr)) => {
                self.send_udp_register(addr).await;
            }
            Some(RelayTarget::Ws(_)) => {
                *self.ws_tx.write().await = None;
                self.ws_notify.notify_waiters();
            }
            None => {}
        }
    }

    /// Returns a local `127.0.0.1:<port>` UDP address that bridges QUIC packets
    /// to/from `peer_id` via the configured relay server.
    pub async fn bridge_addr_for_peer(self: &Arc<Self>, peer_id: &DeviceId) -> Result<SocketAddr> {
        if self.target.read().await.is_none() {
            return Err(SynkroError::Network("no relay server configured".into()));
        }
        let peer_bytes = device_id_to_bytes(peer_id)?;
        let sock = self.ensure_bridge_with_forwarder(peer_bytes).await?;
        sock.local_addr()
            .map_err(|e| SynkroError::Network(format!("bridge local_addr failed: {e}")))
    }

    async fn send_udp_register(&self, relay_addr: SocketAddr) {
        let mut pkt = [0u8; 33];
        pkt[0] = PKT_REGISTER;
        pkt[1..33].copy_from_slice(&self.local_id_bytes);
        let _ = self.relay_sock.send_to(&pkt, relay_addr).await;
    }

    async fn udp_keepalive_loop(self: Arc<Self>) {
        let mut interval = tokio::time::interval(Duration::from_secs(20));
        loop {
            interval.tick().await;
            let target = self.target.read().await.clone();
            if let Some(RelayTarget::Udp(addr)) = target {
                self.send_udp_register(addr).await;
            }
        }
    }

    async fn udp_recv_loop(self: Arc<Self>) {
        let mut buf = vec![0u8; 65535];
        loop {
            match self.relay_sock.recv_from(&mut buf).await {
                Ok((len, _src)) => {
                    if len == 0 {
                        continue;
                    }
                    self.handle_relay_packet(&buf[..len]).await;
                }
                Err(e) => {
                    warn!("relay client udp recv error: {e}");
                }
            }
        }
    }

    async fn ws_manager_loop(self: Arc<Self>) {
        let mut backoff_secs = 1u64;
        loop {
            let target = self.target.read().await.clone();
            let ws_url = match target {
                Some(RelayTarget::Ws(url)) => url,
                _ => {
                    self.ws_notify.notified().await;
                    backoff_secs = 1;
                    continue;
                }
            };

            info!(url = %ws_url, "connecting to WebSocket relay");
            match tokio_tungstenite::connect_async(&ws_url).await {
                Ok((ws_stream, _)) => {
                    backoff_secs = 1;
                    info!(url = %ws_url, "connected to WebSocket relay");
                    let (mut ws_sink, mut ws_recv) = ws_stream.split();
                    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(256);
                    let mut authenticated = false;
                    let mut keepalive = tokio::time::interval(Duration::from_secs(20));

                    loop {
                        tokio::select! {
                            _ = self.ws_notify.notified() => {
                                debug!("ws relay notified to reset/reconfigure");
                                break;
                            }
                            _ = keepalive.tick() => {
                                if authenticated && ws_sink.send(Message::Binary(vec![PKT_PING].into())).await.is_err() {
                                    break;
                                }
                            }
                            maybe_out = rx.recv() => {
                                match maybe_out {
                                    Some(pkt) => {
                                        if ws_sink.send(Message::Binary(pkt.into())).await.is_err() {
                                            break;
                                        }
                                    }
                                    None => break,
                                }
                            }
                            maybe_in = ws_recv.next() => {
                                match maybe_in {
                                    Some(Ok(Message::Binary(data))) => {
                                        if !data.is_empty() && data[0] == PKT_CHALLENGE && data.len() == 33 {
                                            let nonce = &data[1..33];
                                            let pubkey = self.identity.public_key_bytes();
                                            let sig = self.identity.sign(nonce);
                                            let mut reg_pkt = Vec::with_capacity(129);
                                            reg_pkt.push(PKT_REGISTER_SIGNED);
                                            reg_pkt.extend_from_slice(&self.local_id_bytes);
                                            reg_pkt.extend_from_slice(&pubkey);
                                            reg_pkt.extend_from_slice(&sig);
                                            if let Err(e) = ws_sink.send(Message::Binary(reg_pkt.into())).await {
                                                warn!("ws relay signed register failed: {e}");
                                                break;
                                            }
                                        } else if !data.is_empty() && data[0] == PKT_REGISTER_ACK {
                                            authenticated = true;
                                            *self.ws_tx.write().await = Some(tx.clone());
                                            debug!("ws relay signed registration acknowledged");
                                        } else {
                                            self.handle_relay_packet(&data).await;
                                        }
                                    }
                                    Some(Ok(Message::Ping(payload))) => {
                                        let _ = ws_sink.send(Message::Pong(payload)).await;
                                    }
                                    Some(Ok(Message::Close(_))) | None => {
                                        debug!("ws relay closed by remote");
                                        break;
                                    }
                                    Some(Ok(_)) => {}
                                    Some(Err(e)) => {
                                        warn!("ws relay recv error: {e}");
                                        break;
                                    }
                                }
                            }
                        }
                    }

                    *self.ws_tx.write().await = None;
                    let _ = ws_sink.close().await;
                }
                Err(e) => {
                    warn!(url = %ws_url, error = %e, "ws relay connect failed");
                }
            }

            // Wait backoff or immediate wakeup from ws_notify
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                _ = self.ws_notify.notified() => {
                    backoff_secs = 1;
                    continue;
                }
            }
            backoff_secs = (backoff_secs * 2).min(12);
        }
    }

    async fn handle_relay_packet(self: &Arc<Self>, buf: &[u8]) {
        if buf.is_empty() {
            return;
        }
        if buf[0] == PKT_DELIVER && buf.len() > 33 {
            let mut sender = [0u8; 32];
            sender.copy_from_slice(&buf[1..33]);
            let payload = &buf[33..];
            if let Ok(bridge) = self.ensure_bridge_with_forwarder(sender).await {
                let _ = bridge.send_to(payload, self.local_quic_addr).await;
            }
        } else if buf[0] == PKT_REGISTER_ACK {
            debug!("relay registration acknowledged");
        } else if buf[0] == PKT_PONG {
            debug!("relay pong received");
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
                let target = me.target.read().await.clone();
                match target {
                    Some(RelayTarget::Udp(relay_addr)) => {
                        let mut pkt = Vec::with_capacity(65 + len);
                        pkt.push(PKT_DATA);
                        pkt.extend_from_slice(&peer_bytes);
                        pkt.extend_from_slice(&me.local_id_bytes);
                        pkt.extend_from_slice(&buf[..len]);
                        let _ = me.relay_sock.send_to(&pkt, relay_addr).await;
                    }
                    Some(RelayTarget::Ws(_)) => {
                        if let Some(tx) = me.ws_tx.read().await.as_ref() {
                            let mut pkt = Vec::with_capacity(65 + len);
                            pkt.push(PKT_DATA);
                            pkt.extend_from_slice(&peer_bytes);
                            pkt.extend_from_slice(&me.local_id_bytes);
                            pkt.extend_from_slice(&buf[..len]);
                            let _ = tx.try_send(pkt);
                        }
                    }
                    None => {}
                }
            }
        });

        Ok(bridge)
    }
}
