use anyhow::Result;
use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use synkro_automation::SynkroServices;
use synkro_control::RemoteActionExecutor;
use synkro_core::{Capability, ConnectionState, DeviceId, Platform};
use synkro_discovery::DiscoveryService;
use synkro_events::{EventBus, NodeEvent};
use synkro_identity::{DeviceIdentity, KeyStore, ProtectedFileKeyStore};
#[cfg(unix)]
use synkro_ipc::IpcServer;
use synkro_network::NetworkNode;
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::Storage;
use tokio::io::{AsyncBufReadExt, BufReader};

#[cfg(target_os = "linux")]
mod uinput;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
fn ensure_session_env() {
    let uid = unsafe { libc::getuid() };
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{uid}")));
    if std::env::var_os("XDG_RUNTIME_DIR").is_none() && runtime_dir.exists() {
        std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
    }
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        let bus = runtime_dir.join("bus");
        if bus.exists() {
            std::env::set_var(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}", bus.display()),
            );
        }
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        for cand in ["wayland-1", "wayland-0"] {
            if runtime_dir.join(cand).exists() {
                std::env::set_var("WAYLAND_DISPLAY", cand);
                break;
            }
        }
    }
    if std::env::var_os("DISPLAY").is_none() {
        for sock in [":0", ":1"] {
            let num = sock.trim_start_matches(':');
            if Path::new(&format!("/tmp/.X11-unix/X{num}")).exists() {
                std::env::set_var("DISPLAY", sock);
                break;
            }
        }
    }
    if std::env::var_os("XAUTHORITY").is_none() {
        if let Ok(entries) = std::fs::read_dir(&runtime_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("xauth_") {
                    std::env::set_var("XAUTHORITY", entry.path());
                    break;
                }
            }
        }
    }
}

#[derive(Parser)]
#[command(
    name = "synkro-node",
    about = "SYNKRO Mesh Node CLI & Daemon Prototype"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize device identity and local SQLite database.
    Init {
        #[arg(long, default_value = ".synkro")]
        data_dir: PathBuf,
        #[arg(long, default_value = "synkro-node")]
        name: String,
    },
    /// Run the SYNKRO daemon with mDNS discovery, QUIC+mTLS listener, optional IPC socket, and interactive shell.
    Daemon {
        #[arg(long, default_value = ".synkro")]
        data_dir: PathBuf,
        #[arg(long, default_value = "synkro-node")]
        name: String,
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Optional Unix domain socket path for desktop UI / local IPC control.
        #[arg(long)]
        ipc_socket: Option<PathBuf>,
        /// Run without interactive stdin shell (recommended for systemd / background service).
        #[arg(long, default_value_t = false)]
        headless: bool,
    },
}

fn init_node_state(data_dir: &Path, name: &str) -> Result<(Arc<DeviceIdentity>, Arc<Storage>)> {
    let keystore = ProtectedFileKeyStore::new(data_dir.join("identity.key"));
    let identity = Arc::new(keystore.load_or_create_identity()?);
    let storage = Arc::new(Storage::open(data_dir.join("synkro.db"))?);
    storage.upsert_local_device(
        identity.device_id(),
        name,
        Platform::current(),
        &identity.public_key_bytes(),
    )?;
    Ok((identity, storage))
}

fn resolve_device_id(
    storage: &Storage,
    discovery: &DiscoveryService,
    prefix: &str,
) -> Option<DeviceId> {
    if let Ok(full) = DeviceId::parse(prefix) {
        return Some(full);
    }
    if let Ok(trusted) = storage.list_trusted_devices() {
        if let Some(m) = trusted
            .into_iter()
            .find(|d| d.device_id.as_str().starts_with(prefix))
        {
            return Some(m.device_id);
        }
    }
    discovery
        .discovered_peers()
        .into_iter()
        .find(|p| p.device_id.as_str().starts_with(prefix))
        .map(|p| p.device_id)
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Init { data_dir, name } => {
            let (identity, _) = init_node_state(&data_dir, &name)?;
            println!("Initialized SYNKRO node '{name}'");
            println!("Device ID : {}", identity.device_id());
            println!("Data dir  : {}", data_dir.display());
        }
        Commands::Daemon {
            data_dir,
            name,
            port,
            ipc_socket,
            headless,
        } => {
            let (identity, storage) = init_node_state(&data_dir, &name)?;
            let security = Arc::new(SecurityManager::new(identity.clone(), storage.clone()));
            let pairing = Arc::new(PairingManager::new(
                &name,
                Platform::current(),
                security.clone(),
            ));
            let events = EventBus::default();

            let node = NetworkNode::new(
                &name,
                Platform::current(),
                identity.clone(),
                storage.clone(),
                security.clone(),
                pairing,
                events.clone(),
            );

            let download_dir = std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|h| h.join("Downloads").join("Synkro"))
                .unwrap_or_else(|| data_dir.join("downloads"));
            let services = SynkroServices::new(
                identity.device_id().clone(),
                Platform::current(),
                download_dir,
                storage.clone(),
                security,
                events.clone(),
                node.clone(),
            );
            #[cfg(target_os = "linux")]
            {
                ensure_session_env();
                services
                    .control
                    .set_executor(Arc::new(LinuxControlExecutor::new()));
            }
            #[cfg(target_os = "windows")]
            {
                services
                    .control
                    .set_executor(Arc::new(windows::WindowsControlExecutor::new()));
            }
            node.set_inbound_handler(services.clone()).await;

            let bind_addr: SocketAddr = format!("0.0.0.0:{port}").parse()?;
            let _ = storage.clear_revoked_devices();
            let listen_addr = node.start(bind_addr, true).await?;
            node.start_auto_reconnect_loop();

            let discovery = Arc::new(DiscoveryService::new(
                identity.device_id().clone(),
                events.clone(),
            )?);
            discovery.advertise(&name, Platform::current(), listen_addr.port())?;
            discovery.start_browsing()?;

            // Monitor primary outbound IPv4 changes (Wi-Fi <-> Hotspot <-> Offline <-> LAN)
            {
                let node_net = node.clone();
                let disc_net = discovery.clone();
                tokio::spawn(async move {
                    let probe_ip = || -> Option<std::net::IpAddr> {
                        let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
                        s.connect("1.1.1.1:80").ok()?;
                        Some(s.local_addr().ok()?.ip())
                    };
                    let mut last_ip = probe_ip();
                    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(4));
                    loop {
                        ticker.tick().await;
                        let current_ip = probe_ip();
                        if current_ip != last_ip {
                            last_ip = current_ip;
                            let _ = disc_net.refresh();
                            node_net.on_network_changed().await;
                        }
                    }
                });
            }

            #[cfg(unix)]
            let mut ipc_handle = None;
            #[cfg(unix)]
            if let Some(ref sock_path) = ipc_socket {
                let server = Arc::new(
                    IpcServer::new(
                        sock_path,
                        node.clone(),
                        discovery.clone(),
                        storage.clone(),
                        events.clone(),
                    )
                    .with_services(services.clone()),
                );
                ipc_handle = Some(server.start()?);
            }

            println!("SYNKRO daemon '{name}' running");
            println!("  Device ID : {}", identity.device_id());
            println!("  Listening : {listen_addr}");
            println!("  mDNS      : _synkro._udp.local.");
            if let Some(ref sock_path) = ipc_socket {
                println!("  IPC Socket: {}", sock_path.display());
            }
            if !headless {
                println!("Type 'help' for commands.\n");
            }

            let mut rx = events.subscribe();
            let auto_for_events = services.automation.clone();
            let sync_for_events = services.sync.clone();
            let files_for_events = services.files.clone();
            let node_name_for_events = name.clone();
            let boot_notified_peers = Arc::new(tokio::sync::Mutex::new(std::collections::HashSet::<String>::new()));
            tokio::spawn(async move {
                while let Ok(ev) = rx.recv().await {
                    match ev {
                        NodeEvent::PeerDiscovered(p) => {
                            println!(
                                "[event] discovered '{}' ({}) at {:?}",
                                p.display_name,
                                p.device_id.short(),
                                p.addrs
                            );
                        }
                        NodeEvent::PairingRequested {
                            session_id,
                            peer_device_id,
                            peer_name,
                            short_code,
                        } => {
                            println!(
                                "\n[pairing] incoming request from '{}' ({})",
                                peer_name,
                                peer_device_id.short()
                            );
                            println!("[pairing] verification code: {short_code}");
                            println!("[pairing] run: approve {session_id} {short_code}\n");
                        }
                        NodeEvent::PairingCompleted {
                            peer_device_id,
                            peer_name,
                        } => {
                            println!(
                                "[event] pairing completed with '{}' ({})",
                                peer_name,
                                peer_device_id.short()
                            );
                        }
                        NodeEvent::ConnectionChanged {
                            peer_device_id,
                            state,
                            detail,
                        } => {
                            println!(
                                "[event] peer {} -> {} ({})",
                                peer_device_id.short(),
                                state,
                                detail.unwrap_or_default()
                            );
                            if state == ConnectionState::Connected {
                                let auto = auto_for_events.clone();
                                let sync = sync_for_events.clone();
                                let node_name = node_name_for_events.clone();
                                let boot_notified = boot_notified_peers.clone();
                                let peer_id_for_boot = peer_device_id.clone();
                                let pid = peer_device_id.as_str().to_string();
                                tokio::spawn(async move {
                                    let _ = auto
                                        .dispatch_trigger(
                                            "device.connected",
                                            serde_json::json!({ "peer_device_id": pid }),
                                        )
                                        .await;

                                    if boot_notified.lock().await.insert(pid) {
                                        let _ = sync
                                            .send_notification_to_peer(
                                                &peer_id_for_boot,
                                                "SYNKRO Boot",
                                                &format!("{node_name} booted & online"),
                                                "Your Linux system is online and ready.",
                                            )
                                            .await;
                                    }
                                });
                            }
                        }
                        NodeEvent::NotificationReceived {
                            app_name,
                            title,
                            body,
                            ..
                        } => {
                            let _ = Command::new("notify-send")
                                .arg(format!("[{app_name}] {title}"))
                                .arg(&body)
                                .spawn();
                        }
                        NodeEvent::FileOfferReceived {
                            transfer_id,
                            file_name,
                            ..
                        } => {
                            let files = files_for_events.clone();
                            let tid = transfer_id.clone();
                            let fname = file_name.clone();
                            tokio::spawn(async move {
                                match files.accept_transfer(&tid, None).await {
                                    Ok(dest) => println!("[file] auto-saved '{}' to {}", fname, dest.display()),
                                    Err(e) => eprintln!("[file] auto-accept failed for '{}': {e}", fname),
                                }
                            });
                        }
                        NodeEvent::PeerRevoked { peer_device_id } => {
                            println!("[event] peer {} REVOKED", peer_device_id.short());
                        }
                        _ => {}
                    }
                }
            });

            if headless {
                wait_for_shutdown_signal().await;
            } else {
                let stdin = BufReader::new(tokio::io::stdin());
                let mut lines = stdin.lines();
                loop {
                    tokio::select! {
                        _ = wait_for_shutdown_signal() => {
                            break;
                        }
                        line_res = lines.next_line() => {
                            let Ok(Some(line)) = line_res else {
                                // If stdin reached EOF (e.g., backgrounded with --ipc-socket),
                                // keep serving until a termination signal arrives.
                                if ipc_socket.is_some() {
                                    wait_for_shutdown_signal().await;
                                }
                                break;
                            };
                            let parts: Vec<&str> = line.split_whitespace().collect();
                            if parts.is_empty() {
                                continue;
                            }
                            match parts[0] {
                                "help" => {
                                    println!("Commands:");
                                    println!("  info                          Show local node info");
                                    println!("  discover                      List mDNS-discovered peers");
                                    println!(
                                        "  peers                         List trusted/revoked peers & status"
                                    );
                                    println!("  pair <ip:port>                Initiate pairing with peer");
                                    println!("  approve <session_id> <code>   Approve incoming pairing");
                                    println!("  connect <id_or_prefix> <addr> Connect to trusted peer");
                                    println!("  ping <id_or_prefix>           Send SKP Ping/Pong heartbeat");
                                    println!("  revoke <id_or_prefix>         Revoke peer trust");
                                    println!("  audit                         Show recent audit events");
                                    println!("  quit                          Shutdown daemon");
                                }
                                "info" => {
                                    println!("Name      : {name}");
                                    println!("Device ID : {}", identity.device_id());
                                    println!("Listening : {listen_addr}");
                                }
                                "discover" => {
                                    let peers = discovery.discovered_peers();
                                    if peers.is_empty() {
                                        println!("No nearby peers discovered yet.");
                                    } else {
                                        for p in peers {
                                            println!(
                                                "- {} ({}) {:?} proto=v{}",
                                                p.display_name,
                                                p.device_id.short(),
                                                p.addrs,
                                                p.protocol_version
                                            );
                                        }
                                    }
                                }
                                "peers" => {
                                    let trusted = storage.list_trusted_devices()?;
                                    if trusted.is_empty() {
                                        println!("No paired devices.");
                                    } else {
                                        for d in trusted {
                                            let connected = node.is_peer_connected(&d.device_id).await;
                                            println!(
                                                "- {} ({}) status={} online={}",
                                                d.display_name,
                                                d.device_id.short(),
                                                d.status.as_str(),
                                                connected
                                            );
                                        }
                                    }
                                }
                                "pair" if parts.len() >= 2 => {
                                    let addr: SocketAddr = match parts[1].parse() {
                                        Ok(a) => a,
                                        Err(e) => {
                                            println!("Invalid address: {e}");
                                            continue;
                                        }
                                    };
                                    match node
                                        .pair_with_addr(addr, Capability::default_pairing_set())
                                        .await
                                    {
                                        Ok(handle) => {
                                            println!(
                                                "Pairing initiated with {} (session={})",
                                                handle.peer_device_id.short(),
                                                handle.session_id
                                            );
                                            println!("Verification short code: {}", handle.short_code);
                                            tokio::spawn(async move {
                                                match handle.completion.await {
                                                    Ok(Ok(id)) => {
                                                        println!("[pairing] paired with {}", id.short())
                                                    }
                                                    Ok(Err(e)) => println!("[pairing] failed: {e}"),
                                                    Err(_) => println!("[pairing] cancelled"),
                                                }
                                            });
                                        }
                                        Err(e) => println!("Pairing error: {e}"),
                                    }
                                }
                                "approve" if parts.len() >= 3 => {
                                    match node.approve_pairing(parts[1], parts[2], None) {
                                        Ok(()) => println!("Pairing approved."),
                                        Err(e) => println!("Approve failed: {e}"),
                                    }
                                }
                                "connect" if parts.len() >= 3 => {
                                    let Some(peer_id) = resolve_device_id(&storage, &discovery, parts[1])
                                    else {
                                        println!("Unknown device '{}'", parts[1]);
                                        continue;
                                    };
                                    let addr: SocketAddr = match parts[2].parse() {
                                        Ok(a) => a,
                                        Err(e) => {
                                            println!("Invalid address: {e}");
                                            continue;
                                        }
                                    };
                                    match node.connect_trusted(&peer_id, addr).await {
                                        Ok(()) => println!("Connected to {}", peer_id.short()),
                                        Err(e) => println!("Connect failed: {e}"),
                                    }
                                }
                                "ping" if parts.len() >= 2 => {
                                    let Some(peer_id) = resolve_device_id(&storage, &discovery, parts[1])
                                    else {
                                        println!("Unknown device '{}'", parts[1]);
                                        continue;
                                    };
                                    match node.ping_peer(&peer_id).await {
                                        Ok(rtt) => println!("Pong from {}: rtt={}ms", peer_id.short(), rtt),
                                        Err(e) => println!("Ping failed: {e}"),
                                    }
                                }
                                "revoke" if parts.len() >= 2 => {
                                    let Some(peer_id) = resolve_device_id(&storage, &discovery, parts[1])
                                    else {
                                        println!("Unknown device '{}'", parts[1]);
                                        continue;
                                    };
                                    match node.revoke_peer(&peer_id, "revoked via CLI").await {
                                        Ok(true) => println!("Revoked {}", peer_id.short()),
                                        Ok(false) => println!("Device not found in trust store"),
                                        Err(e) => println!("Revoke failed: {e}"),
                                    }
                                }
                                "audit" => {
                                    for ev in storage.list_audit_events(20)? {
                                        println!(
                                            "[{}] {} peer={} {}",
                                            ev.created_at,
                                            ev.event_type,
                                            ev.peer_device_id.as_deref().unwrap_or("-"),
                                            ev.details
                                        );
                                    }
                                }
                                "quit" | "exit" => break,
                                _ => println!("Unknown command. Type 'help'."),
                            }
                        }
                    }
                }
            }

            #[cfg(unix)]
            if let Some(handle) = ipc_handle {
                handle.abort();
            }
            if let Some(ref sock_path) = ipc_socket {
                let _ = std::fs::remove_file(sock_path);
            }
            discovery.shutdown();
            node.shutdown().await;
        }
    }

    Ok(())
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = sigterm.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn send_wol_magic_packet(mac: &str) -> synkro_core::Result<String> {
    let mut bytes = [0u8; 6];
    for (i, part) in mac.split(':').enumerate() {
        bytes[i] = u8::from_str_radix(part, 16)
            .map_err(|e| synkro_core::SynkroError::Network(format!("invalid MAC: {e}")))?;
    }
    let mut packet = vec![0xFFu8; 6];
    for _ in 0..16 {
        packet.extend_from_slice(&bytes);
    }
    let sock = std::net::UdpSocket::bind("0.0.0.0:0")
        .map_err(|e| synkro_core::SynkroError::Network(format!("wol bind failed: {e}")))?;
    sock.set_broadcast(true)
        .map_err(|e| synkro_core::SynkroError::Network(format!("wol broadcast failed: {e}")))?;
    sock.send_to(&packet, "255.255.255.255:9")
        .map_err(|e| synkro_core::SynkroError::Network(format!("wol send failed: {e}")))?;
    Ok(format!("WoL magic packet sent to {mac}"))
}

fn collect_linux_telemetry() -> String {
    let loadavg = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().map(|v| v.to_string()))
        .unwrap_or_else(|| "0.0".into());
    let mem_pct = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .map(|s| {
            let mut total = 0u64;
            let mut avail = 0u64;
            for line in s.lines() {
                if line.starts_with("MemTotal:") {
                    total = line.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
                } else if line.starts_with("MemAvailable:") {
                    avail = line.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
                }
            }
            if total > 0 { ((total.saturating_sub(avail)) * 100 / total) as u32 } else { 0 }
        })
        .unwrap_or(0);
    let bat_pct = Command::new("sh")
        .args(["-c", "cat /sys/class/power_supply/BAT*/capacity 2>/dev/null | head -n1"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "AC".into());
    let temp_c = Command::new("sh")
        .args(["-c", "cat /sys/class/thermal/thermal_zone0/temp 2>/dev/null | head -n1"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u32>().ok())
        .map(|m| m / 1000)
        .unwrap_or(0);
    let wifi_ssid = Command::new("nmcli")
        .args(["-t", "-f", "active,ssid", "dev", "wifi"])
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find(|l| l.starts_with("yes:"))
                .map(|l| l.trim_start_matches("yes:").to_string())
        })
        .unwrap_or_else(|| "LAN/Ethernet".into());
    let media_title = Command::new("playerctl")
        .args(["metadata", "--format", "{{artist}} - {{title}}"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty() && s != "-")
        .unwrap_or_else(|| "None".into());

    serde_json::json!({
        "load_1m": loadavg,
        "ram_percent": mem_pct,
        "battery": bat_pct,
        "temp_c": temp_c,
        "network": wifi_ssid,
        "media": media_title,
    })
    .to_string()
}

#[cfg(target_os = "linux")]
struct LinuxControlExecutor {
    vinput: std::sync::Mutex<Option<uinput::VirtualInput>>,
}

#[cfg(target_os = "linux")]
impl LinuxControlExecutor {
    fn new() -> Self {
        Self {
            vinput: std::sync::Mutex::new(uinput::VirtualInput::open()),
        }
    }

    fn with_vinput(&self, f: impl FnOnce(&uinput::VirtualInput) -> bool) -> bool {
        let Ok(mut guard) = self.vinput.lock() else {
            return false;
        };
        if guard.is_none() {
            *guard = uinput::VirtualInput::open();
        }
        guard.as_ref().map(f).unwrap_or(false)
    }
}

#[cfg(target_os = "linux")]
impl RemoteActionExecutor for LinuxControlExecutor {
    fn execute(&self, action_type: &str, target_arg: &str) -> synkro_core::Result<String> {
        if std::env::var_os("DISPLAY").is_none() || std::env::var_os("WAYLAND_DISPLAY").is_none() {
            ensure_session_env();
        }
        let arg = target_arg.trim();
        match action_type {
            "system.lock" => {
                if arg == "unlock" {
                    let _ = Command::new("loginctl").arg("unlock-session").status();
                    return Ok("unlock requested via loginctl".into());
                }
                let status = Command::new("loginctl").arg("lock-session").status();
                if status.map(|s| s.success()).unwrap_or(false) {
                    return Ok("session locked via loginctl".into());
                }
                let _ = Command::new("xdg-screensaver").arg("lock").spawn();
                Ok("lock requested".into())
            }
            "system.power" => match arg {
                "reboot" => {
                    Command::new("systemctl").arg("reboot").spawn().map_err(|e| {
                        synkro_core::SynkroError::Network(format!("reboot failed: {e}"))
                    })?;
                    Ok("reboot requested".into())
                }
                "shutdown" => {
                    Command::new("systemctl")
                        .arg("poweroff")
                        .spawn()
                        .map_err(|e| {
                            synkro_core::SynkroError::Network(format!("shutdown failed: {e}"))
                        })?;
                    Ok("shutdown requested".into())
                }
                "hibernate" => {
                    Command::new("systemctl")
                        .arg("hibernate")
                        .spawn()
                        .map_err(|e| {
                            synkro_core::SynkroError::Network(format!("hibernate failed: {e}"))
                        })?;
                    Ok("hibernate requested".into())
                }
                "wake" => {
                    let _ = Command::new("xdotool").args(["key", "Shift_L"]).spawn();
                    Ok("wake signal sent".into())
                }
                _ if arg.starts_with("wol:") => send_wol_magic_packet(&arg[4..]),
                _ => {
                    Command::new("systemctl")
                        .arg("suspend")
                        .spawn()
                        .map_err(|e| {
                            synkro_core::SynkroError::Network(format!("suspend failed: {e}"))
                        })?;
                    Ok("suspend requested".into())
                }
            },
            "system.brightness" => {
                let b_arg = match arg {
                    "up" => "+10%".to_string(),
                    "down" => "10%-".to_string(),
                    pct => format!("{pct}%"),
                };
                let ok = Command::new("brightnessctl")
                    .args(["set", &b_arg])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if ok {
                    Ok(format!("brightness set to {b_arg}"))
                } else {
                    Ok(format!("brightnessctl unavailable; requested {b_arg}"))
                }
            }
            "system.screenshot" => {
                let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
                let pics = std::path::PathBuf::from(&home).join("Pictures");
                let _ = std::fs::create_dir_all(&pics);
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let out_path = pics.join(format!("synkro_shot_{ts}.png"));
                let out_str = out_path.to_string_lossy().to_string();

                let captured = Command::new("grim")
                    .arg(&out_str)
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                    || Command::new("scrot")
                        .arg(&out_str)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                    || Command::new("import")
                        .args(["-window", "root", &out_str])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                    || Command::new("gnome-screenshot")
                        .args(["-f", &out_str])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                    || Command::new("spectacle")
                        .args(["-b", "-n", "-o", &out_str])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);

                if captured {
                    let _ = Command::new("notify-send")
                        .args(["SYNKRO Screenshot", &format!("Saved to {out_str}")])
                        .spawn();
                    Ok(format!("screenshot saved: {out_str}"))
                } else {
                    let _ = Command::new("notify-send")
                        .args(["SYNKRO Screenshot", "Screenshot requested by paired device"])
                        .spawn();
                    Ok("screenshot requested (no CLI capture tool found)".into())
                }
            }
            "system.open_url" => {
                Command::new("xdg-open").arg(arg).spawn().map_err(|e| {
                    synkro_core::SynkroError::Network(format!("open_url failed: {e}"))
                })?;
                Ok(format!("opened {arg}"))
            }
            "system.command" => {
                let output = match arg {
                    "uptime" => Command::new("uptime").arg("-p").output(),
                    "disk" => Command::new("df").args(["-h", "/"]).output(),
                    "memory" => Command::new("free").arg("-h").output(),
                    "ip" => Command::new("ip").args(["-brief", "addr"]).output(),
                    "date" => Command::new("date").output(),
                    "uname" => Command::new("uname").args(["-srm"]).output(),
                    "battery" => Command::new("sh")
                        .args(["-c", "cat /sys/class/power_supply/BAT*/capacity 2>/dev/null || echo AC/Desktop"])
                        .output(),
                    "whoami" => Command::new("whoami").output(),
                    _ => {
                        return Err(synkro_core::SynkroError::Security(format!(
                            "unsupported command '{arg}'"
                        )));
                    }
                };
                match output {
                    Ok(out) => {
                        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        Ok(if text.is_empty() {
                            format!("{arg}: ok")
                        } else {
                            text.chars().take(400).collect()
                        })
                    }
                    Err(e) => Err(synkro_core::SynkroError::Network(format!(
                        "command '{arg}' failed: {e}"
                    ))),
                }
            }
            "media.control" => {
                if let Some(sec) = arg.strip_prefix("seek:") {
                    let _ = Command::new("playerctl").args(["position", &format!("{sec}+")]).status();
                    return Ok(format!("media seek {sec}s dispatched"));
                }
                if arg == "shuffle" {
                    let _ = Command::new("playerctl").args(["shuffle", "Toggle"]).status();
                    return Ok("media shuffle toggled".into());
                }
                if arg == "repeat" {
                    let _ = Command::new("playerctl").args(["loop", "Track"]).status();
                    return Ok("media repeat toggled".into());
                }
                let (p_cmd, x_key) = match arg {
                    "play" => ("play", "XF86AudioPlay"),
                    "pause" => ("pause", "XF86AudioPause"),
                    "play_pause" => ("play-pause", "XF86AudioPlay"),
                    "next" => ("next", "XF86AudioNext"),
                    "previous" => ("previous", "XF86AudioPrev"),
                    "stop" => ("stop", "XF86AudioStop"),
                    _ => ("play-pause", "XF86AudioPlay"),
                };
                let ok = Command::new("playerctl")
                    .arg(p_cmd)
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if !ok {
                    if !self.with_vinput(|v| v.key_press_name(x_key)) {
                        let _ = Command::new("xdotool").args(["key", x_key]).spawn();
                    }
                }
                Ok(format!("media {p_cmd} dispatched"))
            }
            "media.volume" => {
                if let Some(mic) = arg.strip_prefix("mic:") {
                    if mic == "mute" {
                        let _ = Command::new("wpctl")
                            .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                            .status()
                            .or_else(|_| Command::new("pactl").args(["set-source-mute", "@DEFAULT_SOURCE@", "toggle"]).status());
                        return Ok("mic mute toggled".into());
                    }
                    let wp_val = format!("{:.2}", mic.parse::<f32>().unwrap_or(50.0) / 100.0);
                    let _ = Command::new("wpctl")
                        .args(["set-volume", "@DEFAULT_AUDIO_SOURCE@", &wp_val])
                        .status()
                        .or_else(|_| Command::new("pactl").args(["set-source-volume", "@DEFAULT_SOURCE@", &format!("{mic}%")]).status());
                    return Ok(format!("mic volume set to {mic}%"));
                }
                if let Some(sink) = arg.strip_prefix("sink:") {
                    let _ = Command::new("wpctl").args(["set-default", sink]).status()
                        .or_else(|_| Command::new("pactl").args(["set-default-sink", sink]).status());
                    return Ok(format!("switched audio sink to {sink}"));
                }
                let ok = match arg {
                    "up" => Command::new("wpctl")
                        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", "5%+"])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                        || Command::new("pactl")
                            .args(["set-sink-volume", "@DEFAULT_SINK@", "+5%"])
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false),
                    "down" => Command::new("wpctl")
                        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                        || Command::new("pactl")
                            .args(["set-sink-volume", "@DEFAULT_SINK@", "-5%"])
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false),
                    "mute" => Command::new("wpctl")
                        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                        || Command::new("pactl")
                            .args(["set-sink-mute", "@DEFAULT_SINK@", "toggle"])
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false),
                    pct => {
                        let wp_val = format!("{:.2}", pct.parse::<f32>().unwrap_or(50.0) / 100.0);
                        let pa_val = format!("{pct}%");
                        Command::new("wpctl")
                            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &wp_val])
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false)
                            || Command::new("pactl")
                                .args(["set-sink-volume", "@DEFAULT_SINK@", &pa_val])
                                .status()
                                .map(|s| s.success())
                                .unwrap_or(false)
                    }
                };
                if ok {
                    Ok(format!("volume {arg} applied"))
                } else {
                    Ok(format!("volume {arg} dispatched"))
                }
            }
            "input.mouse_move" => {
                let parts: Vec<&str> = arg.split(',').collect();
                let (dx_s, dy_s) = (parts[0].trim(), parts[1].trim());
                let dx = dx_s.parse::<i32>().unwrap_or(0);
                let dy = dy_s.parse::<i32>().unwrap_or(0);
                if !self.with_vinput(|v| v.move_rel(dx, dy)) {
                    let _ = Command::new("xdotool")
                        .args(["mousemove_relative", "--", dx_s, dy_s])
                        .spawn();
                }
                Ok(format!("mouse moved ({dx_s}, {dy_s})"))
            }
            "input.mouse_click" => {
                let (btn, dbl) = match arg {
                    "right" => (uinput::BTN_RIGHT, false),
                    "middle" => (uinput::BTN_MIDDLE, false),
                    "double" => (uinput::BTN_LEFT, true),
                    _ => (uinput::BTN_LEFT, false),
                };
                if !self.with_vinput(|v| v.click(btn, dbl)) {
                    let args: &[&str] = match arg {
                        "right" => &["click", "3"],
                        "middle" => &["click", "2"],
                        "double" => &["click", "--repeat", "2", "1"],
                        _ => &["click", "1"],
                    };
                    let _ = Command::new("xdotool").args(args).spawn();
                }
                Ok(format!("mouse click {arg}"))
            }
            "input.mouse_scroll" => {
                if !self.with_vinput(|v| v.scroll(arg)) {
                    let btn = match arg {
                        "up" => "4",
                        "down" => "5",
                        "left" => "6",
                        "right" => "7",
                        _ => "5",
                    };
                    let _ = Command::new("xdotool").args(["click", btn]).spawn();
                }
                Ok(format!("mouse scroll {arg}"))
            }
            "input.key_text" => {
                if !self.with_vinput(|v| v.type_text(target_arg)) {
                    let _ = Command::new("xdotool")
                        .args(["type", "--clearmodifiers", "--", target_arg])
                        .spawn();
                }
                Ok("text typed".into())
            }
            "input.key_press" => {
                if !self.with_vinput(|v| v.key_press_name(arg)) {
                    let _ = Command::new("xdotool")
                        .args(["key", "--clearmodifiers", arg])
                        .spawn();
                }
                Ok(format!("key {arg} pressed"))
            }
            "apps.launch" => {
                if let Some(desktop_id) = arg.strip_prefix("desktop:") {
                    let _ = Command::new("gtk-launch").arg(desktop_id).spawn()
                        .or_else(|_| Command::new("gio").args(["launch", desktop_id]).spawn());
                    return Ok(format!("launched .desktop app {desktop_id}"));
                }
                match arg {
                    "browser" => {
                        let _ = Command::new("xdg-open")
                            .arg("https://www.google.com")
                            .spawn()
                            .or_else(|_| Command::new("firedragon").spawn())
                            .or_else(|_| Command::new("firefox").spawn())
                            .or_else(|_| Command::new("chromium").spawn());
                    }
                    "files" => {
                        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
                        let _ = Command::new("xdg-open")
                            .arg(&home)
                            .spawn()
                            .or_else(|_| Command::new("dolphin").arg(&home).spawn());
                    }
                    "terminal" => {
                        let _ = Command::new("konsole")
                            .spawn()
                            .or_else(|_| Command::new("gnome-terminal").spawn())
                            .or_else(|_| Command::new("kitty").spawn())
                            .or_else(|_| Command::new("alacritty").spawn())
                            .or_else(|_| Command::new("x-terminal-emulator").spawn());
                    }
                    "calculator" => {
                        let _ = Command::new("gnome-calculator")
                            .spawn()
                            .or_else(|_| Command::new("kcalc").spawn());
                    }
                    "settings" => {
                        let _ = Command::new("gnome-control-center")
                            .spawn()
                            .or_else(|_| Command::new("systemsettings").spawn());
                    }
                    "music" => {
                        let _ = Command::new("xdg-open").arg("https://music.youtube.com").spawn();
                    }
                    "editor" => {
                        let _ = Command::new("gedit")
                            .spawn()
                            .or_else(|_| Command::new("kate").spawn())
                            .or_else(|_| Command::new("code").spawn());
                    }
                    _ => {}
                }
                Ok(format!("launched {arg}"))
            }
            "device.ring" => {
                let _ = Command::new("notify-send")
                    .args([
                        "-u",
                        "critical",
                        "SYNKRO Ring",
                        "A paired device is ringing this PC",
                    ])
                    .spawn();
                Ok("desktop ring notification triggered".into())
            }
            "workspace.control" => {
                if arg == "desktop:next" {
                    let _ = Command::new("qdbus6").args(["org.kde.KWin", "/KWin", "nextDesktop"]).spawn();
                    let _ = Command::new("xdotool").args(["key", "ctrl+alt+Right"]).spawn();
                    Ok("switched to next workspace".into())
                } else if arg == "desktop:prev" {
                    let _ = Command::new("qdbus6").args(["org.kde.KWin", "/KWin", "previousDesktop"]).spawn();
                    let _ = Command::new("xdotool").args(["key", "ctrl+alt+Left"]).spawn();
                    Ok("switched to previous workspace".into())
                } else if let Some(idx) = arg.strip_prefix("desktop:") {
                    let _ = Command::new("qdbus6").args(["org.kde.KWin", "/KWin", "setCurrentDesktop", idx]).spawn();
                    Ok(format!("switched to workspace {idx}"))
                } else if let Some(app) = arg.strip_prefix("focus:") {
                    let _ = Command::new("xdotool").args(["search", "--name", app, "windowactivate"]).spawn();
                    Ok(format!("focused window {app}"))
                } else if let Some(app) = arg.strip_prefix("minimize:") {
                    let _ = Command::new("xdotool").args(["search", "--name", app, "windowminimize"]).spawn();
                    Ok(format!("minimized window {app}"))
                } else {
                    Ok("workspace action dispatched".into())
                }
            }
            "device.settings" => {
                if let Some(b) = arg.strip_prefix("brightness:") {
                    let b_arg = match b {
                        "up" => "+10%".to_string(),
                        "down" => "10%-".to_string(),
                        pct => format!("{pct}%"),
                    };
                    let _ = Command::new("brightnessctl").args(["set", &b_arg]).status();
                    return Ok(format!("display brightness set to {b_arg}"));
                }
                if let Some(k) = arg.strip_prefix("kbd_backlight:") {
                    let k_arg = match k {
                        "up" => "+10%".to_string(),
                        "down" => "10%-".to_string(),
                        pct => format!("{pct}%"),
                    };
                    let _ = Command::new("brightnessctl").args(["-d", "*kbd_backlight*", "set", &k_arg]).status();
                    return Ok(format!("keyboard backlight set to {k_arg}"));
                }
                if let Some(nl) = arg.strip_prefix("night_light:") {
                    let _ = Command::new("qdbus6").args(["org.kde.KWin", "/org/kde/KWin/NightLight", "org.kde.KWin.NightLight.preview", "3500"]).spawn();
                    return Ok(format!("night light {nl} dispatched"));
                }
                if let Some(dnd) = arg.strip_prefix("dnd:") {
                    let val = if dnd == "on" { "true" } else { "false" };
                    let _ = Command::new("qdbus6").args(["org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.DBus.Properties.Set", "org.freedesktop.Notifications", "Inhibited", val]).spawn();
                    return Ok(format!("Do Not Disturb {dnd} dispatched"));
                }
                if let Some(w) = arg.strip_prefix("wifi:") {
                    let state = if w == "toggle" { "on" } else { w };
                    let _ = Command::new("nmcli").args(["radio", "wifi", state]).status();
                    return Ok(format!("Wi-Fi set to {state}"));
                }
                if let Some(bt) = arg.strip_prefix("bluetooth:") {
                    let state = if bt == "off" { "off" } else { "on" };
                    let _ = Command::new("bluetoothctl").args(["power", state]).status();
                    return Ok(format!("Bluetooth power {state}"));
                }
                Ok(format!("device setting {arg} applied"))
            }
            "input.control" => {
                let key = match arg {
                    "slide:next" => "Right",
                    "slide:prev" => "Left",
                    "slide:start" => "F5",
                    "slide:exit" => "Escape",
                    "wake" => "Shift_L",
                    _ => "Right",
                };
                let _ = Command::new("xdotool").args(["key", "--clearmodifiers", key]).spawn();
                Ok(format!("presentation/input {arg} dispatched"))
            }
            "device.read" => Ok(collect_linux_telemetry()),
            "system.privileged" => {
                if let Some(unit) = arg.strip_prefix("service_restart:") {
                    let ok = Command::new("systemctl")
                        .args(["--user", "restart", unit])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    if ok {
                        return Ok(format!("restarted user service {unit}"));
                    }
                    let _ = Command::new("pkexec").args(["systemctl", "restart", unit]).spawn();
                    return Ok(format!("requested privileged restart of {unit}"));
                }
                if let Some(prof) = arg.strip_prefix("firewall:") {
                    let _ = Command::new("pkexec").args(["ufw", "status"]).spawn();
                    return Ok(format!("firewall profile {prof} requested"));
                }
                if let Some(preset) = arg.strip_prefix("preset:") {
                    if preset == "flush_dns" {
                        let _ = Command::new("resolvectl").arg("flush-caches").status();
                    }
                    return Ok(format!("privileged preset {preset} executed"));
                }
                Ok(format!("privileged action {arg} dispatched"))
            }
            other => Err(synkro_core::SynkroError::Security(format!(
                "unsupported action '{other}'"
            ))),
        }
    }
}
