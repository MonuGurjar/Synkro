#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use egui_software_backend::{SoftwareBackend, SoftwareBackendAppConfiguration};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use synkro_automation::SynkroServices;
use synkro_control::RemoteActionExecutor;
use synkro_core::{Capability, DeviceId, Platform, TrustStatus};
use synkro_discovery::DiscoveryService;
use synkro_events::{DiscoveredPeerInfo, EventBus, NodeEvent};
use synkro_identity::{DeviceIdentity, KeyStore, ProtectedFileKeyStore};
use synkro_network::NetworkNode;
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::{Storage, TrustedDeviceRecord};
use tokio::runtime::Runtime;

#[cfg(target_os = "windows")]
#[path = "../../synkro-node/src/windows.rs"]
mod windows_control;

#[cfg(not(target_os = "windows"))]
struct FallbackControlExecutor;

#[cfg(not(target_os = "windows"))]
impl RemoteActionExecutor for FallbackControlExecutor {
    fn execute(&self, action_type: &str, target_arg: &str) -> synkro_core::Result<String> {
        Ok(format!("executed {action_type} ({target_arg})"))
    }
}

#[derive(Clone, PartialEq)]
enum Tab {
    Overview,
    Nearby,
    Devices,
    Controls,
    FilesSync,
    Diagnostics,
}

#[derive(Clone)]
struct PendingPairRequest {
    session_id: String,
    peer_device_id: String,
    peer_name: String,
    short_code: String,
}

struct AppState {
    logs: Vec<String>,
    pending_pairings: Vec<PendingPairRequest>,
    last_status: String,
}

struct SynkroWindowsApp {
    rt: Runtime,
    node: Arc<NetworkNode>,
    services: Arc<SynkroServices>,
    discovery: Arc<DiscoveryService>,
    storage: Arc<Storage>,
    listen_addr: String,
    device_id: String,
    display_name: String,
    state: Arc<Mutex<AppState>>,
    tab: Tab,
    selected_peer_id: String,
    manual_pair_addr: String,
    relay_pair_id: String,
    relay_input: String,
    clip_input: String,
    key_text_input: String,
    url_input: String,
    dial_input: String,
    sms_number_input: String,
    sms_body_input: String,
    volume_slider: f32,
    brightness_slider: f32,
}

fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(appdata).join("Synkro");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("synkro-win");
    }
    PathBuf::from(".synkro-win")
}

fn default_download_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(profile).join("Downloads").join("Synkro");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join("Downloads").join("Synkro");
    }
    PathBuf::from("downloads")
}

fn default_host_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Synkro-Windows".to_string())
}

impl SynkroWindowsApp {
    fn new(_ctx: egui::Context) -> Self {
        let rt = Runtime::new().expect("tokio runtime");
        let _rt_guard = rt.enter();
        let data_dir = default_data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let display_name = default_host_name();

        let key_store = ProtectedFileKeyStore::new(data_dir.join("identity.key"));
        let identity = Arc::new(key_store.load_or_create_identity().expect("identity"));
        let storage = Arc::new(Storage::open(data_dir.join("synkro.db")).expect("sqlite"));
        let security = Arc::new(SecurityManager::new(identity.clone(), storage.clone()));
        let pairing = Arc::new(PairingManager::new(
            &display_name,
            Platform::current(),
            security.clone(),
        ));
        let events = EventBus::new(128);

        let node = NetworkNode::new(
            &display_name,
            Platform::current(),
            identity.clone(),
            storage.clone(),
            security.clone(),
            pairing,
            events.clone(),
        );

        let download_dir = default_download_dir();
        let _ = std::fs::create_dir_all(&download_dir);
        let services = SynkroServices::new(
            identity.device_id().clone(),
            Platform::current(),
            download_dir,
            storage.clone(),
            security,
            events.clone(),
            node.clone(),
        );

        #[cfg(target_os = "windows")]
        services
            .control
            .set_executor(Arc::new(windows_control::WindowsControlExecutor::new()));
        #[cfg(not(target_os = "windows"))]
        services
            .control
            .set_executor(Arc::new(FallbackControlExecutor));

        let bind_addr: SocketAddr = "0.0.0.0:51001".parse().unwrap();
        let listen_addr = rt.block_on(async {
            node.set_inbound_handler(services.clone()).await;
            let addr = match node.start(bind_addr, true).await {
                Ok(a) => a,
                Err(_) => node
                    .start("0.0.0.0:0".parse().unwrap(), true)
                    .await
                    .expect("bind QUIC"),
            };
            node.start_auto_reconnect_loop();
            addr
        });

        let discovery = Arc::new(
            DiscoveryService::new(identity.device_id().clone(), events.clone())
                .expect("mDNS discovery"),
        );
        let _ = discovery.advertise(&display_name, Platform::current(), listen_addr.port());
        let _ = discovery.start_browsing();

        let state = Arc::new(Mutex::new(AppState {
            logs: vec![format!("SYNKRO started on {listen_addr}")],
            pending_pairings: Vec::new(),
            last_status: "Ready".into(),
        }));

        // Background event & network monitor
        let mut rx = events.subscribe();
        let state_ev = state.clone();
        rt.spawn(async move {
            while let Ok(ev) = rx.recv().await {
                if let Ok(mut st) = state_ev.lock() {
                    match ev {
                        NodeEvent::PeerDiscovered(p) => {
                            st.logs.push(format!(
                                "Discovered {} ({}) [{}]",
                                p.display_name,
                                p.device_id.short(),
                                p.platform.as_str()
                            ));
                        }
                        NodeEvent::PairingRequested {
                            session_id,
                            peer_device_id,
                            peer_name,
                            short_code,
                        } => {
                            st.logs.push(format!(
                                "Pairing request from {peer_name} (code: {short_code})"
                            ));
                            st.pending_pairings.push(PendingPairRequest {
                                session_id,
                                peer_device_id: peer_device_id.as_str().to_string(),
                                peer_name,
                                short_code,
                            });
                        }
                        NodeEvent::PairingCompleted {
                            peer_device_id,
                            peer_name,
                        } => {
                            st.logs.push(format!(
                                "Paired with {peer_name} ({})",
                                peer_device_id.short()
                            ));
                        }
                        NodeEvent::ConnectionChanged {
                            peer_device_id,
                            state,
                            detail,
                        } => {
                            st.logs.push(format!(
                                "Peer {} -> {} ({})",
                                peer_device_id.short(),
                                state.as_str(),
                                detail.unwrap_or_default()
                            ));
                        }
                        NodeEvent::Diagnostic { level, message } => {
                            st.logs.push(format!("[{level}] {message}"));
                        }
                        _ => {}
                    }
                    if st.logs.len() > 200 {
                        let excess = st.logs.len() - 200;
                        st.logs.drain(0..excess);
                    }
                }
            }
        });

        let node_net = node.clone();
        let disc_net = discovery.clone();
        rt.spawn(async move {
            let probe_ip = || -> Option<std::net::IpAddr> {
                let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
                s.connect("1.1.1.1:80").ok()?;
                Some(s.local_addr().ok()?.ip())
            };
            let mut last_ip = probe_ip();
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(4));
            loop {
                ticker.tick().await;
                let cur = probe_ip();
                if cur != last_ip {
                    last_ip = cur;
                    let _ = disc_net.refresh();
                    node_net.on_network_changed().await;
                }
            }
        });

        let relay_input = node.relay_endpoint().unwrap_or_default();
        let device_id = identity.device_id().as_str().to_string();

        Self {
            rt,
            node,
            services,
            discovery,
            storage,
            listen_addr: listen_addr.to_string(),
            device_id,
            display_name,
            state,
            tab: Tab::Overview,
            selected_peer_id: String::new(),
            manual_pair_addr: String::new(),
            relay_pair_id: String::new(),
            relay_input,
            clip_input: String::new(),
            key_text_input: String::new(),
            url_input: "https://".to_string(),
            dial_input: String::new(),
            sms_number_input: String::new(),
            sms_body_input: String::new(),
            volume_slider: 50.0,
            brightness_slider: 70.0,
        }
    }

    fn trusted_peers(&self) -> Vec<(TrustedDeviceRecord, bool)> {
        let list = self.storage.list_trusted_devices().unwrap_or_default();
        let mut out = Vec::new();
        for p in list {
            if p.status != TrustStatus::Trusted {
                continue;
            }
            let online = self.rt.block_on(self.node.is_peer_connected(&p.device_id));
            out.push((p, online));
        }
        out
    }

    fn send_action(&self, peer_id_str: &str, action: &str, arg: &str) {
        let Ok(pid) = DeviceId::parse(peer_id_str) else {
            return;
        };
        let services = self.services.clone();
        let state = self.state.clone();
        let act = action.to_string();
        let a = arg.to_string();
        self.rt.spawn(async move {
            let res = services.control.send_remote_action(&pid, &act, &a).await;
            if let Ok(mut st) = state.lock() {
                match res {
                    Ok((_ok, msg)) => st.last_status = msg,
                    Err(e) => st.last_status = format!("Error: {e}"),
                }
            }
        });
    }
}

impl egui_software_backend::App for SynkroWindowsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _backend: &mut SoftwareBackend) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));

        let trusted = self.trusted_peers();
        if self.selected_peer_id.is_empty()
            || !trusted.iter().any(|(p, _)| p.device_id.as_str() == self.selected_peer_id)
        {
            if let Some((first, _)) = trusted.iter().find(|(_, on)| *on).or_else(|| trusted.first())
            {
                self.selected_peer_id = first.device_id.as_str().to_string();
            }
        }

        egui::TopBottomPanel::top("top_nav").show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("SYNKRO");
                ui.separator();
                ui.selectable_value(&mut self.tab, Tab::Overview, "Overview");
                ui.selectable_value(&mut self.tab, Tab::Nearby, "Nearby");
                ui.selectable_value(&mut self.tab, Tab::Devices, "Devices");
                ui.selectable_value(&mut self.tab, Tab::Controls, "Controls");
                ui.selectable_value(&mut self.tab, Tab::FilesSync, "Files & Sync");
                ui.selectable_value(&mut self.tab, Tab::Diagnostics, "Diagnostics");
            });
        });

        egui::TopBottomPanel::bottom("status_bar").show_inside(ui, |ui| {
            if let Ok(st) = self.state.lock() {
                ui.horizontal(|ui| {
                    ui.label(format!("Status: {}", st.last_status));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(format!("Relay: {}", self.node.relay_endpoint().unwrap_or_default()));
                    });
                });
            }
        });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                // Pending pairing banner
                let pending = self
                    .state
                    .lock()
                    .map(|s| s.pending_pairings.clone())
                    .unwrap_or_default();
                for req in pending {
                    ui.group(|ui| {
                        ui.label(format!(
                            "Incoming pairing from {} — Code: {}",
                            req.peer_name, req.short_code
                        ));
                        ui.horizontal(|ui| {
                            if ui.button("Approve").clicked() {
                                let _ = self.node.approve_pairing(&req.session_id, &req.short_code, None);
                                if let Ok(mut st) = self.state.lock() {
                                    st.pending_pairings.retain(|x| x.session_id != req.session_id);
                                }
                            }
                            if ui.button("Reject").clicked() {
                                let _ = self.node.reject_pairing(&req.session_id, "rejected");
                                if let Ok(mut st) = self.state.lock() {
                                    st.pending_pairings.retain(|x| x.session_id != req.session_id);
                                }
                            }
                        });
                    });
                }

                match self.tab {
                    Tab::Overview => {
                        ui.heading(format!("{} (Windows)", self.display_name));
                        ui.label(format!("Device ID: {}", self.device_id));
                        ui.label(format!("Listen Address: {}", self.listen_addr));
                        ui.label(format!(
                            "Trusted Devices: {} ({} online)",
                            trusted.len(),
                            trusted.iter().filter(|(_, on)| *on).count()
                        ));
                        ui.separator();
                        for (p, online) in &trusted {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "{} [{}] — {}",
                                        p.display_name,
                                        p.platform.as_str().to_uppercase(),
                                        if *online { "Online" } else { "Offline" }
                                    ));
                                    if ui.button("Control").clicked() {
                                        self.selected_peer_id = p.device_id.as_str().to_string();
                                        self.tab = Tab::Controls;
                                    }
                                });
                            });
                        }
                    }
                    Tab::Nearby => {
                        ui.heading("Nearby Devices (mDNS)");
                        let peers: Vec<DiscoveredPeerInfo> = self.discovery.discovered_peers();
                        if peers.is_empty() {
                            ui.label("Scanning local network...");
                        }
                        for p in peers {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "{} ({}) — {:?}",
                                        p.display_name,
                                        p.platform.as_str(),
                                        p.addrs
                                    ));
                                    if let Some(addr) = p.addrs.first().copied() {
                                        if ui.button("Pair").clicked() {
                                            let node = self.node.clone();
                                            let state = self.state.clone();
                                            self.rt.spawn(async move {
                                                match node
                                                    .pair_with_addr(addr, Capability::standard_pairing_set())
                                                    .await
                                                {
                                                    Ok(h) => {
                                                        if let Ok(mut st) = state.lock() {
                                                            st.last_status = format!(
                                                                "Pairing started — code {}",
                                                                h.short_code
                                                            );
                                                        }
                                                    }
                                                    Err(e) => {
                                                        if let Ok(mut st) = state.lock() {
                                                            st.last_status = format!("Pair failed: {e}");
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                    }
                                });
                            });
                        }
                        ui.separator();
                        ui.heading("Manual Pair (LAN IP:Port)");
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut self.manual_pair_addr);
                            if ui.button("Pair IP").clicked() {
                                if let Ok(addr) = self.manual_pair_addr.trim().parse::<SocketAddr>() {
                                    let node = self.node.clone();
                                    self.rt.spawn(async move {
                                        let _ = node
                                            .pair_with_addr(addr, Capability::standard_pairing_set())
                                            .await;
                                    });
                                }
                            }
                        });
                        ui.heading("Pair Online via Relay (Device ID)");
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut self.relay_pair_id);
                            if ui.button("Pair Online").clicked() {
                                if let Ok(pid) = DeviceId::parse(self.relay_pair_id.trim()) {
                                    let node = self.node.clone();
                                    self.rt.spawn(async move {
                                        let _ = node
                                            .pair_via_relay(&pid, Capability::standard_pairing_set())
                                            .await;
                                    });
                                }
                            }
                        });
                    }
                    Tab::Devices => {
                        ui.heading("Trusted Devices");
                        for (p, online) in &trusted {
                            ui.group(|ui| {
                                ui.label(format!(
                                    "{} ({}) — {}",
                                    p.display_name,
                                    p.platform.as_str(),
                                    if *online { "Connected" } else { "Disconnected" }
                                ));
                                ui.label(format!("ID: {}", p.device_id.as_str()));
                                ui.horizontal(|ui| {
                                    if ui.button("Connect Relay").clicked() {
                                        let node = self.node.clone();
                                        let pid = p.device_id.clone();
                                        self.rt.spawn(async move {
                                            let _ = node.connect_via_relay(&pid).await;
                                        });
                                    }
                                    if ui.button("Ping").clicked() {
                                        let node = self.node.clone();
                                        let pid = p.device_id.clone();
                                        let state = self.state.clone();
                                        self.rt.spawn(async move {
                                            if let Ok(rtt) = node.ping_peer(&pid).await {
                                                if let Ok(mut st) = state.lock() {
                                                    st.last_status = format!("Ping: {rtt} ms");
                                                }
                                            }
                                        });
                                    }
                                    if ui.button("Revoke").clicked() {
                                        let node = self.node.clone();
                                        let pid = p.device_id.clone();
                                        self.rt.spawn(async move {
                                            let _ = node.revoke_peer(&pid, "revoked in Windows UI").await;
                                        });
                                    }
                                });
                            });
                        }
                    }
                    Tab::Controls => {
                        ui.heading("Controls (Auto-Detected by Target OS)");
                        ui.horizontal(|ui| {
                            for (p, on) in &trusted {
                                let label = format!(
                                    "{} [{}]{}",
                                    p.display_name,
                                    p.platform.as_str(),
                                    if *on { " ●" } else { "" }
                                );
                                if ui
                                    .selectable_label(
                                        self.selected_peer_id == p.device_id.as_str(),
                                        label,
                                    )
                                    .clicked()
                                {
                                    self.selected_peer_id = p.device_id.as_str().to_string();
                                }
                            }
                        });

                        let target = trusted
                            .iter()
                            .find(|(p, _)| p.device_id.as_str() == self.selected_peer_id)
                            .map(|(p, _)| p.clone());

                        if let Some(peer) = target {
                            let plat = peer.platform.as_str().to_lowercase();
                            let pid = peer.device_id.as_str().to_string();
                            ui.label(format!("Connected UI Profile: {}", plat.to_uppercase()));
                            ui.separator();

                            // Shared Media & Volume
                            ui.group(|ui| {
                                ui.label("Media & Volume");
                                ui.horizontal(|ui| {
                                    if ui.button("Prev").clicked() {
                                        self.send_action(&pid, "media.control", "previous");
                                    }
                                    if ui.button("Play/Pause").clicked() {
                                        self.send_action(&pid, "media.control", "play_pause");
                                    }
                                    if ui.button("Next").clicked() {
                                        self.send_action(&pid, "media.control", "next");
                                    }
                                    if ui.button("Mute").clicked() {
                                        self.send_action(&pid, "media.volume", "mute");
                                    }
                                    if ui.button("Vol -").clicked() {
                                        self.send_action(&pid, "media.volume", "down");
                                    }
                                    if ui.button("Vol +").clicked() {
                                        self.send_action(&pid, "media.volume", "up");
                                    }
                                });
                                if ui
                                    .add(egui::Slider::new(&mut self.volume_slider, 0.0..=100.0).text("Volume %"))
                                    .changed()
                                {
                                    self.send_action(
                                        &pid,
                                        "media.volume",
                                        &(self.volume_slider.round() as i32).to_string(),
                                    );
                                }
                            });

                            if plat == "android" {
                                ui.group(|ui| {
                                    ui.label("Android Phone Controls");
                                    ui.horizontal(|ui| {
                                        if ui.button("Ring Phone").clicked() {
                                            self.send_action(&pid, "device.ring", "");
                                        }
                                        if ui.button("Ringer Normal").clicked() {
                                            self.send_action(&pid, "media.volume", "ringer:normal");
                                        }
                                        if ui.button("Vibrate").clicked() {
                                            self.send_action(&pid, "media.volume", "ringer:vibrate");
                                        }
                                        if ui.button("Silent").clicked() {
                                            self.send_action(&pid, "media.volume", "ringer:silent");
                                        }
                                        if ui.button("DND On").clicked() {
                                            self.send_action(&pid, "device.settings", "dnd:on");
                                        }
                                        if ui.button("DND Off").clicked() {
                                            self.send_action(&pid, "device.settings", "dnd:off");
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Dial:");
                                        ui.text_edit_singleline(&mut self.dial_input);
                                        if ui.button("Call").clicked() && !self.dial_input.trim().is_empty() {
                                            self.send_action(&pid, "telecom.dial", &format!("dial:{}", self.dial_input.trim()));
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("SMS To:");
                                        ui.text_edit_singleline(&mut self.sms_number_input);
                                        ui.label("Msg:");
                                        ui.text_edit_singleline(&mut self.sms_body_input);
                                        if ui.button("Send SMS").clicked() {
                                            self.send_action(
                                                &pid,
                                                "telecom.sms",
                                                &format!("sms:{}:{}", self.sms_number_input.trim(), self.sms_body_input),
                                            );
                                        }
                                    });
                                });
                            } else {
                                // Desktop (Linux or Windows)
                                ui.group(|ui| {
                                    ui.label(if plat == "windows" {
                                        "Windows PC Touchpad & Keyboard"
                                    } else {
                                        "Linux PC Touchpad & Keyboard"
                                    });
                                    let (resp, _painter) = ui.allocate_painter(
                                        egui::vec2(320.0, 140.0),
                                        egui::Sense::drag(),
                                    );
                                    ui.painter().rect_stroke(
                                        resp.rect,
                                        8.0,
                                        egui::Stroke::new(1.0_f32, egui::Color32::GRAY),
                                        egui::StrokeKind::Inside,
                                    );
                                    if resp.dragged() {
                                        let delta = resp.drag_delta();
                                        let dx = (delta.x * 1.8) as i32;
                                        let dy = (delta.y * 1.8) as i32;
                                        if dx != 0 || dy != 0 {
                                            self.send_action(&pid, "input.mouse_move", &format!("{dx},{dy}"));
                                        }
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.button("Left Click").clicked() {
                                            self.send_action(&pid, "input.mouse_click", "left");
                                        }
                                        if ui.button("Right Click").clicked() {
                                            self.send_action(&pid, "input.mouse_click", "right");
                                        }
                                        if ui.button("Double Click").clicked() {
                                            self.send_action(&pid, "input.mouse_click", "double");
                                        }
                                        if ui.button("Scroll Up").clicked() {
                                            self.send_action(&pid, "input.mouse_scroll", "up");
                                        }
                                        if ui.button("Scroll Down").clicked() {
                                            self.send_action(&pid, "input.mouse_scroll", "down");
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.text_edit_singleline(&mut self.key_text_input);
                                        if ui.button("Type Text").clicked() && !self.key_text_input.is_empty() {
                                            let t = self.key_text_input.clone();
                                            self.key_text_input.clear();
                                            self.send_action(&pid, "input.key_text", &t);
                                        }
                                        if ui.button("Enter").clicked() {
                                            self.send_action(&pid, "input.key_press", "Return");
                                        }
                                        if ui.button("Backspace").clicked() {
                                            self.send_action(&pid, "input.key_press", "BackSpace");
                                        }
                                    });
                                });

                                ui.group(|ui| {
                                    ui.label("System, Power & Workspaces");
                                    ui.horizontal(|ui| {
                                        if ui.button("Lock").clicked() {
                                            self.send_action(&pid, "system.lock", "");
                                        }
                                        if ui.button("Sleep/Suspend").clicked() {
                                            self.send_action(&pid, "system.power", "suspend");
                                        }
                                        if ui.button("Reboot").clicked() {
                                            self.send_action(&pid, "system.power", "reboot");
                                        }
                                        if ui.button("Night Light").clicked() {
                                            self.send_action(&pid, "system.night_light", "toggle");
                                        }
                                        if ui.button("Prev Desktop").clicked() {
                                            self.send_action(&pid, "workspace.switch", "prev");
                                        }
                                        if ui.button("Next Desktop").clicked() {
                                            self.send_action(&pid, "workspace.switch", "next");
                                        }
                                    });
                                    if ui
                                        .add(egui::Slider::new(&mut self.brightness_slider, 5.0..=100.0).text("Brightness %"))
                                        .changed()
                                    {
                                        self.send_action(
                                            &pid,
                                            "system.brightness",
                                            &(self.brightness_slider.round() as i32).to_string(),
                                        );
                                    }
                                });

                                ui.group(|ui| {
                                    ui.label(if plat == "windows" { "Windows Apps" } else { "Linux Apps" });
                                    ui.horizontal(|ui| {
                                        if ui.button("Browser").clicked() {
                                            self.send_action(&pid, "apps.launch", "browser");
                                        }
                                        if ui.button(if plat == "windows" { "Explorer" } else { "Files" }).clicked() {
                                            self.send_action(&pid, "apps.launch", "files");
                                        }
                                        if ui.button("Terminal").clicked() {
                                            self.send_action(&pid, "apps.launch", "terminal");
                                        }
                                        if ui.button("Calculator").clicked() {
                                            self.send_action(&pid, "apps.launch", "calculator");
                                        }
                                        if ui.button("Settings").clicked() {
                                            self.send_action(&pid, "apps.launch", "settings");
                                        }
                                        if ui.button(if plat == "windows" { "Notepad" } else { "Editor" }).clicked() {
                                            self.send_action(&pid, "apps.launch", "editor");
                                        }
                                    });
                                });
                            }

                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Open URL:");
                                    ui.text_edit_singleline(&mut self.url_input);
                                    if ui.button("Open").clicked() {
                                        self.send_action(&pid, "system.open_url", self.url_input.trim());
                                    }
                                });
                            });
                        } else {
                            ui.label("No trusted devices yet. Pair a device in Nearby first.");
                        }
                    }
                    Tab::FilesSync => {
                        ui.heading("Send File");
                        if ui.button("Choose File & Send to Selected Device").clicked()
                            && !self.selected_peer_id.is_empty()
                        {
                            if let Some(path) = rfd::FileDialog::new().pick_file() {
                                if let Ok(pid) = DeviceId::parse(&self.selected_peer_id) {
                                    let services = self.services.clone();
                                    let state = self.state.clone();
                                    self.rt.spawn(async move {
                                        let res = services.files.send_file(&pid, &path).await;
                                        if let Ok(mut st) = state.lock() {
                                            st.last_status = match res {
                                                Ok(_) => format!("Sent {}", path.display()),
                                                Err(e) => format!("Send failed: {e}"),
                                            };
                                        }
                                    });
                                }
                            }
                        }
                        ui.separator();
                        ui.heading("Clipboard Sync");
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut self.clip_input);
                            if ui.button("Push Clipboard").clicked() && !self.clip_input.is_empty() {
                                let txt = self.clip_input.clone();
                                let services = self.services.clone();
                                self.rt.spawn(async move {
                                    let _ = services.sync.push_clipboard(&txt).await;
                                });
                            }
                        });
                    }
                    Tab::Diagnostics => {
                        ui.heading("Online Relay Server");
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut self.relay_input);
                            if ui.button("Save Relay").clicked() {
                                let node = self.node.clone();
                                let val = self.relay_input.trim().to_string();
                                self.rt.spawn(async move {
                                    let _ = node
                                        .set_relay_endpoint(if val.is_empty() { None } else { Some(&val) })
                                        .await;
                                });
                            }
                        });
                        ui.separator();
                        ui.heading("Logs");
                        if let Ok(st) = self.state.lock() {
                            for line in st.logs.iter().rev().take(50) {
                                ui.label(line);
                            }
                        }
                    }
                }
            });
        });
    }
}

fn main() {
    let settings = SoftwareBackendAppConfiguration::new()
        .inner_size(Some(egui::vec2(960.0, 680.0)))
        .title(Some("SYNKRO".to_string()));

    if let Err(e) = egui_software_backend::run_app_with_software_backend(settings, SynkroWindowsApp::new) {
        let log_dir = default_data_dir();
        let _ = std::fs::create_dir_all(&log_dir);
        let _ = std::fs::write(log_dir.join("ui.log"), format!("software backend error: {e:?}\n"));
    }
}
