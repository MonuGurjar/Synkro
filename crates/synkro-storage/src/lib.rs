use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::str::FromStr;
use std::sync::Mutex;
use synkro_core::{
    now_unix_secs, Capability, ConnectionState, DeviceId, Platform, Result, SynkroError,
    TrustStatus,
};

#[derive(Debug, Clone)]
pub struct LocalDeviceRecord {
    pub device_id: DeviceId,
    pub display_name: String,
    pub platform: Platform,
    pub public_key: [u8; 32],
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct TrustedDeviceRecord {
    pub device_id: DeviceId,
    pub display_name: String,
    pub platform: Platform,
    pub public_key: [u8; 32],
    pub status: TrustStatus,
    pub paired_at: u64,
    pub last_seen_at: Option<u64>,
    pub revoked_at: Option<u64>,
    pub remote_endpoint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DeviceConnectionRecord {
    pub device_id: DeviceId,
    pub last_addr: Option<String>,
    pub state: ConnectionState,
    pub last_connected_at: Option<u64>,
    pub last_disconnected_at: Option<u64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AuditEventRecord {
    pub id: i64,
    pub event_type: String,
    pub peer_device_id: Option<String>,
    pub details: String,
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct FileTransferRecord {
    pub transfer_id: String,
    pub peer_device_id: String,
    pub direction: String,
    pub file_name: String,
    pub total_bytes: u64,
    pub transferred_bytes: u64,
    pub sha256_hex: String,
    pub dest_path: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct ClipboardEventRecord {
    pub id: i64,
    pub origin_device_id: String,
    pub update_id: String,
    pub text: String,
    pub direction: String,
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct NotificationEventRecord {
    pub id: i64,
    pub peer_device_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct DevicePolicyRecord {
    pub device_id: String,
    pub clipboard_sync_enabled: bool,
    pub notification_sync_enabled: bool,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct WorkflowDefinitionRecord {
    pub id: String,
    pub name: String,
    pub schema_version: u32,
    pub enabled: bool,
    pub definition_json: String,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct WorkflowRunRecord {
    pub run_id: String,
    pub workflow_id: String,
    pub trigger_type: String,
    pub status: String,
    pub started_at: u64,
    pub finished_at: Option<u64>,
    pub log_json: String,
    pub error: Option<String>,
}

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_schema",
        sql: r#"
        CREATE TABLE IF NOT EXISTS local_device (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            device_id TEXT NOT NULL,
            display_name TEXT NOT NULL,
            platform TEXT NOT NULL,
            public_key BLOB NOT NULL,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS trusted_devices (
            device_id TEXT PRIMARY KEY,
            display_name TEXT NOT NULL,
            platform TEXT NOT NULL,
            public_key BLOB NOT NULL,
            status TEXT NOT NULL,
            paired_at INTEGER NOT NULL,
            last_seen_at INTEGER,
            revoked_at INTEGER
        );

        CREATE TABLE IF NOT EXISTS device_capabilities (
            device_id TEXT NOT NULL,
            capability TEXT NOT NULL,
            granted INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (device_id, capability),
            FOREIGN KEY (device_id) REFERENCES trusted_devices(device_id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS device_connections (
            device_id TEXT PRIMARY KEY,
            last_addr TEXT,
            state TEXT NOT NULL,
            last_connected_at INTEGER,
            last_disconnected_at INTEGER,
            last_error TEXT,
            FOREIGN KEY (device_id) REFERENCES trusted_devices(device_id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS audit_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            event_type TEXT NOT NULL,
            peer_device_id TEXT,
            details TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
    "#,
    },
    Migration {
        version: 2,
        name: "sync_files_control_workflows",
        sql: r#"
        CREATE TABLE IF NOT EXISTS file_transfers (
            transfer_id TEXT PRIMARY KEY,
            peer_device_id TEXT NOT NULL,
            direction TEXT NOT NULL,
            file_name TEXT NOT NULL,
            total_bytes INTEGER NOT NULL,
            transferred_bytes INTEGER NOT NULL,
            sha256_hex TEXT NOT NULL,
            dest_path TEXT,
            status TEXT NOT NULL,
            error TEXT,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS clipboard_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            origin_device_id TEXT NOT NULL,
            update_id TEXT NOT NULL UNIQUE,
            text TEXT NOT NULL,
            direction TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS notification_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            peer_device_id TEXT NOT NULL,
            app_name TEXT NOT NULL,
            title TEXT NOT NULL,
            body TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS device_policies (
            device_id TEXT PRIMARY KEY,
            clipboard_sync_enabled INTEGER NOT NULL DEFAULT 0,
            notification_sync_enabled INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL,
            FOREIGN KEY (device_id) REFERENCES trusted_devices(device_id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS workflow_definitions (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            schema_version INTEGER NOT NULL,
            enabled INTEGER NOT NULL,
            definition_json TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS workflow_runs (
            run_id TEXT PRIMARY KEY,
            workflow_id TEXT NOT NULL,
            trigger_type TEXT NOT NULL,
            status TEXT NOT NULL,
            started_at INTEGER NOT NULL,
            finished_at INTEGER,
            log_json TEXT NOT NULL,
            error TEXT,
            FOREIGN KEY (workflow_id) REFERENCES workflow_definitions(id) ON DELETE CASCADE
        );
    "#,
    },
    Migration {
        version: 3,
        name: "remote_endpoint_and_settings",
        sql: r#"
        ALTER TABLE trusted_devices ADD COLUMN remote_endpoint TEXT;
        CREATE TABLE IF NOT EXISTS node_settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
    "#,
    },
];

/// Thread-safe SQLite storage engine with explicit schema migrations.
pub struct Storage {
    conn: Mutex<Connection>,
}

impl Storage {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| SynkroError::Storage(format!("failed to create db dir: {e}")))?;
        }
        let conn = Connection::open(path)
            .map_err(|e| SynkroError::Storage(format!("failed to open sqlite db: {e}")))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|e| SynkroError::Storage(format!("failed to open in-memory db: {e}")))?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .map_err(|e| SynkroError::Storage(format!("pragma setup failed: {e}")))?;
        let storage = Self {
            conn: Mutex::new(conn),
        };
        storage.run_migrations()?;
        Ok(storage)
    }

    fn run_migrations(&self) -> Result<()> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;

        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at INTEGER NOT NULL
            );",
        )
        .map_err(|e| SynkroError::Storage(format!("failed to create schema_migrations: {e}")))?;

        for migration in MIGRATIONS {
            let already_applied: Option<i64> = conn
                .query_row(
                    "SELECT version FROM schema_migrations WHERE version = ?1",
                    params![migration.version],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| SynkroError::Storage(format!("migration check failed: {e}")))?;

            if already_applied.is_none() {
                let tx = conn
                    .transaction()
                    .map_err(|e| SynkroError::Storage(format!("tx begin failed: {e}")))?;
                tx.execute_batch(migration.sql).map_err(|e| {
                    SynkroError::Storage(format!("migration {} failed: {e}", migration.name))
                })?;
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                    params![migration.version, migration.name, now_unix_secs() as i64],
                )
                .map_err(|e| SynkroError::Storage(format!("migration record failed: {e}")))?;
                tx.commit()
                    .map_err(|e| SynkroError::Storage(format!("tx commit failed: {e}")))?;
            }
        }
        Ok(())
    }

    pub fn applied_migrations(&self) -> Result<Vec<(i64, String)>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare("SELECT version, name FROM schema_migrations ORDER BY version ASC")
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SynkroError::Storage(e.to_string()))?);
        }
        Ok(out)
    }


    pub fn upsert_local_device(
        &self,
        device_id: &DeviceId,
        display_name: &str,
        platform: Platform,
        public_key: &[u8; 32],
    ) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO local_device (id, device_id, display_name, platform, public_key, created_at)
             VALUES (1, ?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               device_id = excluded.device_id,
               display_name = excluded.display_name,
               platform = excluded.platform,
               public_key = excluded.public_key",
            params![
                device_id.as_str(),
                display_name,
                platform.as_str(),
                public_key.as_slice(),
                now_unix_secs() as i64
            ],
        )
        .map_err(|e| SynkroError::Storage(format!("upsert_local_device failed: {e}")))?;
        Ok(())
    }

    pub fn get_local_device(&self) -> Result<Option<LocalDeviceRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.query_row(
            "SELECT device_id, display_name, platform, public_key, created_at FROM local_device WHERE id = 1",
            [],
            |row| {
                let id_str: String = row.get(0)?;
                let display_name: String = row.get(1)?;
                let plat_str: String = row.get(2)?;
                let pk_blob: Vec<u8> = row.get(3)?;
                let created_at: i64 = row.get(4)?;
                Ok((id_str, display_name, plat_str, pk_blob, created_at))
            },
        )
        .optional()
        .map_err(|e| SynkroError::Storage(e.to_string()))?
        .map(|(id_str, display_name, plat_str, pk_blob, created_at)| {
            let pk: [u8; 32] = pk_blob
                .try_into()
                .map_err(|_| SynkroError::Storage("corrupt local public key".into()))?;
            Ok(LocalDeviceRecord {
                device_id: DeviceId::parse(id_str)?,
                display_name,
                platform: Platform::from_str(&plat_str)?,
                public_key: pk,
                created_at: created_at.max(0) as u64,
            })
        })
        .transpose()
    }

    pub fn save_trusted_device(
        &self,
        device_id: &DeviceId,
        display_name: &str,
        platform: Platform,
        public_key: &[u8; 32],
        capabilities: &[Capability],
    ) -> Result<()> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let now = now_unix_secs() as i64;
        let tx = conn
            .transaction()
            .map_err(|e| SynkroError::Storage(e.to_string()))?;

        tx.execute(
            "INSERT INTO trusted_devices (device_id, display_name, platform, public_key, status, paired_at, last_seen_at, revoked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, NULL)
             ON CONFLICT(device_id) DO UPDATE SET
               display_name = excluded.display_name,
               platform = excluded.platform,
               public_key = excluded.public_key,
               status = 'trusted',
               revoked_at = NULL",
            params![
                device_id.as_str(),
                display_name,
                platform.as_str(),
                public_key.as_slice(),
                TrustStatus::Trusted.as_str(),
                now
            ],
        )
        .map_err(|e| SynkroError::Storage(format!("save_trusted_device failed: {e}")))?;

        tx.execute(
            "DELETE FROM device_capabilities WHERE device_id = ?1",
            params![device_id.as_str()],
        )
        .map_err(|e| SynkroError::Storage(format!("clear capabilities failed: {e}")))?;

        for cap in capabilities {
            tx.execute(
                "INSERT INTO device_capabilities (device_id, capability, granted, updated_at)
                 VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT(device_id, capability) DO UPDATE SET granted = 1, updated_at = excluded.updated_at",
                params![device_id.as_str(), cap.as_str(), now],
            )
            .map_err(|e| SynkroError::Storage(format!("save capability failed: {e}")))?;
        }

        tx.execute(
            "INSERT INTO audit_events (event_type, peer_device_id, details, created_at)
             VALUES ('device_paired', ?1, ?2, ?3)",
            params![
                device_id.as_str(),
                format!("Paired device '{}' ({})", display_name, platform),
                now
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;

        tx.commit()
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn get_trusted_device(&self, device_id: &DeviceId) -> Result<Option<TrustedDeviceRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.query_row(
            "SELECT device_id, display_name, platform, public_key, status, paired_at, last_seen_at, revoked_at, remote_endpoint
             FROM trusted_devices WHERE device_id = ?1",
            params![device_id.as_str()],
            Self::map_trusted_row,
        )
        .optional()
        .map_err(|e| SynkroError::Storage(e.to_string()))?
        .map(Self::convert_trusted_row)
        .transpose()
    }

    pub fn list_trusted_devices(&self) -> Result<Vec<TrustedDeviceRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT device_id, display_name, platform, public_key, status, paired_at, last_seen_at, revoked_at, remote_endpoint
                 FROM trusted_devices ORDER BY paired_at ASC",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], Self::map_trusted_row)
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            let raw = row.map_err(|e| SynkroError::Storage(e.to_string()))?;
            out.push(Self::convert_trusted_row(raw)?);
        }
        Ok(out)
    }

    pub fn delete_trusted_device(&self, device_id: &DeviceId) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let id = device_id.as_str();
        for sql in [
            "DELETE FROM device_capabilities WHERE device_id = ?1",
            "DELETE FROM device_policies WHERE device_id = ?1",
            "DELETE FROM device_connection_state WHERE device_id = ?1",
            "DELETE FROM device_status WHERE device_id = ?1",
        ] {
            let _ = conn.execute(sql, params![id]);
        }
        let rows = conn
            .execute("DELETE FROM trusted_devices WHERE device_id = ?1", params![id])
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(rows > 0)
    }

    pub fn clear_revoked_devices(&self) -> Result<usize> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let rows = conn
            .execute("DELETE FROM trusted_devices WHERE status = 'revoked'", [])
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(rows)
    }


    #[allow(clippy::type_complexity)]
    fn map_trusted_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<(
        String,
        String,
        String,
        Vec<u8>,
        String,
        i64,
        Option<i64>,
        Option<i64>,
        Option<String>,
    )> {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
            row.get(6)?,
            row.get(7)?,
            row.get(8)?,
        ))
    }

    #[allow(clippy::type_complexity)]
    fn convert_trusted_row(
        (id_str, display_name, plat_str, pk_blob, status_str, paired_at, last_seen_at, revoked_at, remote_endpoint): (
            String,
            String,
            String,
            Vec<u8>,
            String,
            i64,
            Option<i64>,
            Option<i64>,
            Option<String>,
        ),
    ) -> Result<TrustedDeviceRecord> {
        let pk: [u8; 32] = pk_blob
            .try_into()
            .map_err(|_| SynkroError::Storage("corrupt peer public key".into()))?;
        Ok(TrustedDeviceRecord {
            device_id: DeviceId::parse(id_str)?,
            display_name,
            platform: Platform::from_str(&plat_str)?,
            public_key: pk,
            status: TrustStatus::from_str(&status_str)?,
            paired_at: paired_at.max(0) as u64,
            last_seen_at: last_seen_at.map(|v| v.max(0) as u64),
            revoked_at: revoked_at.map(|v| v.max(0) as u64),
            remote_endpoint,
        })
    }

    pub fn set_peer_remote_endpoint(
        &self,
        device_id: &DeviceId,
        endpoint: Option<&str>,
    ) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let cleaned = endpoint.map(str::trim).filter(|s| !s.is_empty());
        let rows = conn
            .execute(
                "UPDATE trusted_devices SET remote_endpoint = ?1 WHERE device_id = ?2",
                params![cleaned, device_id.as_str()],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(rows > 0)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.query_row(
            "SELECT value FROM node_settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| SynkroError::Storage(e.to_string()))
    }

    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        if let Some(val) = value.map(str::trim).filter(|s| !s.is_empty()) {
            conn.execute(
                "INSERT INTO node_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, val],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        } else {
            conn.execute("DELETE FROM node_settings WHERE key = ?1", params![key])
                .map_err(|e| SynkroError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    pub fn revoke_device(&self, device_id: &DeviceId, reason: &str) -> Result<bool> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let now = now_unix_secs() as i64;
        let tx = conn
            .transaction()
            .map_err(|e| SynkroError::Storage(e.to_string()))?;

        let updated = tx
            .execute(
                "UPDATE trusted_devices SET status = 'revoked', revoked_at = ?2 WHERE device_id = ?1",
                params![device_id.as_str(), now],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;

        if updated > 0 {
            tx.execute(
                "UPDATE device_capabilities SET granted = 0, updated_at = ?2 WHERE device_id = ?1",
                params![device_id.as_str(), now],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;

            tx.execute(
                "INSERT INTO device_connections (device_id, state, last_disconnected_at, last_error)
                 VALUES (?1, 'revoked', ?2, ?3)
                 ON CONFLICT(device_id) DO UPDATE SET
                   state = 'revoked',
                   last_disconnected_at = excluded.last_disconnected_at,
                   last_error = excluded.last_error",
                params![device_id.as_str(), now, reason],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;

            tx.execute(
                "INSERT INTO audit_events (event_type, peer_device_id, details, created_at)
                 VALUES ('device_revoked', ?1, ?2, ?3)",
                params![device_id.as_str(), reason, now],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        }

        tx.commit()
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(updated > 0)
    }

    pub fn set_capability(
        &self,
        device_id: &DeviceId,
        capability: Capability,
        granted: bool,
    ) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO device_capabilities (device_id, capability, granted, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(device_id, capability) DO UPDATE SET granted = excluded.granted, updated_at = excluded.updated_at",
            params![
                device_id.as_str(),
                capability.as_str(),
                if granted { 1 } else { 0 },
                now_unix_secs() as i64
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn has_capability(&self, device_id: &DeviceId, capability: Capability) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let granted: Option<i64> = conn
            .query_row(
                "SELECT c.granted
                 FROM device_capabilities c
                 JOIN trusted_devices d ON d.device_id = c.device_id
                 WHERE c.device_id = ?1 AND c.capability = ?2 AND d.status = 'trusted'",
                params![device_id.as_str(), capability.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(granted == Some(1))
    }

    pub fn get_capabilities(&self, device_id: &DeviceId) -> Result<Vec<Capability>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT capability FROM device_capabilities WHERE device_id = ?1 AND granted = 1",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![device_id.as_str()], |row| row.get::<_, String>(0))
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut caps = Vec::new();
        for row in rows {
            let s = row.map_err(|e| SynkroError::Storage(e.to_string()))?;
            caps.push(Capability::from_str(&s)?);
        }
        Ok(caps)
    }

    pub fn update_connection_state(
        &self,
        device_id: &DeviceId,
        addr: Option<&str>,
        state: ConnectionState,
        last_error: Option<&str>,
    ) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let now = now_unix_secs() as i64;
        let connected_at = if state == ConnectionState::Connected {
            Some(now)
        } else {
            None
        };
        let disconnected_at =
            if state == ConnectionState::Disconnected || state == ConnectionState::Revoked {
                Some(now)
            } else {
                None
            };

        // Only update if device exists in trusted_devices (FK constraint).
        let exists: Option<String> = conn
            .query_row(
                "SELECT device_id FROM trusted_devices WHERE device_id = ?1",
                params![device_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        if exists.is_none() {
            return Ok(());
        }

        conn.execute(
            "INSERT INTO device_connections (device_id, last_addr, state, last_connected_at, last_disconnected_at, last_error)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(device_id) DO UPDATE SET
               last_addr = COALESCE(excluded.last_addr, device_connections.last_addr),
               state = excluded.state,
               last_connected_at = COALESCE(excluded.last_connected_at, device_connections.last_connected_at),
               last_disconnected_at = COALESCE(excluded.last_disconnected_at, device_connections.last_disconnected_at),
               last_error = excluded.last_error",
            params![
                device_id.as_str(),
                addr,
                state.as_str(),
                connected_at,
                disconnected_at,
                last_error
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;

        if state == ConnectionState::Connected {
            conn.execute(
                "UPDATE trusted_devices SET last_seen_at = ?2 WHERE device_id = ?1",
                params![device_id.as_str(), now],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    pub fn get_connection_state(
        &self,
        device_id: &DeviceId,
    ) -> Result<Option<DeviceConnectionRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.query_row(
            "SELECT device_id, last_addr, state, last_connected_at, last_disconnected_at, last_error
             FROM device_connections WHERE device_id = ?1",
            params![device_id.as_str()],
            |row| {
                let id_str: String = row.get(0)?;
                let last_addr: Option<String> = row.get(1)?;
                let state_str: String = row.get(2)?;
                let last_connected_at: Option<i64> = row.get(3)?;
                let last_disconnected_at: Option<i64> = row.get(4)?;
                let last_error: Option<String> = row.get(5)?;
                Ok((
                    id_str,
                    last_addr,
                    state_str,
                    last_connected_at,
                    last_disconnected_at,
                    last_error,
                ))
            },
        )
        .optional()
        .map_err(|e| SynkroError::Storage(e.to_string()))?
        .map(
            |(id_str, last_addr, state_str, last_connected_at, last_disconnected_at, last_error)| {
                let state = match state_str.as_str() {
                    "disconnected" => ConnectionState::Disconnected,
                    "connecting" => ConnectionState::Connecting,
                    "handshaking" => ConnectionState::Handshaking,
                    "connected" => ConnectionState::Connected,
                    "reconnecting" => ConnectionState::Reconnecting,
                    "revoked" => ConnectionState::Revoked,
                    _ => ConnectionState::Disconnected,
                };
                Ok(DeviceConnectionRecord {
                    device_id: DeviceId::parse(id_str)?,
                    last_addr,
                    state,
                    last_connected_at: last_connected_at.map(|v| v.max(0) as u64),
                    last_disconnected_at: last_disconnected_at.map(|v| v.max(0) as u64),
                    last_error,
                })
            },
        )
        .transpose()
    }

    pub fn record_audit_event(
        &self,
        event_type: &str,
        peer_device_id: Option<&DeviceId>,
        details: &str,
    ) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO audit_events (event_type, peer_device_id, details, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                event_type,
                peer_device_id.map(|d| d.as_str().to_string()),
                details,
                now_unix_secs() as i64
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_audit_events(&self, limit: usize) -> Result<Vec<AuditEventRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, event_type, peer_device_id, details, created_at
                 FROM audit_events ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(AuditEventRecord {
                    id: row.get(0)?,
                    event_type: row.get(1)?,
                    peer_device_id: row.get(2)?,
                    details: row.get(3)?,
                    created_at: row.get::<_, i64>(4)?.max(0) as u64,
                })
            })
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SynkroError::Storage(e.to_string()))?);
        }
        Ok(out)
    }


    pub fn upsert_file_transfer(&self, rec: &FileTransferRecord) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO file_transfers (
                transfer_id, peer_device_id, direction, file_name, total_bytes,
                transferred_bytes, sha256_hex, dest_path, status, error, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(transfer_id) DO UPDATE SET
                transferred_bytes = excluded.transferred_bytes,
                dest_path = COALESCE(excluded.dest_path, file_transfers.dest_path),
                status = excluded.status,
                error = excluded.error,
                updated_at = excluded.updated_at",
            params![
                rec.transfer_id,
                rec.peer_device_id,
                rec.direction,
                rec.file_name,
                rec.total_bytes as i64,
                rec.transferred_bytes as i64,
                rec.sha256_hex,
                rec.dest_path,
                rec.status,
                rec.error,
                rec.created_at as i64,
                rec.updated_at as i64,
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn update_file_transfer_progress(
        &self,
        transfer_id: &str,
        transferred_bytes: u64,
        status: &str,
        dest_path: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "UPDATE file_transfers
             SET transferred_bytes = ?2,
                 status = ?3,
                 dest_path = COALESCE(?4, dest_path),
                 error = ?5,
                 updated_at = ?6
             WHERE transfer_id = ?1",
            params![
                transfer_id,
                transferred_bytes as i64,
                status,
                dest_path,
                error,
                now_unix_secs() as i64,
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_file_transfers(&self, limit: usize) -> Result<Vec<FileTransferRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT transfer_id, peer_device_id, direction, file_name, total_bytes,
                        transferred_bytes, sha256_hex, dest_path, status, error, created_at, updated_at
                 FROM file_transfers ORDER BY updated_at DESC, created_at DESC LIMIT ?1",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(FileTransferRecord {
                    transfer_id: row.get(0)?,
                    peer_device_id: row.get(1)?,
                    direction: row.get(2)?,
                    file_name: row.get(3)?,
                    total_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                    transferred_bytes: row.get::<_, i64>(5)?.max(0) as u64,
                    sha256_hex: row.get(6)?,
                    dest_path: row.get(7)?,
                    status: row.get(8)?,
                    error: row.get(9)?,
                    created_at: row.get::<_, i64>(10)?.max(0) as u64,
                    updated_at: row.get::<_, i64>(11)?.max(0) as u64,
                })
            })
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SynkroError::Storage(e.to_string()))?);
        }
        Ok(out)
    }


    pub fn record_clipboard_event(
        &self,
        origin_device_id: &str,
        update_id: &str,
        text: &str,
        direction: &str,
    ) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let changed = conn
            .execute(
                "INSERT OR IGNORE INTO clipboard_events (origin_device_id, update_id, text, direction, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    origin_device_id,
                    update_id,
                    text,
                    direction,
                    now_unix_secs() as i64
                ],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(changed > 0)
    }

    pub fn list_clipboard_events(&self, limit: usize) -> Result<Vec<ClipboardEventRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, origin_device_id, update_id, text, direction, created_at
                 FROM clipboard_events ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(ClipboardEventRecord {
                    id: row.get(0)?,
                    origin_device_id: row.get(1)?,
                    update_id: row.get(2)?,
                    text: row.get(3)?,
                    direction: row.get(4)?,
                    created_at: row.get::<_, i64>(5)?.max(0) as u64,
                })
            })
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SynkroError::Storage(e.to_string()))?);
        }
        Ok(out)
    }


    pub fn record_notification_event(
        &self,
        peer_device_id: &str,
        app_name: &str,
        title: &str,
        body: &str,
    ) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO notification_events (peer_device_id, app_name, title, body, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                peer_device_id,
                app_name,
                title,
                body,
                now_unix_secs() as i64
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_notification_events(&self, limit: usize) -> Result<Vec<NotificationEventRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, peer_device_id, app_name, title, body, created_at
                 FROM notification_events ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(NotificationEventRecord {
                    id: row.get(0)?,
                    peer_device_id: row.get(1)?,
                    app_name: row.get(2)?,
                    title: row.get(3)?,
                    body: row.get(4)?,
                    created_at: row.get::<_, i64>(5)?.max(0) as u64,
                })
            })
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SynkroError::Storage(e.to_string()))?);
        }
        Ok(out)
    }


    pub fn get_device_policy(&self, device_id: &DeviceId) -> Result<DevicePolicyRecord> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let rec = conn
            .query_row(
                "SELECT device_id, clipboard_sync_enabled, notification_sync_enabled, updated_at
                 FROM device_policies WHERE device_id = ?1",
                params![device_id.as_str()],
                |row| {
                    Ok(DevicePolicyRecord {
                        device_id: row.get(0)?,
                        clipboard_sync_enabled: row.get::<_, i64>(1)? != 0,
                        notification_sync_enabled: row.get::<_, i64>(2)? != 0,
                        updated_at: row.get::<_, i64>(3)?.max(0) as u64,
                    })
                },
            )
            .optional()
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(rec.unwrap_or_else(|| DevicePolicyRecord {
            device_id: device_id.as_str().to_string(),
            clipboard_sync_enabled: true,
            notification_sync_enabled: true,
            updated_at: 0,
        }))
    }

    pub fn set_device_policy(
        &self,
        device_id: &DeviceId,
        clipboard_sync_enabled: Option<bool>,
        notification_sync_enabled: Option<bool>,
    ) -> Result<DevicePolicyRecord> {
        let current = self.get_device_policy(device_id)?;
        let next_clip = clipboard_sync_enabled.unwrap_or(current.clipboard_sync_enabled);
        let next_notif = notification_sync_enabled.unwrap_or(current.notification_sync_enabled);
        let now = now_unix_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO device_policies (device_id, clipboard_sync_enabled, notification_sync_enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(device_id) DO UPDATE SET
               clipboard_sync_enabled = excluded.clipboard_sync_enabled,
               notification_sync_enabled = excluded.notification_sync_enabled,
               updated_at = excluded.updated_at",
            params![
                device_id.as_str(),
                if next_clip { 1 } else { 0 },
                if next_notif { 1 } else { 0 },
                now as i64
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(DevicePolicyRecord {
            device_id: device_id.as_str().to_string(),
            clipboard_sync_enabled: next_clip,
            notification_sync_enabled: next_notif,
            updated_at: now,
        })
    }

    pub fn upsert_workflow_definition(&self, rec: &WorkflowDefinitionRecord) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO workflow_definitions (id, name, schema_version, enabled, definition_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               schema_version = excluded.schema_version,
               enabled = excluded.enabled,
               definition_json = excluded.definition_json,
               updated_at = excluded.updated_at",
            params![
                rec.id,
                rec.name,
                rec.schema_version as i64,
                if rec.enabled { 1 } else { 0 },
                rec.definition_json,
                rec.created_at as i64,
                rec.updated_at as i64,
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn set_workflow_enabled(&self, workflow_id: &str, enabled: bool) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let changed = conn
            .execute(
                "UPDATE workflow_definitions SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
                params![
                    workflow_id,
                    if enabled { 1 } else { 0 },
                    now_unix_secs() as i64
                ],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(changed > 0)
    }

    pub fn delete_workflow_definition(&self, workflow_id: &str) -> Result<bool> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let changed = conn
            .execute(
                "DELETE FROM workflow_definitions WHERE id = ?1",
                params![workflow_id],
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(changed > 0)
    }

    pub fn get_workflow_definition(
        &self,
        workflow_id: &str,
    ) -> Result<Option<WorkflowDefinitionRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.query_row(
            "SELECT id, name, schema_version, enabled, definition_json, created_at, updated_at
             FROM workflow_definitions WHERE id = ?1",
            params![workflow_id],
            |row| {
                Ok(WorkflowDefinitionRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    schema_version: row.get::<_, i64>(2)?.max(0) as u32,
                    enabled: row.get::<_, i64>(3)? != 0,
                    definition_json: row.get(4)?,
                    created_at: row.get::<_, i64>(5)?.max(0) as u64,
                    updated_at: row.get::<_, i64>(6)?.max(0) as u64,
                })
            },
        )
        .optional()
        .map_err(|e| SynkroError::Storage(e.to_string()))
    }

    pub fn list_workflow_definitions(&self) -> Result<Vec<WorkflowDefinitionRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, schema_version, enabled, definition_json, created_at, updated_at
                 FROM workflow_definitions ORDER BY updated_at DESC",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(WorkflowDefinitionRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    schema_version: row.get::<_, i64>(2)?.max(0) as u32,
                    enabled: row.get::<_, i64>(3)? != 0,
                    definition_json: row.get(4)?,
                    created_at: row.get::<_, i64>(5)?.max(0) as u64,
                    updated_at: row.get::<_, i64>(6)?.max(0) as u64,
                })
            })
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SynkroError::Storage(e.to_string()))?);
        }
        Ok(out)
    }


    pub fn upsert_workflow_run(&self, rec: &WorkflowRunRecord) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        conn.execute(
            "INSERT INTO workflow_runs (run_id, workflow_id, trigger_type, status, started_at, finished_at, log_json, error)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(run_id) DO UPDATE SET
               status = excluded.status,
               finished_at = excluded.finished_at,
               log_json = excluded.log_json,
               error = excluded.error",
            params![
                rec.run_id,
                rec.workflow_id,
                rec.trigger_type,
                rec.status,
                rec.started_at as i64,
                rec.finished_at.map(|v| v as i64),
                rec.log_json,
                rec.error,
            ],
        )
        .map_err(|e| SynkroError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_workflow_runs(&self, limit: usize) -> Result<Vec<WorkflowRunRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| SynkroError::Storage("storage lock poisoned".into()))?;
        let mut stmt = conn
            .prepare(
                "SELECT run_id, workflow_id, trigger_type, status, started_at, finished_at, log_json, error
                 FROM workflow_runs ORDER BY started_at DESC LIMIT ?1",
            )
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(WorkflowRunRecord {
                    run_id: row.get(0)?,
                    workflow_id: row.get(1)?,
                    trigger_type: row.get(2)?,
                    status: row.get(3)?,
                    started_at: row.get::<_, i64>(4)?.max(0) as u64,
                    finished_at: row.get::<_, Option<i64>>(5)?.map(|v| v.max(0) as u64),
                    log_json: row.get(6)?,
                    error: row.get(7)?,
                })
            })
            .map_err(|e| SynkroError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SynkroError::Storage(e.to_string()))?);
        }
        Ok(out)
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_id(ch: char) -> DeviceId {
        DeviceId::parse(ch.to_string().repeat(64)).unwrap()
    }

    #[test]
    fn migrations_and_trust_revocation_lifecycle() {
        let db = Storage::open_in_memory().expect("open");
        let migs = db.applied_migrations().unwrap();
        assert_eq!(
            migs,
            vec![
                (1, "initial_schema".to_string()),
                (2, "sync_files_control_workflows".to_string()),
                (3, "remote_endpoint_and_settings".to_string())
            ]
        );

        let peer = dummy_id('b');
        let pk = [7u8; 32];
        db.save_trusted_device(
            &peer,
            "Test-Laptop",
            Platform::Linux,
            &pk,
            &[Capability::DeviceRead, Capability::FilesSend],
        )
        .unwrap();

        let rec = db.get_trusted_device(&peer).unwrap().unwrap();
        assert_eq!(rec.status, TrustStatus::Trusted);
        assert!(db.has_capability(&peer, Capability::DeviceRead).unwrap());
        assert!(db.has_capability(&peer, Capability::FilesSend).unwrap());
        assert!(!db.has_capability(&peer, Capability::SystemLock).unwrap());

        // Re-saving with a narrower capability set must clear stale capabilities.
        db.save_trusted_device(
            &peer,
            "Test-Laptop",
            Platform::Linux,
            &pk,
            &[Capability::DeviceRead],
        )
        .unwrap();
        assert!(db.has_capability(&peer, Capability::DeviceRead).unwrap());
        assert!(!db.has_capability(&peer, Capability::FilesSend).unwrap());

        assert!(db.revoke_device(&peer, "user revoked").unwrap());
        let rec_after = db.get_trusted_device(&peer).unwrap().unwrap();
        assert_eq!(rec_after.status, TrustStatus::Revoked);
        assert!(rec_after.revoked_at.is_some());
        assert!(!db.has_capability(&peer, Capability::DeviceRead).unwrap());

        let audits = db.list_audit_events(10).unwrap();
        assert_eq!(audits.len(), 3);
        assert_eq!(audits[0].event_type, "device_revoked");

        assert!(db
            .set_peer_remote_endpoint(&peer, Some("home.example.com:51001"))
            .unwrap());
        assert_eq!(
            db.get_trusted_device(&peer)
                .unwrap()
                .unwrap()
                .remote_endpoint
                .as_deref(),
            Some("home.example.com:51001")
        );
        assert!(db.set_peer_remote_endpoint(&peer, None).unwrap());
        assert_eq!(
            db.get_trusted_device(&peer)
                .unwrap()
                .unwrap()
                .remote_endpoint,
            None
        );

        db.set_setting("relay_addr", Some("relay.example.com:51005"))
            .unwrap();
        assert_eq!(
            db.get_setting("relay_addr").unwrap().as_deref(),
            Some("relay.example.com:51005")
        );
        db.set_setting("relay_addr", None).unwrap();
        assert_eq!(db.get_setting("relay_addr").unwrap(), None);
    }
}
