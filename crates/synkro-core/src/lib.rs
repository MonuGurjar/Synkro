use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Initial Synkro Protocol (SKP) version.
pub const SKP_VERSION_1: u32 = 1;

/// Minimum supported SKP version.
pub const SKP_MIN_VERSION: u32 = 1;

/// Maximum supported SKP version.
pub const SKP_MAX_VERSION: u32 = 1;

/// Returns the current UNIX timestamp in seconds.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Returns the current UNIX timestamp in milliseconds.
pub fn now_unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Canonical error type across SYNKRO core crates.
#[derive(Debug, Error)]
pub enum SynkroError {
    #[error("invalid device id: {0}")]
    InvalidDeviceId(String),

    #[error("invalid capability: {0}")]
    InvalidCapability(String),

    #[error("protocol error: {0}")]
    Protocol(String),

    #[error("identity error: {0}")]
    Identity(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("security violation: {0}")]
    Security(String),

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("device revoked: {0}")]
    Revoked(String),

    #[error("pairing error: {0}")]
    Pairing(String),

    #[error("discovery error: {0}")]
    Discovery(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("timeout: {0}")]
    Timeout(String),
}

pub type Result<T> = std::result::Result<T, SynkroError>;

/// Cryptographically derived unique device identifier (64-char lowercase hex SHA-256 of Ed25519 public key).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceId(String);

impl DeviceId {
    /// Validates and constructs a `DeviceId` from a hex string.
    pub fn parse(raw: impl AsRef<str>) -> Result<Self> {
        let s = raw.as_ref().trim().to_ascii_lowercase();
        if s.len() != 64 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(SynkroError::InvalidDeviceId(format!(
                "expected 64 hex chars, got length {}",
                s.len()
            )));
        }
        Ok(Self(s))
    }

    /// Constructs a `DeviceId` without re-validating (for internal trusted callers).
    pub fn from_sha256_hex_unchecked(hex: String) -> Self {
        Self(hex)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Short 8-character prefix for human-readable display.
    pub fn short(&self) -> &str {
        &self.0[..8.min(self.0.len())]
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for DeviceId {
    type Err = SynkroError;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

/// Supported operating system platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Linux,
    Windows,
    Android,
    MacOs,
    Unknown,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Unknown
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Android => "android",
            Self::MacOs => "macos",
            Self::Unknown => "unknown",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Platform {
    type Err = SynkroError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "linux" => Ok(Self::Linux),
            "windows" => Ok(Self::Windows),
            "android" => Ok(Self::Android),
            "macos" => Ok(Self::MacOs),
            "unknown" => Ok(Self::Unknown),
            _ => Ok(Self::Unknown),
        }
    }
}

/// Capability-based permissions per PRD Section 9.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Capability {
    DeviceRead,
    ClipboardRead,
    ClipboardWrite,
    FilesSend,
    FilesReceive,
    NotificationsRead,
    NotificationsSend,
    NotificationsControl,
    AppsLaunch,
    WorkspaceControl,
    DeviceSettings,
    InputControl,
    TelecomControl,
    DeviceAlert,
    SystemLock,
    SystemPower,
    ScreenCapture,
    WorkflowExecute,
    SystemPrivileged,
}

impl Capability {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DeviceRead => "device.read",
            Self::ClipboardRead => "clipboard.read",
            Self::ClipboardWrite => "clipboard.write",
            Self::FilesSend => "files.send",
            Self::FilesReceive => "files.receive",
            Self::NotificationsRead => "notifications.read",
            Self::NotificationsSend => "notifications.send",
            Self::NotificationsControl => "notifications.control",
            Self::AppsLaunch => "apps.launch",
            Self::WorkspaceControl => "workspace.control",
            Self::DeviceSettings => "device.settings",
            Self::InputControl => "input.control",
            Self::TelecomControl => "telecom.control",
            Self::DeviceAlert => "device.alert",
            Self::SystemLock => "system.lock",
            Self::SystemPower => "system.power",
            Self::ScreenCapture => "screen.capture",
            Self::WorkflowExecute => "workflow.execute",
            Self::SystemPrivileged => "system.privileged",
        }
    }

    /// Minimal default capabilities granted on initial pairing (principle of least privilege).
    pub fn default_pairing_set() -> Vec<Self> {
        vec![Self::DeviceRead]
    }

    /// Standard interactive capabilities granted when pairing via user-facing apps.
    /// Note: `SystemPrivileged` is intentionally omitted (disabled by default).
    pub fn standard_pairing_set() -> Vec<Self> {
        vec![
            Self::DeviceRead,
            Self::ClipboardRead,
            Self::ClipboardWrite,
            Self::FilesSend,
            Self::FilesReceive,
            Self::NotificationsRead,
            Self::NotificationsSend,
            Self::NotificationsControl,
            Self::AppsLaunch,
            Self::WorkspaceControl,
            Self::DeviceSettings,
            Self::InputControl,
            Self::TelecomControl,
            Self::DeviceAlert,
            Self::SystemLock,
            Self::SystemPower,
            Self::ScreenCapture,
            Self::WorkflowExecute,
        ]
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Capability {
    type Err = SynkroError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim() {
            "device.read" => Ok(Self::DeviceRead),
            "clipboard.read" => Ok(Self::ClipboardRead),
            "clipboard.write" => Ok(Self::ClipboardWrite),
            "files.send" => Ok(Self::FilesSend),
            "files.receive" => Ok(Self::FilesReceive),
            "notifications.read" => Ok(Self::NotificationsRead),
            "notifications.send" => Ok(Self::NotificationsSend),
            "notifications.control" => Ok(Self::NotificationsControl),
            "apps.launch" => Ok(Self::AppsLaunch),
            "workspace.control" => Ok(Self::WorkspaceControl),
            "device.settings" => Ok(Self::DeviceSettings),
            "input.control" => Ok(Self::InputControl),
            "telecom.control" => Ok(Self::TelecomControl),
            "device.alert" => Ok(Self::DeviceAlert),
            "system.lock" => Ok(Self::SystemLock),
            "system.power" => Ok(Self::SystemPower),
            "screen.capture" => Ok(Self::ScreenCapture),
            "workflow.execute" => Ok(Self::WorkflowExecute),
            "system.privileged" => Ok(Self::SystemPrivileged),
            other => Err(SynkroError::InvalidCapability(other.to_string())),
        }
    }
}

/// Trust state of a peer device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustStatus {
    Pending,
    Trusted,
    Revoked,
}

impl TrustStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Trusted => "trusted",
            Self::Revoked => "revoked",
        }
    }
}

impl FromStr for TrustStatus {
    type Err = SynkroError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "trusted" => Ok(Self::Trusted),
            "revoked" => Ok(Self::Revoked),
            other => Err(SynkroError::Storage(format!(
                "invalid trust status: {other}"
            ))),
        }
    }
}

/// Runtime connection state of a peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Handshaking,
    Connected,
    Reconnecting,
    Revoked,
}

impl ConnectionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disconnected => "disconnected",
            Self::Connecting => "connecting",
            Self::Handshaking => "handshaking",
            Self::Connected => "connected",
            Self::Reconnecting => "reconnecting",
            Self::Revoked => "revoked",
        }
    }
}

impl fmt::Display for ConnectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_validation() {
        let valid = "a".repeat(64);
        let parsed = DeviceId::parse(&valid).expect("valid hex");
        assert_eq!(parsed.as_str(), valid);
        assert_eq!(parsed.short(), "aaaaaaaa");

        assert!(DeviceId::parse("too-short").is_err());
        assert!(DeviceId::parse("z".repeat(64)).is_err());
    }

    #[test]
    fn capability_round_trip() {
        for cap in [
            Capability::DeviceRead,
            Capability::ClipboardRead,
            Capability::ClipboardWrite,
            Capability::FilesSend,
            Capability::FilesReceive,
            Capability::WorkflowExecute,
        ] {
            let s = cap.as_str();
            assert_eq!(Capability::from_str(s).unwrap(), cap);
        }
        assert!(Capability::from_str("shell.exec").is_err());
    }
}
