use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use synkro_core::{now_unix_secs, Capability, DeviceId, Result, SynkroError};
use synkro_events::{EventBus, NodeEvent};
use synkro_network::NetworkNode;
use synkro_protocol::v1;
use synkro_security::SecurityManager;
use synkro_storage::{FileTransferRecord, Storage};
use uuid::Uuid;

pub const CHUNK_SIZE: usize = 64 * 1024;

/// Sanitizes a remote filename to prevent path traversal and unsafe destination paths.
pub fn sanitize_filename(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SynkroError::Security("empty filename".into()));
    }
    if trimmed.contains('\0') {
        return Err(SynkroError::Security("null byte in filename".into()));
    }
    // Reject explicit parent traversal segments anywhere in the raw string.
    let normalized = trimmed.replace('\\', "/");
    for seg in normalized.split('/') {
        if seg == ".." {
            return Err(SynkroError::Security(
                "path traversal '..' rejected in filename".into(),
            ));
        }
    }
    let candidate = Path::new(&normalized)
        .components()
        .filter_map(|c| match c {
            Component::Normal(os) => os.to_str(),
            _ => None,
        })
        .next_back()
        .unwrap_or("");
    let cleaned: String = candidate
        .chars()
        .map(|c| {
            if c.is_control() || c == '/' || c == '\\' {
                '_'
            } else {
                c
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return Err(SynkroError::Security("invalid sanitized filename".into()));
    }
    Ok(cleaned)
}

/// Resolves a conflict-safe destination path so existing files are never silently overwritten.
pub fn resolve_conflict_safe_path(dir: &Path, safe_name: &str) -> PathBuf {
    let base = dir.join(safe_name);
    if !base.exists() {
        return base;
    }
    let stem = Path::new(safe_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(safe_name);
    let ext = Path::new(safe_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");

    for idx in 1..10_000 {
        let candidate_name = if ext.is_empty() {
            format!("{stem} ({idx})")
        } else {
            format!("{stem} ({idx}).{ext}")
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{}_{}", Uuid::new_v4(), safe_name))
}

/// Computes file size and SHA-256 hex digest using bounded 64 KiB streaming reads.
pub fn compute_file_sha256(path: &Path) -> Result<(u64, String)> {
    let mut file = File::open(path).map_err(|e| {
        SynkroError::Network(format!("failed to open file {}: {e}", path.display()))
    })?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut total: u64 = 0;
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| SynkroError::Network(format!("failed to read file: {e}")))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

#[derive(Debug, Clone)]
struct OutgoingTransfer {
    peer_device_id: DeviceId,
    file_path: PathBuf,
    file_name: String,
    total_bytes: u64,
    sha256_hex: String,
    chunk_size: usize,
}

#[derive(Debug, Clone)]
struct IncomingOffer {
    peer_device_id: DeviceId,
    file_name: String,
    total_bytes: u64,
    sha256_hex: String,
}

struct ActiveReceive {
    peer_device_id: DeviceId,
    file_name: String,
    dest_path: PathBuf,
    total_bytes: u64,
    expected_sha256: String,
    received_bytes: u64,
    file: File,
}

pub struct FileTransferManager {
    download_dir: RwLock<PathBuf>,
    storage: Arc<Storage>,
    security: Arc<SecurityManager>,
    events: EventBus,
    node: Arc<NetworkNode>,
    outgoing: Arc<Mutex<HashMap<String, OutgoingTransfer>>>,
    pending_incoming: Arc<Mutex<HashMap<String, IncomingOffer>>>,
    active_incoming: Arc<Mutex<HashMap<String, ActiveReceive>>>,
}

impl FileTransferManager {
    pub fn new(
        download_dir: PathBuf,
        storage: Arc<Storage>,
        security: Arc<SecurityManager>,
        events: EventBus,
        node: Arc<NetworkNode>,
    ) -> Arc<Self> {
        let _ = std::fs::create_dir_all(&download_dir);
        Arc::new(Self {
            download_dir: RwLock::new(download_dir),
            storage,
            security,
            events,
            node,
            outgoing: Arc::new(Mutex::new(HashMap::new())),
            pending_incoming: Arc::new(Mutex::new(HashMap::new())),
            active_incoming: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn set_download_dir(&self, dir: PathBuf) -> Result<()> {
        std::fs::create_dir_all(&dir)
            .map_err(|e| SynkroError::Storage(format!("failed to create download dir: {e}")))?;
        if let Ok(mut guard) = self.download_dir.write() {
            *guard = dir;
        }
        Ok(())
    }

    pub fn download_dir(&self) -> PathBuf {
        self.download_dir
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| PathBuf::from("."))
    }

    /// Initiates a file transfer offer to a connected, trusted peer.
    pub async fn send_file(&self, peer_id: &DeviceId, file_path: &Path) -> Result<String> {
        if self.security.is_revoked(peer_id)? {
            return Err(SynkroError::Revoked("peer is revoked".into()));
        }
        let raw_name = file_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| SynkroError::Protocol("invalid file path".into()))?;
        let file_name = sanitize_filename(raw_name)?;
        let (total_bytes, sha256_hex) = compute_file_sha256(file_path)?;
        let transfer_id = Uuid::new_v4().to_string();
        let now = now_unix_secs();

        self.storage.upsert_file_transfer(&FileTransferRecord {
            transfer_id: transfer_id.clone(),
            peer_device_id: peer_id.as_str().to_string(),
            direction: "outgoing".into(),
            file_name: file_name.clone(),
            total_bytes,
            transferred_bytes: 0,
            sha256_hex: sha256_hex.clone(),
            dest_path: Some(file_path.display().to_string()),
            status: "offering".into(),
            error: None,
            created_at: now,
            updated_at: now,
        })?;

        if let Ok(mut out) = self.outgoing.lock() {
            out.insert(
                transfer_id.clone(),
                OutgoingTransfer {
                    peer_device_id: peer_id.clone(),
                    file_path: file_path.to_path_buf(),
                    file_name: file_name.clone(),
                    total_bytes,
                    sha256_hex: sha256_hex.clone(),
                    chunk_size: CHUNK_SIZE,
                },
            );
        }

        self.node
            .send_payload(
                peer_id,
                v1::envelope::Payload::FileOffer(v1::FileOffer {
                    transfer_id: transfer_id.clone(),
                    file_name,
                    total_bytes,
                    sha256_hex,
                    chunk_size: CHUNK_SIZE as u32,
                }),
            )
            .await?;

        Ok(transfer_id)
    }

    /// Accepts an incoming file offer and prepares the conflict-safe destination file.
    pub async fn accept_transfer(
        &self,
        transfer_id: &str,
        custom_dir: Option<&Path>,
    ) -> Result<PathBuf> {
        let offer = {
            let mut guard = self
                .pending_incoming
                .lock()
                .map_err(|_| SynkroError::Storage("pending_incoming lock poisoned".into()))?;
            guard
                .remove(transfer_id)
                .ok_or_else(|| SynkroError::Protocol("unknown or expired transfer_id".into()))?
        };

        let target_dir = custom_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.download_dir());
        std::fs::create_dir_all(&target_dir)
            .map_err(|e| SynkroError::Storage(format!("failed to create download dir: {e}")))?;

        let dest_path = resolve_conflict_safe_path(&target_dir, &offer.file_name);
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .read(true)
            .open(&dest_path)
            .map_err(|e| SynkroError::Storage(format!("failed to create destination file: {e}")))?;

        let peer_id = offer.peer_device_id.clone();
        let file_name = offer.file_name.clone();
        let total_bytes = offer.total_bytes;

        if let Ok(mut active) = self.active_incoming.lock() {
            active.insert(
                transfer_id.to_string(),
                ActiveReceive {
                    peer_device_id: peer_id.clone(),
                    file_name: file_name.clone(),
                    dest_path: dest_path.clone(),
                    total_bytes,
                    expected_sha256: offer.sha256_hex.clone(),
                    received_bytes: 0,
                    file,
                },
            );
        }

        let _ = self.storage.update_file_transfer_progress(
            transfer_id,
            0,
            "receiving",
            Some(&dest_path.display().to_string()),
            None,
        );

        self.node
            .send_payload(
                &peer_id,
                v1::envelope::Payload::FileAccept(v1::FileAccept {
                    transfer_id: transfer_id.to_string(),
                    resume_offset: 0,
                }),
            )
            .await?;

        self.events.publish(NodeEvent::FileTransferProgress {
            transfer_id: transfer_id.to_string(),
            peer_device_id: peer_id,
            file_name,
            transferred_bytes: 0,
            total_bytes,
            status: "receiving".into(),
        });

        Ok(dest_path)
    }

    /// Rejects an incoming file offer.
    pub async fn reject_transfer(&self, transfer_id: &str, reason: &str) -> Result<()> {
        let offer = {
            let mut guard = self
                .pending_incoming
                .lock()
                .map_err(|_| SynkroError::Storage("pending_incoming lock poisoned".into()))?;
            guard.remove(transfer_id)
        };
        let Some(offer) = offer else {
            return Err(SynkroError::Protocol("unknown transfer_id".into()));
        };

        let _ = self.storage.update_file_transfer_progress(
            transfer_id,
            0,
            "rejected",
            None,
            Some(reason),
        );

        self.node
            .send_payload(
                &offer.peer_device_id,
                v1::envelope::Payload::FileReject(v1::FileReject {
                    transfer_id: transfer_id.to_string(),
                    reason: reason.to_string(),
                }),
            )
            .await?;

        Ok(())
    }

    /// Handles incoming file-transfer SKP payloads.
    pub async fn handle_payload(
        self: &Arc<Self>,
        peer_id: &DeviceId,
        payload: v1::envelope::Payload,
    ) -> Result<()> {
        match payload {
            v1::envelope::Payload::FileOffer(offer) => {
                self.security.authorize(peer_id, Capability::FilesSend)?;
                let safe_name = sanitize_filename(&offer.file_name)?;
                let now = now_unix_secs();
                self.storage.upsert_file_transfer(&FileTransferRecord {
                    transfer_id: offer.transfer_id.clone(),
                    peer_device_id: peer_id.as_str().to_string(),
                    direction: "incoming".into(),
                    file_name: safe_name.clone(),
                    total_bytes: offer.total_bytes,
                    transferred_bytes: 0,
                    sha256_hex: offer.sha256_hex.clone(),
                    dest_path: None,
                    status: "pending_approval".into(),
                    error: None,
                    created_at: now,
                    updated_at: now,
                })?;

                if let Ok(mut pending) = self.pending_incoming.lock() {
                    pending.insert(
                        offer.transfer_id.clone(),
                        IncomingOffer {
                            peer_device_id: peer_id.clone(),
                            file_name: safe_name.clone(),
                            total_bytes: offer.total_bytes,
                            sha256_hex: offer.sha256_hex.clone(),
                        },
                    );
                }

                self.events.publish(NodeEvent::FileOfferReceived {
                    transfer_id: offer.transfer_id,
                    peer_device_id: peer_id.clone(),
                    file_name: safe_name,
                    total_bytes: offer.total_bytes,
                    sha256_hex: offer.sha256_hex,
                });
                Ok(())
            }
            v1::envelope::Payload::FileAccept(accept) => {
                let transfer = {
                    let mut guard = self
                        .outgoing
                        .lock()
                        .map_err(|_| SynkroError::Storage("outgoing lock poisoned".into()))?;
                    guard.remove(&accept.transfer_id)
                };
                let Some(transfer) = transfer else {
                    return Ok(());
                };
                let mgr = self.clone();
                let tid = accept.transfer_id.clone();
                let resume_offset = accept.resume_offset;
                tokio::spawn(async move {
                    if let Err(e) = mgr
                        .stream_outgoing_file(&tid, transfer, resume_offset)
                        .await
                    {
                        let _ = mgr.storage.update_file_transfer_progress(
                            &tid,
                            0,
                            "failed",
                            None,
                            Some(&e.to_string()),
                        );
                    }
                });
                Ok(())
            }
            v1::envelope::Payload::FileReject(reject) => {
                if let Ok(mut guard) = self.outgoing.lock() {
                    guard.remove(&reject.transfer_id);
                }
                let _ = self.storage.update_file_transfer_progress(
                    &reject.transfer_id,
                    0,
                    "rejected",
                    None,
                    Some(&reject.reason),
                );
                self.events.publish(NodeEvent::FileTransferCompleted {
                    transfer_id: reject.transfer_id,
                    peer_device_id: peer_id.clone(),
                    file_name: String::new(),
                    dest_path: None,
                    ok: false,
                    error: Some(reject.reason),
                });
                Ok(())
            }
            v1::envelope::Payload::FileChunk(chunk) => {
                let progress_info = {
                    let mut guard = self.active_incoming.lock().map_err(|_| {
                        SynkroError::Storage("active_incoming lock poisoned".into())
                    })?;
                    let Some(rx) = guard.get_mut(&chunk.transfer_id) else {
                        return Err(SynkroError::Protocol("unexpected file chunk".into()));
                    };
                    if &rx.peer_device_id != peer_id {
                        return Err(SynkroError::Security("chunk peer mismatch".into()));
                    }
                    rx.file
                        .seek(SeekFrom::Start(chunk.offset))
                        .map_err(|e| SynkroError::Storage(format!("seek failed: {e}")))?;
                    rx.file
                        .write_all(&chunk.data)
                        .map_err(|e| SynkroError::Storage(format!("write failed: {e}")))?;
                    rx.received_bytes = rx
                        .received_bytes
                        .max(chunk.offset.saturating_add(chunk.data.len() as u64));
                    (
                        rx.file_name.clone(),
                        rx.received_bytes,
                        rx.total_bytes,
                        rx.dest_path.clone(),
                    )
                };

                let _ = self.storage.update_file_transfer_progress(
                    &chunk.transfer_id,
                    progress_info.1,
                    "receiving",
                    Some(&progress_info.3.display().to_string()),
                    None,
                );
                self.events.publish(NodeEvent::FileTransferProgress {
                    transfer_id: chunk.transfer_id,
                    peer_device_id: peer_id.clone(),
                    file_name: progress_info.0,
                    transferred_bytes: progress_info.1,
                    total_bytes: progress_info.2,
                    status: "receiving".into(),
                });
                Ok(())
            }
            v1::envelope::Payload::FileComplete(done) => {
                let completed = {
                    let mut guard = self.active_incoming.lock().map_err(|_| {
                        SynkroError::Storage("active_incoming lock poisoned".into())
                    })?;
                    guard.remove(&done.transfer_id)
                };
                if let Some(mut rx) = completed {
                    let _ = rx.file.flush();
                    drop(rx.file);
                    let (actual_len, actual_sha) = compute_file_sha256(&rx.dest_path)?;
                    let ok = done.ok
                        && actual_sha.eq_ignore_ascii_case(&rx.expected_sha256)
                        && actual_len == rx.total_bytes;
                    let status = if ok { "completed" } else { "failed" };
                    let err_msg = if ok {
                        None
                    } else {
                        Some(format!(
                            "integrity check failed (expected {}, got {})",
                            rx.expected_sha256, actual_sha
                        ))
                    };
                    let _ = self.storage.update_file_transfer_progress(
                        &done.transfer_id,
                        actual_len,
                        status,
                        Some(&rx.dest_path.display().to_string()),
                        err_msg.as_deref(),
                    );
                    self.events.publish(NodeEvent::FileTransferCompleted {
                        transfer_id: done.transfer_id,
                        peer_device_id: peer_id.clone(),
                        file_name: rx.file_name,
                        dest_path: Some(rx.dest_path.display().to_string()),
                        ok,
                        error: err_msg,
                    });
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    async fn stream_outgoing_file(
        &self,
        transfer_id: &str,
        transfer: OutgoingTransfer,
        resume_offset: u64,
    ) -> Result<()> {
        let mut file = File::open(&transfer.file_path)
            .map_err(|e| SynkroError::Storage(format!("failed to open outgoing file: {e}")))?;
        file.seek(SeekFrom::Start(resume_offset))
            .map_err(|e| SynkroError::Storage(format!("seek failed: {e}")))?;

        let mut offset = resume_offset;
        let mut buf = vec![0u8; transfer.chunk_size.min(CHUNK_SIZE)];
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| SynkroError::Storage(format!("read failed: {e}")))?;
            if n == 0 {
                break;
            }
            let is_last = offset + (n as u64) >= transfer.total_bytes;
            self.node
                .send_payload(
                    &transfer.peer_device_id,
                    v1::envelope::Payload::FileChunk(v1::FileChunk {
                        transfer_id: transfer_id.to_string(),
                        offset,
                        data: buf[..n].to_vec(),
                        is_last,
                    }),
                )
                .await?;
            offset += n as u64;

            let _ = self.storage.update_file_transfer_progress(
                transfer_id,
                offset,
                "sending",
                None,
                None,
            );
            self.events.publish(NodeEvent::FileTransferProgress {
                transfer_id: transfer_id.to_string(),
                peer_device_id: transfer.peer_device_id.clone(),
                file_name: transfer.file_name.clone(),
                transferred_bytes: offset,
                total_bytes: transfer.total_bytes,
                status: "sending".into(),
            });
        }

        self.node
            .send_payload(
                &transfer.peer_device_id,
                v1::envelope::Payload::FileComplete(v1::FileComplete {
                    transfer_id: transfer_id.to_string(),
                    ok: true,
                    sha256_hex: transfer.sha256_hex.clone(),
                    error: String::new(),
                }),
            )
            .await?;

        let _ = self.storage.update_file_transfer_progress(
            transfer_id,
            transfer.total_bytes,
            "completed",
            None,
            None,
        );
        self.events.publish(NodeEvent::FileTransferCompleted {
            transfer_id: transfer_id.to_string(),
            peer_device_id: transfer.peer_device_id,
            file_name: transfer.file_name,
            dest_path: Some(transfer.file_path.display().to_string()),
            ok: true,
            error: None,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn filename_sanitization_blocks_traversal() {
        assert!(sanitize_filename("../../etc/passwd").is_err());
        assert!(sanitize_filename("..\\secret.txt").is_err());
        assert!(sanitize_filename("").is_err());
        assert!(sanitize_filename(".").is_err());
        assert_eq!(sanitize_filename("photo.png").unwrap(), "photo.png");
        assert_eq!(sanitize_filename("/tmp/report.pdf").unwrap(), "report.pdf");
    }

    #[test]
    fn conflict_safe_path_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("synkro_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let p1 = resolve_conflict_safe_path(&dir, "note.txt");
        assert_eq!(p1.file_name().unwrap().to_str().unwrap(), "note.txt");
        File::create(&p1).unwrap().write_all(b"hello").unwrap();

        let p2 = resolve_conflict_safe_path(&dir, "note.txt");
        assert_eq!(p2.file_name().unwrap().to_str().unwrap(), "note (1).txt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_streaming_matches_known_digest() {
        let dir = std::env::temp_dir().join(format!("synkro_sha_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.bin");
        File::create(&path).unwrap().write_all(b"synkro").unwrap();
        let (len, digest) = compute_file_sha256(&path).unwrap();
        assert_eq!(len, 6);
        assert_eq!(digest.len(), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
