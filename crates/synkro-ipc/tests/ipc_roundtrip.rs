use std::sync::Arc;
use std::time::Duration;
use synkro_core::{Capability, Platform};
use synkro_discovery::DiscoveryService;
use synkro_events::{EventBus, NodeEvent};
use synkro_identity::DeviceIdentity;
use synkro_ipc::{
    AuditEventDto, IpcClient, IpcError, IpcServer, NodeInfoDto, PairInitiatedDto, TrustedPeerDto,
};
use synkro_network::NetworkNode;
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::Storage;

fn temp_sock(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("synkro-ipc-test-{name}-{}.sock", rand_id()))
}

fn rand_id() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
        ^ (std::process::id() as u64)
}

async fn spawn_test_node(
    name: &str,
) -> (
    Arc<NetworkNode>,
    Arc<DiscoveryService>,
    Arc<Storage>,
    EventBus,
    std::net::SocketAddr,
) {
    let identity = Arc::new(DeviceIdentity::generate());
    let storage = Arc::new(Storage::open_in_memory().unwrap());
    storage
        .upsert_local_device(
            identity.device_id(),
            name,
            Platform::current(),
            &identity.public_key_bytes(),
        )
        .unwrap();
    let security = Arc::new(SecurityManager::new(identity.clone(), storage.clone()));
    let pairing = Arc::new(PairingManager::new(
        name,
        Platform::current(),
        security.clone(),
    ));
    let events = EventBus::default();
    let node = NetworkNode::new(
        name,
        Platform::current(),
        identity.clone(),
        storage.clone(),
        security,
        pairing,
        events.clone(),
    );
    let addr = node
        .start("127.0.0.1:0".parse().unwrap(), true)
        .await
        .unwrap();
    let discovery =
        Arc::new(DiscoveryService::new(identity.device_id().clone(), events.clone()).unwrap());
    (node, discovery, storage, events, addr)
}

#[tokio::test]
async fn ipc_node_info_events_and_two_node_pairing_flow() {
    let (node_a, disc_a, stor_a, ev_a, _addr_a) = spawn_test_node("IPC-Node-A").await;
    let (node_b, disc_b, stor_b, ev_b, addr_b) = spawn_test_node("IPC-Node-B").await;

    let sock_a = temp_sock("a");
    let sock_b = temp_sock("b");

    let srv_a = Arc::new(IpcServer::new(
        &sock_a,
        node_a.clone(),
        disc_a.clone(),
        stor_a.clone(),
        ev_a.clone(),
    ));
    let srv_b = Arc::new(IpcServer::new(
        &sock_b,
        node_b.clone(),
        disc_b.clone(),
        stor_b.clone(),
        ev_b.clone(),
    ));

    let h_a = srv_a.start().unwrap();
    let h_b = srv_b.start().unwrap();

    let mut client_a = IpcClient::connect(&sock_a).await.unwrap();
    let mut client_b = IpcClient::connect(&sock_b).await.unwrap();
    let mut events_b = IpcClient::connect(&sock_b).await.unwrap();
    events_b.subscribe().await.unwrap();

    // 1. node_info
    let info_a: NodeInfoDto = client_a
        .call("node_info", serde_json::json!({}))
        .await
        .unwrap();
    assert_eq!(info_a.display_name, "IPC-Node-A");
    assert_eq!(info_a.device_id, node_a.device_id().as_str());

    // 2. Unknown method returns Rpc error
    let err = client_a
        .call::<serde_json::Value>("no_such_method", serde_json::json!({}))
        .await
        .unwrap_err();
    assert!(matches!(err, IpcError::Rpc { code: -32601, .. }));

    // 3. Initiate pairing from A -> B
    let pair_init: PairInitiatedDto = client_a
        .call(
            "pair_with_addr",
            serde_json::json!({ "addr": addr_b.to_string() }),
        )
        .await
        .unwrap();

    // Wait for PairingRequested on B's event stream
    let req_ev = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(ev) = events_b.next_event().await.unwrap() {
                if ev.event == "PairingRequested" {
                    return ev;
                }
            }
        }
    })
    .await
    .expect("PairingRequested event");

    let session_id = req_ev.data["session_id"].as_str().unwrap().to_string();
    let short_code = req_ev.data["short_code"].as_str().unwrap().to_string();
    assert_eq!(session_id, pair_init.session_id);
    assert_eq!(short_code, pair_init.short_code);

    // 4. Approve pairing on B
    let _: serde_json::Value = client_b
        .call(
            "approve_pairing",
            serde_json::json!({
                "session_id": session_id,
                "short_code": short_code,
            }),
        )
        .await
        .unwrap();

    // Wait for PairingCompleted on B
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(ev) = events_b.next_event().await.unwrap() {
                if ev.event == "PairingCompleted" {
                    break;
                }
            }
        }
    })
    .await
    .expect("PairingCompleted event");

    // 5. Connect trusted from A -> B and ping
    let _: serde_json::Value = client_a
        .call(
            "connect_trusted",
            serde_json::json!({
                "device_id": node_b.device_id().as_str(),
                "addr": addr_b.to_string(),
            }),
        )
        .await
        .unwrap();

    let ping_res: serde_json::Value = client_a
        .call(
            "ping_peer",
            serde_json::json!({ "device_id": node_b.device_id().as_str() }),
        )
        .await
        .unwrap();
    assert!(ping_res["rtt_ms"].as_u64().is_some());

    // 6. Verify trusted_peers shows online=true and set_capability works
    let _: serde_json::Value = client_a
        .call(
            "set_capability",
            serde_json::json!({
                "device_id": node_b.device_id().as_str(),
                "capability": Capability::FilesSend.as_str(),
                "granted": true,
            }),
        )
        .await
        .unwrap();

    let trusted: Vec<TrustedPeerDto> = client_a
        .call("trusted_peers", serde_json::json!({}))
        .await
        .unwrap();
    assert_eq!(trusted.len(), 1);
    assert!(trusted[0].online);
    assert!(trusted[0]
        .capabilities
        .contains(&Capability::FilesSend.as_str().to_string()));

    // 7. Revoke peer
    let revoke_res: serde_json::Value = client_a
        .call(
            "revoke_peer",
            serde_json::json!({
                "device_id": node_b.device_id().as_str(),
                "reason": "test revocation",
            }),
        )
        .await
        .unwrap();
    assert_eq!(revoke_res["revoked"], serde_json::json!(true));

    // 8. Audit events recorded
    let audits: Vec<AuditEventDto> = client_a
        .call("audit_events", serde_json::json!({ "limit": 10 }))
        .await
        .unwrap();
    assert!(!audits.is_empty());

    // 9. Synthetic diagnostic event check
    ev_b.publish(NodeEvent::Diagnostic {
        level: "info".into(),
        message: "ping".into(),
    });

    h_a.abort();
    h_b.abort();
    node_a.shutdown().await;
    node_b.shutdown().await;
    disc_a.shutdown();
    disc_b.shutdown();
    let _ = std::fs::remove_file(&sock_a);
    let _ = std::fs::remove_file(&sock_b);
}
