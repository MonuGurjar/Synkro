use std::sync::Arc;
use synkro_core::{Capability, Platform};
use synkro_events::{EventBus, NodeEvent};
use synkro_identity::DeviceIdentity;
use synkro_network::{NetworkNode, RelayServer};
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::Storage;

fn make_node(name: &str, dir: &std::path::Path) -> (Arc<NetworkNode>, EventBus, Arc<Storage>) {
    let identity = Arc::new(DeviceIdentity::generate());
    let storage = Arc::new(Storage::open(dir.join("synkro.db")).unwrap());
    let security = Arc::new(SecurityManager::new(identity.clone(), storage.clone()));
    let pairing = Arc::new(PairingManager::new(name, Platform::Linux, security.clone()));
    let events = EventBus::new(64);
    let node = NetworkNode::new(
        name,
        Platform::Linux,
        identity,
        storage.clone(),
        security,
        pairing,
        events.clone(),
    );
    (node, events, storage)
}

#[tokio::test]
async fn two_nodes_connect_and_ping_over_relay_with_mtls() {
    let tmp = std::env::temp_dir().join(format!("synkro-relay-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let dir_a = tmp.join("a");
    let dir_b = tmp.join("b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();

    // Start relay server on ephemeral loopback port
    let relay = Arc::new(
        RelayServer::bind("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap(),
    );
    let relay_addr = relay.local_addr().unwrap();
    let relay_task = relay.clone();
    tokio::spawn(async move {
        relay_task.run().await;
    });

    let (node_a, _ev_a, _) = make_node("Node-A", &dir_a);
    let (node_b, ev_b, _) = make_node("Node-B", &dir_b);

    let _addr_a = node_a
        .start("127.0.0.1:0".parse().unwrap(), true)
        .await
        .unwrap();
    let addr_b = node_b
        .start("127.0.0.1:0".parse().unwrap(), true)
        .await
        .unwrap();

    // Pair directly first to establish mTLS trust
    let mut rx_b = ev_b.subscribe();
    let handle = node_a
        .pair_with_addr(addr_b, vec![Capability::DeviceRead])
        .await
        .unwrap();
    let (sess_id, code) = loop {
        if let Ok(NodeEvent::PairingRequested {
            session_id,
            short_code,
            ..
        }) = rx_b.recv().await
        {
            break (session_id, short_code);
        }
    };
    node_b.approve_pairing(&sess_id, &code, None).unwrap();
    let peer_b_id = handle.completion.await.unwrap().unwrap();
    assert_eq!(peer_b_id, *node_b.device_id());

    // Configure relay on both nodes and connect strictly via the relay bridge
    let relay_str = relay_addr.to_string();
    node_a.set_relay_endpoint(Some(&relay_str)).await.unwrap();
    node_b.set_relay_endpoint(Some(&relay_str)).await.unwrap();

    tokio::time::sleep(std::time::Duration::from_millis(80)).await;

    node_a.connect_via_relay(node_b.device_id()).await.unwrap();
    let rtt = node_a.ping_peer(node_b.device_id()).await.unwrap();
    assert!(rtt < 5000);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn two_nodes_pair_via_ws_relay_and_upgrade_to_direct_lan() {
    let server_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("server");
    if !server_dir.join("node_modules").exists() {
        eprintln!("skipping WS relay e2e test: server/node_modules not installed");
        return;
    }

    // Pick a free TCP port for the Node.js WebSocket relay
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let ws_port = listener.local_addr().unwrap().port();
    drop(listener);

    let mut child = std::process::Command::new("node")
        .arg("index.js")
        .current_dir(&server_dir)
        .env("PORT", ws_port.to_string())
        .env("HOST", "127.0.0.1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn node server/index.js");

    // Wait briefly for Node.js WS server to bind
    let ws_addr = format!("127.0.0.1:{ws_port}");
    for _ in 0..30 {
        if std::net::TcpStream::connect(&ws_addr).is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    let tmp = std::env::temp_dir().join(format!("synkro-ws-relay-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let dir_a = tmp.join("a");
    let dir_b = tmp.join("b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();

    let (node_a, _ev_a, storage_a) = make_node("Node-A", &dir_a);
    let (node_b, ev_b, _) = make_node("Node-B", &dir_b);

    let _addr_a = node_a
        .start("127.0.0.1:0".parse().unwrap(), true)
        .await
        .unwrap();
    let addr_b = node_b
        .start("127.0.0.1:0".parse().unwrap(), true)
        .await
        .unwrap();

    let ws_url = format!("ws://127.0.0.1:{ws_port}");
    node_a.set_relay_endpoint(Some(&ws_url)).await.unwrap();
    node_b.set_relay_endpoint(Some(&ws_url)).await.unwrap();

    // Give both WebSocket clients a moment to connect & register
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;

    // 1. Pair strictly over the WebSocket relay by DeviceId
    let mut rx_b = ev_b.subscribe();
    let handle = node_a
        .pair_via_relay(node_b.device_id(), vec![Capability::DeviceRead])
        .await
        .unwrap();
    let (sess_id, code) = loop {
        if let Ok(NodeEvent::PairingRequested {
            session_id,
            short_code,
            ..
        }) = rx_b.recv().await
        {
            break (session_id, short_code);
        }
    };
    node_b.approve_pairing(&sess_id, &code, None).unwrap();
    let peer_b_id = handle.completion.await.unwrap().unwrap();
    assert_eq!(peer_b_id, *node_b.device_id());

    // 2. Connect & ping over the WebSocket relay
    node_a.connect_via_relay(node_b.device_id()).await.unwrap();
    assert!(node_a.is_peer_connected(node_b.device_id()).await);
    assert!(node_a.is_peer_connected_via_relay(node_b.device_id()).await);
    let rtt_ws = node_a.ping_peer(node_b.device_id()).await.unwrap();
    assert!(rtt_ws < 5000);

    // Ensure relay bridge 127.0.0.1:<port> was NOT persisted as last_addr
    let conn_rec = storage_a
        .get_connection_state(node_b.device_id())
        .unwrap()
        .unwrap();
    assert!(conn_rec.last_addr.is_none());

    // 3. Simulate returning to local network: upgrade from relay to direct LAN
    node_a
        .connect_trusted(node_b.device_id(), addr_b)
        .await
        .unwrap();
    assert!(node_a.is_peer_connected(node_b.device_id()).await);
    assert!(!node_a.is_peer_connected_via_relay(node_b.device_id()).await);
    let rtt_lan = node_a.ping_peer(node_b.device_id()).await.unwrap();
    assert!(rtt_lan < 5000);

    // 4. Network change handler runs cleanly
    node_a.on_network_changed().await;

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&tmp);
}
