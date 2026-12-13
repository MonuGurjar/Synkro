use std::mem::size_of;
use std::process::Command;
use synkro_control::RemoteActionExecutor;
use synkro_core::{Result, SynkroError};

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;

const MOUSEEVENTF_MOVE: u32 = 0x0001;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
const MOUSEEVENTF_WHEEL: u32 = 0x0800;
const MOUSEEVENTF_HWHEEL: u32 = 0x01000;

const KEYEVENTF_KEYUP: u32 = 0x0002;
const KEYEVENTF_UNICODE: u32 = 0x0004;

const VK_BACK: u16 = 0x08;
const VK_TAB: u16 = 0x09;
const VK_RETURN: u16 = 0x0D;
const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_ESCAPE: u16 = 0x1B;
const VK_SPACE: u16 = 0x20;
const VK_PRIOR: u16 = 0x21;
const VK_NEXT: u16 = 0x22;
const VK_END: u16 = 0x23;
const VK_HOME: u16 = 0x24;
const VK_LEFT: u16 = 0x25;
const VK_UP: u16 = 0x26;
const VK_RIGHT: u16 = 0x27;
const VK_DOWN: u16 = 0x28;
const VK_DELETE: u16 = 0x2E;
const VK_LWIN: u16 = 0x5B;
const VK_F1: u16 = 0x70;
const VK_VOLUME_MUTE: u16 = 0xAD;
const VK_VOLUME_DOWN: u16 = 0xAE;
const VK_VOLUME_UP: u16 = 0xAF;
const VK_MEDIA_NEXT_TRACK: u16 = 0xB0;
const VK_MEDIA_PREV_TRACK: u16 = 0xB1;
const VK_MEDIA_STOP: u16 = 0xB2;
const VK_MEDIA_PLAY_PAUSE: u16 = 0xB3;

#[repr(C)]
#[derive(Copy, Clone)]
struct MOUSEINPUT {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct KEYBDINPUT {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
union INPUT_UNION {
    mi: MOUSEINPUT,
    ki: KEYBDINPUT,
    _pad: [u64; 4],
}

#[repr(C)]
struct INPUT {
    r#type: u32,
    u: INPUT_UNION,
}

#[link(name = "user32")]
extern "system" {
    fn SendInput(c_inputs: u32, p_inputs: *const INPUT, cb_size: i32) -> u32;
    fn LockWorkStation() -> i32;
    fn VkKeyScanW(ch: u16) -> i16;
}

fn send_mouse(dx: i32, dy: i32, mouse_data: u32, flags: u32) {
    let inp = INPUT {
        r#type: INPUT_MOUSE,
        u: INPUT_UNION {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouse_data,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &inp, size_of::<INPUT>() as i32);
    }
}

fn send_vk(vk: u16, flags: u32) {
    let inp = INPUT {
        r#type: INPUT_KEYBOARD,
        u: INPUT_UNION {
            ki: KEYBDINPUT {
                w_vk: vk,
                w_scan: 0,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &inp, size_of::<INPUT>() as i32);
    }
}

fn tap_vk(vk: u16) {
    send_vk(vk, 0);
    send_vk(vk, KEYEVENTF_KEYUP);
}

fn send_combo(vks: &[u16]) {
    for &vk in vks {
        send_vk(vk, 0);
    }
    for &vk in vks.iter().rev() {
        send_vk(vk, KEYEVENTF_KEYUP);
    }
}

fn type_unicode_text(text: &str) {
    for unit in text.encode_utf16() {
        let down = INPUT {
            r#type: INPUT_KEYBOARD,
            u: INPUT_UNION {
                ki: KEYBDINPUT {
                    w_vk: 0,
                    w_scan: unit,
                    dw_flags: KEYEVENTF_UNICODE,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        let up = INPUT {
            r#type: INPUT_KEYBOARD,
            u: INPUT_UNION {
                ki: KEYBDINPUT {
                    w_vk: 0,
                    w_scan: unit,
                    dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe {
            SendInput(1, &down, size_of::<INPUT>() as i32);
            SendInput(1, &up, size_of::<INPUT>() as i32);
        }
    }
}

fn map_vk(name: &str) -> Option<u16> {
    match name.trim().to_ascii_lowercase().as_str() {
        "return" | "enter" => Some(VK_RETURN),
        "backspace" => Some(VK_BACK),
        "escape" | "esc" => Some(VK_ESCAPE),
        "tab" => Some(VK_TAB),
        "space" => Some(VK_SPACE),
        "up" => Some(VK_UP),
        "down" => Some(VK_DOWN),
        "left" => Some(VK_LEFT),
        "right" => Some(VK_RIGHT),
        "home" => Some(VK_HOME),
        "end" => Some(VK_END),
        "page_up" | "prior" => Some(VK_PRIOR),
        "page_down" | "next" => Some(VK_NEXT),
        "delete" => Some(VK_DELETE),
        "super_l" | "meta_l" | "super" => Some(VK_LWIN),
        "control_l" | "ctrl" => Some(VK_CONTROL),
        "alt_l" | "alt" => Some(VK_MENU),
        "f1" => Some(VK_F1),
        "f2" => Some(VK_F1 + 1),
        "f3" => Some(VK_F1 + 2),
        "f4" => Some(VK_F1 + 3),
        "f5" => Some(VK_F1 + 4),
        "f6" => Some(VK_F1 + 5),
        "f7" => Some(VK_F1 + 6),
        "f8" => Some(VK_F1 + 7),
        "f9" => Some(VK_F1 + 8),
        "f10" => Some(VK_F1 + 9),
        "f11" => Some(VK_F1 + 10),
        "f12" => Some(VK_F1 + 11),
        "xf86audioplay" | "xf86audiopause" => Some(VK_MEDIA_PLAY_PAUSE),
        "xf86audionext" => Some(VK_MEDIA_NEXT_TRACK),
        "xf86audioprev" => Some(VK_MEDIA_PREV_TRACK),
        "xf86audiostop" => Some(VK_MEDIA_STOP),
        "xf86audioraisevolume" => Some(VK_VOLUME_UP),
        "xf86audiolowervolume" => Some(VK_VOLUME_DOWN),
        "xf86audiomute" => Some(VK_VOLUME_MUTE),
        s if s.chars().count() == 1 => {
            let ch = s.chars().next()? as u16;
            let res = unsafe { VkKeyScanW(ch) };
            if res == -1 {
                None
            } else {
                Some((res & 0xFF) as u16)
            }
        }
        _ => None,
    }
}

pub struct WindowsControlExecutor;

impl WindowsControlExecutor {
    pub fn new() -> Self {
        Self
    }
}

impl RemoteActionExecutor for WindowsControlExecutor {
    fn execute(&self, action_type: &str, target_arg: &str) -> Result<String> {
        let arg = target_arg.trim();
        match action_type {
            "system.lock" => {
                if arg == "unlock" {
                    return Ok("unlock requested".into());
                }
                let ok = unsafe { LockWorkStation() } != 0;
                if ok {
                    Ok("Windows workstation locked".into())
                } else {
                    Err(SynkroError::Network("LockWorkStation failed".into()))
                }
            }
            "system.power" => match arg {
                "reboot" => {
                    let _ = Command::new("shutdown").args(["/r", "/t", "0"]).spawn();
                    Ok("reboot requested".into())
                }
                "shutdown" => {
                    let _ = Command::new("shutdown").args(["/s", "/t", "0"]).spawn();
                    Ok("shutdown requested".into())
                }
                "hibernate" => {
                    let _ = Command::new("shutdown").args(["/h"]).spawn();
                    Ok("hibernate requested".into())
                }
                "wake" => {
                    tap_vk(VK_SHIFT);
                    Ok("wake signal sent".into())
                }
                _ => {
                    let _ = Command::new("rundll32.exe")
                        .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                        .spawn();
                    Ok("suspend requested".into())
                }
            },
            "system.brightness" => {
                let pct = match arg {
                    "up" => 85,
                    "down" => 35,
                    v => v.parse::<u32>().unwrap_or(70).clamp(5, 100),
                };
                let script = format!(
                    "(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods).WmiSetBrightness(1,{pct})"
                );
                let _ = Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
                    .spawn();
                Ok(format!("brightness set to {pct}%"))
            }
            "system.night_light" => {
                let _ = Command::new("cmd")
                    .args(["/c", "start", "", "ms-settings:nightlight"])
                    .spawn();
                Ok("opened Windows Night Light settings".into())
            }
            "device.settings" => {
                if arg.starts_with("night_light") {
                    let _ = Command::new("cmd")
                        .args(["/c", "start", "", "ms-settings:nightlight"])
                        .spawn();
                    Ok("opened Windows Night Light settings".into())
                } else if arg.starts_with("dnd") {
                    let _ = Command::new("cmd")
                        .args(["/c", "start", "", "ms-settings:quiethours"])
                        .spawn();
                    Ok("opened Windows Focus / DND settings".into())
                } else {
                    let _ = Command::new("cmd")
                        .args(["/c", "start", "", "ms-settings:"])
                        .spawn();
                    Ok("opened Windows Settings".into())
                }
            }
            "workspace.switch" | "workspace.control" => {
                match arg {
                    "prev" | "left" | "desktop:prev" => {
                        send_combo(&[VK_CONTROL, VK_LWIN, VK_LEFT])
                    }
                    "next" | "right" | "desktop:next" => {
                        send_combo(&[VK_CONTROL, VK_LWIN, VK_RIGHT])
                    }
                    _ => send_combo(&[VK_LWIN, VK_TAB]),
                }
                Ok(format!("switched Windows desktop ({arg})"))
            }
            "input.control" => {
                match arg {
                    "slide:prev" => tap_vk(VK_LEFT),
                    "slide:next" => tap_vk(VK_RIGHT),
                    _ => {}
                }
                Ok(format!("input control {arg}"))
            }
            "system.screenshot" => {
                send_combo(&[VK_LWIN, VK_SHIFT, 0x53]); // Win + Shift + S
                Ok("Windows Snipping Tool triggered".into())
            }
            "device.read" => {
                let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows-PC".into());
                Ok(format!("host={name} os=windows"))
            }
            "media.control" => {
                match arg {
                    "play" | "pause" | "play_pause" => tap_vk(VK_MEDIA_PLAY_PAUSE),
                    "next" => tap_vk(VK_MEDIA_NEXT_TRACK),
                    "previous" => tap_vk(VK_MEDIA_PREV_TRACK),
                    "stop" => tap_vk(VK_MEDIA_STOP),
                    _ => tap_vk(VK_MEDIA_PLAY_PAUSE),
                }
                Ok(format!("media {arg} dispatched"))
            }
            "media.volume" => {
                match arg {
                    "up" => tap_vk(VK_VOLUME_UP),
                    "down" => tap_vk(VK_VOLUME_DOWN),
                    "mute" => tap_vk(VK_VOLUME_MUTE),
                    pct => {
                        let p = pct.parse::<f32>().unwrap_or(50.0).clamp(0.0, 100.0) / 100.0;
                        let ps = format!(
                            "Add-Type -TypeDefinition 'using System.Runtime.InteropServices; [Guid(\"5CDF2C82-841E-4546-9722-0CF74078229A\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IAudioEndpointVolume {{ int _0(); int _1(); int _2(); int _3(); int SetMasterVolumeLevelScalar(float fLevel, System.Guid pguidEventContext); }}; [Guid(\"D666063F-1587-4E43-81F1-B948E807363F\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IMMDevice {{ int Activate(ref System.Guid iid, int dwClsCtx, System.IntPtr pActivationParams, [MarshalAs(UnmanagedType.IUnknown)] out object ppInterface); }}; [Guid(\"A95664D2-9614-4F35-A746-DE8DB63617E6\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IMMDeviceEnumerator {{ int _0(); int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice ppEndpoint); }}; [ComImport, Guid(\"BCDE0395-E52F-467C-8E3D-C4579291692E\")] class MMDeviceEnumerator {{}} public class Vol {{ public static void Set(float v) {{ var e = (IMMDeviceEnumerator)(new MMDeviceEnumerator()); IMMDevice d; e.GetDefaultAudioEndpoint(0, 1, out d); var g = typeof(IAudioEndpointVolume).GUID; object o; d.Activate(ref g, 23, System.IntPtr.Zero, out o); ((IAudioEndpointVolume)o).SetMasterVolumeLevelScalar(v, System.Guid.Empty); }} }}'; [Vol]::Set({p:.2})"
                        );
                        let _ = Command::new("powershell")
                            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                            .spawn();
                    }
                }
                Ok(format!("volume {arg} applied"))
            }
            "input.mouse_move" => {
                let parts: Vec<&str> = arg.split(',').collect();
                let dx = parts.first().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
                let dy = parts.get(1).and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
                send_mouse(dx, dy, 0, MOUSEEVENTF_MOVE);
                Ok(format!("mouse moved ({dx}, {dy})"))
            }
            "input.mouse_click" => {
                match arg {
                    "right" => {
                        send_mouse(0, 0, 0, MOUSEEVENTF_RIGHTDOWN);
                        send_mouse(0, 0, 0, MOUSEEVENTF_RIGHTUP);
                    }
                    "middle" => {
                        send_mouse(0, 0, 0, MOUSEEVENTF_MIDDLEDOWN);
                        send_mouse(0, 0, 0, MOUSEEVENTF_MIDDLEUP);
                    }
                    "double" => {
                        for _ in 0..2 {
                            send_mouse(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
                            send_mouse(0, 0, 0, MOUSEEVENTF_LEFTUP);
                        }
                    }
                    _ => {
                        send_mouse(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
                        send_mouse(0, 0, 0, MOUSEEVENTF_LEFTUP);
                    }
                }
                Ok(format!("mouse click {arg}"))
            }
            "input.mouse_scroll" => {
                match arg {
                    "up" => send_mouse(0, 0, 120, MOUSEEVENTF_WHEEL),
                    "down" => send_mouse(0, 0, (-120i32) as u32, MOUSEEVENTF_WHEEL),
                    "left" => send_mouse(0, 0, (-120i32) as u32, MOUSEEVENTF_HWHEEL),
                    "right" => send_mouse(0, 0, 120, MOUSEEVENTF_HWHEEL),
                    _ => send_mouse(0, 0, (-120i32) as u32, MOUSEEVENTF_WHEEL),
                }
                Ok(format!("mouse scroll {arg}"))
            }
            "input.key_text" => {
                type_unicode_text(target_arg);
                Ok("text typed".into())
            }
            "input.key_press" => {
                if let Some(vk) = map_vk(arg) {
                    tap_vk(vk);
                }
                Ok(format!("key {arg} pressed"))
            }
            "apps.launch" => {
                match arg {
                    "browser" => {
                        let _ = Command::new("cmd")
                            .args(["/c", "start", "", "https://www.google.com"])
                            .spawn();
                    }
                    "files" => {
                        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
                        let _ = Command::new("explorer.exe").arg(home).spawn();
                    }
                    "terminal" => {
                        let _ = Command::new("wt.exe")
                            .spawn()
                            .or_else(|_| Command::new("cmd.exe").args(["/c", "start", "cmd"]).spawn());
                    }
                    "calculator" => {
                        let _ = Command::new("calc.exe").spawn();
                    }
                    "settings" => {
                        let _ = Command::new("cmd").args(["/c", "start", "", "ms-settings:"]).spawn();
                    }
                    "music" => {
                        let _ = Command::new("cmd")
                            .args(["/c", "start", "", "https://music.youtube.com"])
                            .spawn();
                    }
                    "editor" => {
                        let _ = Command::new("notepad.exe").spawn();
                    }
                    other => {
                        let _ = Command::new("cmd").args(["/c", "start", "", other]).spawn();
                    }
                }
                Ok(format!("launched {arg}"))
            }
            "system.open_url" => {
                let _ = Command::new("cmd").args(["/c", "start", "", arg]).spawn();
                Ok(format!("opened url {arg}"))
            }
            "device.ring" => {
                let _ = Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-WindowStyle",
                        "Hidden",
                        "-Command",
                        "[System.Media.SystemSounds]::Exclamation.Play(); [console]::beep(1000, 350)",
                    ])
                    .spawn();
                Ok("Windows ring triggered".into())
            }
            _ => Err(SynkroError::Control(format!(
                "unsupported Windows action '{action_type}'"
            ))),
        }
    }
}
