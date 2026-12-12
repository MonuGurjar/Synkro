use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use synkro_core::{Capability, Platform, SynkroError, TrustStatus};
use synkro_events::{EventBus, NodeEvent};
use synkro_identity::DeviceIdentity;
use synkro_network::tls::build_quinn_client_config;
use synkro_network::{BackoffPolicy, NetworkNode};
use synkro_protocol::{build_envelope, v1};
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::Storage;

fn make_test_node(name: &str) -> (Arc<NetworkNode>, Arc<Storage>, EventBus) {
    let identity = Arc::new(DeviceIdentity::generate());
    let storage = Arc::new(Storage::open_in_memory().unwrap());
    storage
        .upsert_local_device(
            identity.device_id(),
            name,
            Platform::Linux,
            &identity.public_key_bytes(),
        )
        .unwrap();
    let security = Arc::new(SecurityManager::new(identity.clone(), storage.clone()));
    let pairing = Arc::new(PairingManager::new(name, Platform::Linux, security.clone()));
    let events = EventBus::default();
    let node = NetworkNode::new(
        name,
        Platform::Linux,
        identity,
        storage.clone(),
        security,
        pairing,
        events.clone(),
    );
    (node, storage, events)
}

#[tokio::test]
async fn two_node_pairing_heartbeat_reconnect_and_revocation() {
    let (node_a, storage_a, _events_a) = make_test_node("Node-A");
    let (node_b, storage_b, events_b) = make_test_node("Node-B");

    let mut rx_b = events_b.subscribe();
    let bind: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let addr_b = node_b.start(bind, true).await.expect("start node B");
    let _addr_a = node_a.start(bind, true).await.expect("start node A");

    // 1. Unpaired trusted connection must fail at mTLS handshake
    assert!(node_a
        .connect_trusted(node_b.device_id(), addr_b)
        .await
        .is_err());

    // 2. Explicit pairing with short-code verification
    let handle = node_a
        .pair_with_addr(addr_b, vec![Capability::DeviceRead])
        .await
        .expect("pair_with_addr");

    let (session_id, code_b) = loop {
        match tokio::time::timeout(Duration::from_secs(5), rx_b.recv())
            .await
            .expect("event timeout")
            .expect("event recv")
        {
            NodeEvent::PairingRequested {
                session_id,
                short_code,
                ..
            } => break (session_id, short_code),
            _ => continue,
        }
    };

    assert_eq!(handle.short_code, code_b);

    // Wrong short code must be rejected
    assert!(node_b.approve_pairing(&session_id, "000000", None).is_err());

    // Correct short code succeeds
    node_b
        .approve_pairing(&session_id, &code_b, Some(vec![Capability::DeviceRead]))
        .expect("approve pairing");

    let paired_b_id = tokio::time::timeout(Duration::from_secs(5), handle.completion)
        .await
        .expect("completion timeout")
        .expect("oneshot")
        .expect("pairing result");
    assert_eq!(&paired_b_id, node_b.device_id());

    // Both nodes persisted each other as Trusted
    assert_eq!(
        storage_a
            .get_trusted_device(node_b.device_id())
            .unwrap()
            .unwrap()
            .status,
        TrustStatus::Trusted
    );
    assert_eq!(
        storage_b
            .get_trusted_device(node_a.device_id())
            .unwrap()
            .unwrap()
            .status,
        TrustStatus::Trusted
    );

    // 3. Strict mTLS connection + Bidirectional Ping/Pong heartbeat
    node_a
        .connect_trusted(node_b.device_id(), addr_b)
        .await
        .expect("connect_trusted");
    assert!(node_a.is_peer_connected(node_b.device_id()).await);
    assert!(node_b.is_peer_connected(node_a.device_id()).await);

    let rtt_ab = node_a
        .ping_peer(node_b.device_id())
        .await
        .expect("ping_peer A->B");
    assert!(rtt_ab < 2000);

    let rtt_ba = node_b
        .ping_peer(node_a.device_id())
        .await
        .expect("ping_peer B->A");
    assert!(rtt_ba < 2000);

    // 4. Reconnect with bounded backoff
    let backoff = BackoffPolicy {
        initial_delay: Duration::from_millis(20),
        max_delay: Duration::from_millis(100),
        multiplier: 2.0,
        jitter_ratio: 0.1,
    };
    node_a
        .connect_with_backoff(node_b.device_id(), addr_b, 3, &backoff)
        .await
        .expect("reconnect");
    assert!(node_a.is_peer_connected(node_b.device_id()).await);

    // 5. Revocation disconnects both sides and blocks future mTLS handshakes
    assert!(node_b
        .revoke_peer(node_a.device_id(), "revoked in test")
        .await
        .expect("revoke"));

    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!node_a.is_peer_connected(node_b.device_id()).await);
    assert!(!node_b.is_peer_connected(node_a.device_id()).await);
    assert!(node_a
        .connect_trusted(node_b.device_id(), addr_b)
        .await
        .is_err());

    node_a.shutdown().await;
    node_b.shutdown().await;
}

#[tokio::test]
async fn unpaired_peer_cannot_ping_even_on_pairing_listener() {
    let identity_a = Arc::new(DeviceIdentity::generate());
    let storage_a = Arc::new(Storage::open_in_memory().unwrap());
    let security_a = Arc::new(SecurityManager::new(identity_a.clone(), storage_a));

    let (node_b, _storage_b, _events_b) = make_test_node("Node-B");
    let addr_b = node_b
        .start("127.0.0.1:0".parse().unwrap(), true)
        .await
        .unwrap();

    // Attacker A connects using pairing-mode TLS, then tries to send a Ping without pairing
    let client_cfg = build_quinn_client_config(&identity_a, security_a, None, true).unwrap();
    let ep = quinn::Endpoint::client("0.0.0.0:0".parse().unwrap()).unwrap();
    let conn = ep
        .connect_with(client_cfg, addr_b, "synkro.local")
        .unwrap()
        .await
        .unwrap();
    let (mut send, mut recv) = conn.open_bi().await.unwrap();

    let ping_env = build_envelope(
        identity_a.device_id(),
        Some(node_b.device_id()),
        None,
        v1::envelope::Payload::Ping(v1::Ping {
            sequence: 1,
            sent_at_ms: 1000,
        }),
    );
    synkro_network::framing::send_envelope(&mut send, &ping_env)
        .await
        .unwrap();
    let _ = send.finish();

    let resp = synkro_network::framing::recv_envelope(&mut recv)
        .await
        .unwrap();
    match resp.payload.unwrap() {
        v1::envelope::Payload::ErrorResponse(err) => {
            assert_eq!(err.code, v1::ErrorCode::Unauthorized as i32);
        }
        other => panic!("expected ErrorResponse(UNAUTHORIZED), got {other:?}"),
    }

    // Verify SecurityManager::authorize also returns Unauthorized
    assert!(matches!(
        node_b
            .security()
            .authorize(identity_a.device_id(), Capability::DeviceRead),
        Err(SynkroError::Unauthorized(_))
    ));

    node_b.shutdown().await;
}
