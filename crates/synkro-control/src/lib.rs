use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use synkro_core::{Capability, DeviceId, Result, SynkroError};
use synkro_events::{EventBus, NodeEvent};
use synkro_network::NetworkNode;
use synkro_protocol::v1;
use synkro_security::SecurityManager;
use synkro_storage::Storage;
use uuid::Uuid;

const ACTION_EXPIRY_WINDOW_MS: u64 = 30_000;

pub trait RemoteActionExecutor: Send + Sync {
    fn execute(&self, action_type: &str, target_arg: &str) -> Result<String>;
}

fn now_unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_safe_ident(s: &str, max_len: usize) -> bool {
    !s.is_empty()
        && s.len() <= max_len
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '@'))
}

fn is_valid_mac(s: &str) -> bool {
    let parts: Vec<&str> = s.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

fn is_valid_phone(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 24
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '#'))
}

pub fn required_capability(action_type: &str) -> Result<Capability> {
    match action_type {
        "system.lock" => Ok(Capability::SystemLock),
        "system.power" | "system.brightness" | "system.command" => Ok(Capability::SystemPower),
        "system.screenshot" => Ok(Capability::ScreenCapture),
        "system.privileged" => Ok(Capability::SystemPrivileged),
        "device.settings" => Ok(Capability::DeviceSettings),
        "workspace.control" => Ok(Capability::WorkspaceControl),
        "input.control"
        | "input.mouse_move"
        | "input.mouse_click"
        | "input.mouse_scroll"
        | "input.key_text"
        | "input.key_press" => Ok(Capability::InputControl),
        "apps.launch" | "system.open_url" | "media.control" | "media.volume" => {
            Ok(Capability::AppsLaunch)
        }
        "device.ring" => Ok(Capability::NotificationsSend),
        "device.alert" => Ok(Capability::DeviceAlert),
        "notifications.control" => Ok(Capability::NotificationsControl),
        "telecom.control" => Ok(Capability::TelecomControl),
        "device.read" => Ok(Capability::DeviceRead),
        other => Err(SynkroError::Security(format!(
            "unsupported remote action '{other}'"
        ))),
    }
}

pub fn validate_action_args(action_type: &str, target_arg: &str) -> Result<()> {
    let arg = target_arg.trim();
    match action_type {
        "system.lock" => match arg {
            "" | "lock" | "unlock" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported system.lock target '{arg}'"
            ))),
        },
        "device.ring" => Ok(()),
        "device.alert" => match arg {
            "" | "ring" | "ring_max" | "torch:on" | "torch:off" | "torch:toggle" | "flash" => {
                Ok(())
            }
            _ => Err(SynkroError::Security(format!(
                "unsupported device.alert target '{arg}'"
            ))),
        },
        "device.read" => match arg {
            "" | "telemetry" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported device.read target '{arg}'"
            ))),
        },
        "system.power" => match arg {
            "" | "suspend" | "sleep" | "hibernate" | "reboot" | "shutdown" | "wake" => Ok(()),
            _ if arg.starts_with("wol:") && is_valid_mac(&arg[4..]) => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported system.power target '{arg}'"
            ))),
        },
        "system.brightness" => match arg {
            "up" | "down" => Ok(()),
            _ => match arg.parse::<u8>() {
                Ok(v) if v <= 100 => Ok(()),
                _ => Err(SynkroError::Security(format!(
                    "unsupported system.brightness target '{arg}'"
                ))),
            },
        },
        "device.settings" => {
            if let Some(v) = arg.strip_prefix("brightness:") {
                return validate_action_args("system.brightness", v);
            }
            if let Some(v) = arg.strip_prefix("kbd_backlight:") {
                return validate_action_args("system.brightness", v);
            }
            if let Some(v) = arg.strip_prefix("night_light:") {
                if matches!(v, "toggle" | "on" | "off") {
                    return Ok(());
                }
            }
            if let Some(v) = arg.strip_prefix("dnd:") {
                if matches!(v, "toggle" | "on" | "off") {
                    return Ok(());
                }
            }
            if let Some(v) = arg.strip_prefix("wifi:") {
                if matches!(v, "toggle" | "on" | "off") {
                    return Ok(());
                }
            }
            if let Some(v) = arg.strip_prefix("bluetooth:") {
                if matches!(v, "toggle" | "on" | "off") {
                    return Ok(());
                }
            }
            if let Some(v) = arg.strip_prefix("torch:") {
                if matches!(v, "toggle" | "on" | "off") {
                    return Ok(());
                }
            }
            Err(SynkroError::Security(format!(
                "unsupported device.settings target '{arg}'"
            )))
        }
        "workspace.control" => match arg {
            "desktop:next" | "desktop:prev" => Ok(()),
            _ if arg.starts_with("desktop:") => match arg[8..].parse::<u8>() {
                Ok(n) if (1..=16).contains(&n) => Ok(()),
                _ => Err(SynkroError::Security(format!(
                    "invalid workspace desktop index '{arg}'"
                ))),
            },
            _ if arg.starts_with("focus:") && is_safe_ident(&arg[6..], 64) => Ok(()),
            _ if arg.starts_with("minimize:") && is_safe_ident(&arg[9..], 64) => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported workspace.control target '{arg}'"
            ))),
        },
        "input.control" => match arg {
            "slide:next" | "slide:prev" | "slide:start" | "slide:exit" | "wake" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported input.control target '{arg}'"
            ))),
        },
        "notifications.control" => match arg {
            "dismiss_all" => Ok(()),
            _ if arg.starts_with("dismiss:") && arg.len() > 8 && arg.len() <= 256 => Ok(()),
            _ if arg.starts_with("action:") && arg.len() > 7 && arg.len() <= 256 => Ok(()),
            _ if arg.starts_with("reply:") && arg.len() > 6 && arg.len() <= 512 => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported notifications.control target '{arg}'"
            ))),
        },
        "telecom.control" => match arg {
            "silence_ringer" | "end_call" => Ok(()),
            _ if arg.starts_with("dial:") && is_valid_phone(&arg[5..]) => Ok(()),
            _ if arg.starts_with("sms:") => {
                let rest = &arg[4..];
                if let Some((num, msg)) = rest.split_once(':') {
                    if is_valid_phone(num) && !msg.is_empty() && msg.len() <= 512 {
                        return Ok(());
                    }
                }
                Err(SynkroError::Security(
                    "invalid telecom.control sms argument".into(),
                ))
            }
            _ => Err(SynkroError::Security(format!(
                "unsupported telecom.control target '{arg}'"
            ))),
        },
        "system.privileged" => {
            if let Some(unit) = arg.strip_prefix("service_restart:") {
                if matches!(
                    unit,
                    "pipewire" | "wireplumber" | "bluetooth" | "NetworkManager" | "synkro"
                ) {
                    return Ok(());
                }
            } else if let Some(prof) = arg.strip_prefix("firewall:") {
                if matches!(prof, "home" | "public" | "strict" | "status") {
                    return Ok(());
                }
            } else if let Some(preset) = arg.strip_prefix("preset:") {
                if matches!(preset, "flush_dns" | "power_saver" | "performance") {
                    return Ok(());
                }
            } else if let Some((k, v)) = arg.split_once(':') {
                if matches!(k, "wifi" | "bluetooth" | "mobile_data" | "hotspot" | "airplane" | "nfc")
                    && matches!(v, "on" | "off")
                {
                    return Ok(());
                }
                if k == "screen_timeout" {
                    if let Ok(ms) = v.parse::<u32>() {
                        if (15_000..=1_800_000).contains(&ms) {
                            return Ok(());
                        }
                    }
                }
            }
            Err(SynkroError::Security(format!(
                "privileged action '{arg}' is not in the approved allowlist"
            )))
        }
        "system.screenshot" => match arg {
            "" | "save" | "clipboard" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported system.screenshot target '{arg}'"
            ))),
        },
        "system.open_url" => {
            if (arg.starts_with("http://") || arg.starts_with("https://") || arg.starts_with("geo:"))
                && arg.len() <= 1024
                && !arg.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                Ok(())
            } else {
                Err(SynkroError::Security(format!(
                    "invalid URL for system.open_url: '{arg}'"
                )))
            }
        }
        "system.command" => match arg {
            "uptime" | "disk" | "memory" | "ip" | "date" | "uname" | "battery" | "whoami" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "command '{arg}' is not in the approved preset allowlist"
            ))),
        },
        "media.control" => match arg {
            "play_pause" | "play" | "pause" | "next" | "previous" | "stop" | "shuffle"
            | "repeat" => Ok(()),
            _ if arg.starts_with("seek:") => {
                if arg[5..].parse::<i64>().is_ok() {
                    Ok(())
                } else {
                    Err(SynkroError::Security("invalid seek offset".into()))
                }
            }
            _ => Err(SynkroError::Security(format!(
                "unsupported media.control target '{arg}'"
            ))),
        },
        "media.volume" => match arg {
            "up" | "down" | "mute" => Ok(()),
            _ if arg.starts_with("mic:") => {
                let v = &arg[4..];
                if v == "mute" || v.parse::<u8>().map(|n| n <= 100).unwrap_or(false) {
                    Ok(())
                } else {
                    Err(SynkroError::Security(format!("invalid mic volume '{v}'")))
                }
            }
            _ if arg.starts_with("sink:") && is_safe_ident(&arg[5..], 96) => Ok(()),
            _ if arg.starts_with("stream:") => {
                let rest = &arg[7..];
                if let Some((stream, val)) = rest.split_once(':') {
                    if matches!(stream, "music" | "ring" | "notif" | "alarm")
                        && val.parse::<u8>().map(|n| n <= 100).unwrap_or(false)
                    {
                        return Ok(());
                    }
                }
                Err(SynkroError::Security(format!(
                    "invalid media.volume stream '{arg}'"
                )))
            }
            _ if arg.starts_with("ringer:") => {
                if matches!(&arg[7..], "normal" | "vibrate" | "silent") {
                    Ok(())
                } else {
                    Err(SynkroError::Security(format!("invalid ringer '{arg}'")))
                }
            }
            _ => match arg.parse::<u8>() {
                Ok(v) if v <= 100 => Ok(()),
                _ => Err(SynkroError::Security(format!(
                    "unsupported media.volume target '{arg}'"
                ))),
            },
        },
        "apps.launch" => match arg {
            "browser" | "terminal" | "files" | "calculator" | "settings" | "music" | "editor" => {
                Ok(())
            }
            _ if arg.starts_with("desktop:") && is_safe_ident(&arg[8..], 96) => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "app '{arg}' is not in the approved launch allowlist"
            ))),
        },
        "input.mouse_move" => {
            let parts: Vec<&str> = arg.split(',').collect();
            if parts.len() == 2 {
                if let (Ok(dx), Ok(dy)) = (parts[0].trim().parse::<i32>(), parts[1].trim().parse::<i32>()) {
                    if (-2000..=2000).contains(&dx) && (-2000..=2000).contains(&dy) {
                        return Ok(());
                    }
                }
            }
            Err(SynkroError::Security(format!(
                "invalid input.mouse_move delta '{arg}'"
            )))
        }
        "input.mouse_click" => match arg {
            "left" | "right" | "middle" | "double" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported input.mouse_click '{arg}'"
            ))),
        },
        "input.mouse_scroll" => match arg {
            "up" | "down" | "left" | "right" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "unsupported input.mouse_scroll '{arg}'"
            ))),
        },
        "input.key_text" => {
            if !target_arg.is_empty() && target_arg.len() <= 512 && !target_arg.contains('\0') {
                Ok(())
            } else {
                Err(SynkroError::Security(
                    "input.key_text must be 1..=512 non-null characters".into(),
                ))
            }
        }
        "input.key_press" => match arg {
            "Return" | "BackSpace" | "Escape" | "Tab" | "space" | "Left" | "Right" | "Up"
            | "Down" | "Page_Up" | "Page_Down" | "Home" | "End" | "Delete" | "Super_L"
            | "Alt_L+Tab" | "ctrl+c" | "ctrl+v" | "ctrl+z" | "ctrl+a" | "XF86AudioPlay"
            | "XF86AudioNext" | "XF86AudioPrev" | "F5" | "Shift+F5" => Ok(()),
            _ => Err(SynkroError::Security(format!(
                "key '{arg}' is not in the approved key_press allowlist"
            ))),
        },
        other => Err(SynkroError::Security(format!(
            "unsupported remote action '{other}'"
        ))),
    }
}

pub struct ControlManager {
    storage: Arc<Storage>,
    security: Arc<SecurityManager>,
    events: EventBus,
    node: Arc<NetworkNode>,
    executor: RwLock<Option<Arc<dyn RemoteActionExecutor>>>,
    seen_nonces: Mutex<HashMap<String, u64>>,
}

impl ControlManager {
    pub fn new(
        storage: Arc<Storage>,
        security: Arc<SecurityManager>,
        events: EventBus,
        node: Arc<NetworkNode>,
    ) -> Arc<Self> {
        Arc::new(Self {
            storage,
            security,
            events,
            node,
            executor: RwLock::new(None),
            seen_nonces: Mutex::new(HashMap::new()),
        })
    }

    pub fn set_executor(&self, executor: Arc<dyn RemoteActionExecutor>) {
        if let Ok(mut guard) = self.executor.write() {
            *guard = Some(executor);
        }
    }

    fn verify_replay_and_expiry(&self, req: &v1::RemoteActionRequest) -> Result<()> {
        let now_ms = now_unix_millis();
        if req.expires_at_ms > 0 && now_ms > req.expires_at_ms {
            return Err(SynkroError::Security(
                "remote action command expired".into(),
            ));
        }
        if !req.nonce.is_empty() {
            let mut cache = self
                .seen_nonces
                .lock()
                .map_err(|_| SynkroError::Security("replay cache poisoned".into()))?;
            cache.retain(|_, exp| *exp >= now_ms);
            if cache.contains_key(&req.nonce) {
                return Err(SynkroError::Security(
                    "replayed remote action nonce rejected".into(),
                ));
            }
            let exp = if req.expires_at_ms > 0 {
                req.expires_at_ms
            } else {
                now_ms + ACTION_EXPIRY_WINDOW_MS
            };
            cache.insert(req.nonce.clone(), exp);
        }
        Ok(())
    }

    /// Sends a typed remote action request to a connected peer and awaits its response.
    pub async fn send_remote_action(
        &self,
        peer_id: &DeviceId,
        action_type: &str,
        target_arg: &str,
    ) -> Result<(bool, String)> {
        let _ = required_capability(action_type)?;
        validate_action_args(action_type, target_arg)?;
        let request_id = Uuid::new_v4().to_string();
        let nonce = Uuid::new_v4().to_string();
        let expires_at_ms = now_unix_millis() + ACTION_EXPIRY_WINDOW_MS;

        let _ = self.storage.record_audit_event(
            "remote_action_sent",
            Some(peer_id),
            &format!("action={action_type} arg={target_arg} request_id={request_id}"),
        );

        let resp = self
            .node
            .send_request(
                peer_id,
                v1::envelope::Payload::RemoteActionRequest(v1::RemoteActionRequest {
                    request_id: request_id.clone(),
                    action_type: action_type.to_string(),
                    target_arg: target_arg.to_string(),
                    nonce,
                    expires_at_ms,
                }),
            )
            .await?;

        match resp {
            v1::envelope::Payload::RemoteActionResponse(r) => {
                self.events.publish(NodeEvent::RemoteActionCompleted {
                    request_id: r.request_id.clone(),
                    peer_device_id: peer_id.clone(),
                    action_type: action_type.to_string(),
                    ok: r.ok,
                    message: r.message.clone(),
                });
                Ok((r.ok, r.message))
            }
            _ => Err(SynkroError::Protocol(
                "expected RemoteActionResponse".into(),
            )),
        }
    }

    /// Handles an incoming `RemoteActionRequest` from a peer, enforcing Synkro Guard checks.
    pub async fn handle_request(
        &self,
        peer_id: &DeviceId,
        req: v1::RemoteActionRequest,
    ) -> Result<v1::RemoteActionResponse> {
        if let Err(e) = self.verify_replay_and_expiry(&req) {
            let _ = self.storage.record_audit_event(
                "remote_action_denied",
                Some(peer_id),
                &format!("action={} reason={e}", req.action_type),
            );
            return Err(e);
        }

        let cap = required_capability(&req.action_type)?;
        if let Err(e) = self.security.authorize(peer_id, cap) {
            let _ = self.storage.record_audit_event(
                "remote_action_denied",
                Some(peer_id),
                &format!("action={} cap={} reason={e}", req.action_type, cap),
            );
            return Err(e);
        }
        if let Err(e) = validate_action_args(&req.action_type, &req.target_arg) {
            let _ = self.storage.record_audit_event(
                "remote_action_denied",
                Some(peer_id),
                &format!("action={} reason={e}", req.action_type),
            );
            return Err(e);
        }

        self.events.publish(NodeEvent::RemoteActionRequested {
            request_id: req.request_id.clone(),
            peer_device_id: peer_id.clone(),
            action_type: req.action_type.clone(),
            target_arg: req.target_arg.clone(),
        });

        let exec_opt = self.executor.read().ok().and_then(|g| g.clone());
        let (ok, message) = match exec_opt {
            Some(exec) => match exec.execute(&req.action_type, &req.target_arg) {
                Ok(msg) => (true, msg),
                Err(e) => (false, e.to_string()),
            },
            None => (true, format!("dispatched {} to host", req.action_type)),
        };

        let _ = self.storage.record_audit_event(
            "remote_action_executed",
            Some(peer_id),
            &format!(
                "action={} cap={} arg={} ok={} msg={}",
                req.action_type, cap, req.target_arg, ok, message
            ),
        );

        Ok(v1::RemoteActionResponse {
            request_id: req.request_id,
            ok,
            message,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_blocks_arbitrary_shell_commands() {
        assert!(validate_action_args("apps.launch", "browser").is_ok());
        assert!(validate_action_args("apps.launch", "desktop:org.kde.dolphin").is_ok());
        assert!(validate_action_args("apps.launch", "rm -rf /").is_err());
        assert!(validate_action_args("shell.exec", "whoami").is_err());
        assert!(validate_action_args("system.lock", "lock").is_ok());
        assert!(validate_action_args("system.power", "wol:AA:BB:CC:DD:EE:FF").is_ok());
        assert!(validate_action_args("system.power", "wol:invalid").is_err());
        assert!(validate_action_args("media.control", "play_pause").is_ok());
        assert!(validate_action_args("media.control", "seek:15").is_ok());
        assert!(validate_action_args("media.volume", "75").is_ok());
        assert!(validate_action_args("media.volume", "mic:80").is_ok());
        assert!(validate_action_args("media.volume", "stream:alarm:90").is_ok());
        assert!(validate_action_args("media.volume", "150").is_err());
        assert!(validate_action_args("workspace.control", "desktop:next").is_ok());
        assert!(validate_action_args("device.settings", "dnd:on").is_ok());
        assert!(validate_action_args("device.settings", "night_light:toggle").is_ok());
        assert!(validate_action_args("input.control", "slide:next").is_ok());
        assert!(validate_action_args("device.alert", "ring_max").is_ok());
        assert!(validate_action_args("notifications.control", "dismiss_all").is_ok());
        assert!(validate_action_args("telecom.control", "silence_ringer").is_ok());
        assert!(validate_action_args("telecom.control", "dial:+15551234").is_ok());
        assert!(validate_action_args("system.privileged", "wifi:on").is_ok());
        assert!(validate_action_args("system.privileged", "rm -rf /").is_err());
        assert!(required_capability("system.privileged").unwrap() == Capability::SystemPrivileged);
        assert!(!Capability::standard_pairing_set().contains(&Capability::SystemPrivileged));
    }
}
