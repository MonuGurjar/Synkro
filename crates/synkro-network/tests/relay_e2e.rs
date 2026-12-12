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
