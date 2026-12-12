use std::sync::Arc;
use std::time::Duration;
use synkro_automation::SynkroServices;
use synkro_control::RemoteActionExecutor;
use synkro_core::{Capability, Platform};
use synkro_events::{EventBus, NodeEvent};
use synkro_identity::DeviceIdentity;
use synkro_network::NetworkNode;
use synkro_security::{PairingManager, SecurityManager};
use synkro_storage::Storage;
use uuid::Uuid;

struct MockExecutor;
impl RemoteActionExecutor for MockExecutor {
    fn execute(&self, action_type: &str, target_arg: &str) -> synkro_core::Result<String> {
        Ok(format!("mock executed {action_type}({target_arg})"))
    }
}

async fn setup_node(
    name: &str,
    dl_dir: std::path::PathBuf,
) -> (
    Arc<NetworkNode>,
    Arc<SynkroServices>,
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
        security.clone(),
        pairing,
        events.clone(),
    );
    let services = SynkroServices::new(
        identity.device_id().clone(),
        Platform::current(),
        dl_dir,
        storage.clone(),
        security,
        events.clone(),
        node.clone(),
    );
    services.control.set_executor(Arc::new(MockExecutor));
    node.set_inbound_handler(services.clone()).await;
    let addr = node
        .start("127.0.0.1:0".parse().unwrap(), true)
        .await
        .unwrap();
    (node, services, storage, events, addr)
}

#[tokio::test]
async fn end_to_end_autoconnect_files_sync_control_and_flow() {
    let base = std::env::temp_dir().join(format!("synkro_e2e_{}", Uuid::new_v4()));
    let dl_a = base.join("dl_a");
    let dl_b = base.join("dl_b");
    std::fs::create_dir_all(&dl_a).unwrap();
    std::fs::create_dir_all(&dl_b).unwrap();

    let (node_a, svc_a, stor_a, _ev_a, _addr_a) = setup_node("Node-A", dl_a.clone()).await;
    let (node_b, svc_b, stor_b, ev_b, addr_b) = setup_node("Node-B", dl_b.clone()).await;

    let mut rx_b = ev_b.subscribe();
    let handle = node_a
        .pair_with_addr(
            addr_b,
            vec![
                Capability::DeviceRead,
                Capability::FilesSend,
                Capability::FilesReceive,
                Capability::AppsLaunch,
            ],
        )
        .await
        .unwrap();

    // Wait for B to receive PairingRequested
    let (session_id, code_b) = loop {
        match tokio::time::timeout(Duration::from_secs(5), rx_b.recv())
            .await
            .unwrap()
            .unwrap()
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

    node_b
        .approve_pairing(
            &session_id,
            &code_b,
            Some(vec![
                Capability::DeviceRead,
                Capability::FilesSend,
                Capability::AppsLaunch,
            ]),
        )
        .unwrap();
    let paired_b = tokio::time::timeout(Duration::from_secs(5), handle.completion)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(&paired_b, node_b.device_id());

    // Wait briefly for automatic connect_trusted after pairing!
    for _ in 0..30 {
        if node_a.is_peer_connected(node_b.device_id()).await
            && node_b.is_peer_connected(node_a.device_id()).await
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        node_a.is_peer_connected(node_b.device_id()).await,
        "initiator should auto-connect after pairing"
    );
    assert!(
        node_b.is_peer_connected(node_a.device_id()).await,
        "responder should see initiator online after pairing"
    );

    // 2. Chunked file transfer (> 64 KiB) + SHA-256 verification
    let src_file = base.join("payload.bin");
    let data = vec![0x5Au8; 140_000];
    std::fs::write(&src_file, &data).unwrap();

    let tid = svc_a
        .files
        .send_file(node_b.device_id(), &src_file)
        .await
        .unwrap();

    // Wait for FileOfferReceived on B
    loop {
        match tokio::time::timeout(Duration::from_secs(5), rx_b.recv())
            .await
            .unwrap()
            .unwrap()
        {
            NodeEvent::FileOfferReceived { transfer_id, .. } if transfer_id == tid => break,
            _ => continue,
        }
    }

    let dest_path = svc_b.files.accept_transfer(&tid, None).await.unwrap();

    // Wait for FileTransferCompleted on B
    loop {
        match tokio::time::timeout(Duration::from_secs(5), rx_b.recv())
            .await
            .unwrap()
            .unwrap()
        {
            NodeEvent::FileTransferCompleted {
                transfer_id, ok, ..
            } if transfer_id == tid => {
                assert!(ok);
                break;
            }
            _ => continue,
        }
    }
    assert_eq!(std::fs::read(&dest_path).unwrap(), data);

    // 3. Clipboard sync opt-in
    stor_a
        .set_device_policy(node_b.device_id(), Some(true), Some(true))
        .unwrap();
    stor_b
        .set_device_policy(node_a.device_id(), Some(true), Some(true))
        .unwrap();
    svc_a.sync.push_clipboard("hello synkro").await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let clip_b = stor_b.list_clipboard_events(10).unwrap();
    assert_eq!(clip_b.len(), 1);
    assert_eq!(clip_b[0].text, "hello synkro");

    // 4. Remote action with capability check
    let (ok, msg) = svc_a
        .control
        .send_remote_action(node_b.device_id(), "apps.launch", "browser")
        .await
        .unwrap();
    assert!(ok);
    assert!(msg.contains("apps.launch(browser)"));

    // 5. Workflow creation & execution
    let wf_json = serde_json::json!({
        "schema_version": 1,
        "id": "e2e-wf",
        "name": "E2E Flow",
        "enabled": true,
        "nodes": [
            {"id": "t1", "kind": "trigger", "node_type": "manual", "label": "Manual", "config": {}},
            {"id": "c1", "kind": "condition", "node_type": "peer_online", "label": "Peer Online", "target_device_id": node_b.device_id().as_str(), "config": {}},
            {"id": "a1", "kind": "action", "node_type": "log.audit", "label": "Audit", "config": {"message": "e2e flow ok"}}
        ],
        "edges": [
            {"from": "t1", "to": "c1"},
            {"from": "c1", "to": "a1"}
        ]
    })
    .to_string();
    svc_a.automation.save_workflow_json(&wf_json).unwrap();
    let run = svc_a.automation.trigger_manual("e2e-wf").await.unwrap();
    assert_eq!(run.status, "completed");

    let _ = std::fs::remove_dir_all(&base);
}
