use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_REL: u16 = 0x02;

const SYN_REPORT: u16 = 0x00;

const REL_X: u16 = 0x00;
const REL_Y: u16 = 0x01;
const REL_HWHEEL: u16 = 0x06;
const REL_WHEEL: u16 = 0x08;

pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_MIDDLE: u16 = 0x112;

// Linux evdev keycodes
const KEY_ESC: u16 = 1;
const KEY_1: u16 = 2;
const KEY_2: u16 = 3;
const KEY_3: u16 = 4;
const KEY_4: u16 = 5;
const KEY_5: u16 = 6;
const KEY_6: u16 = 7;
const KEY_7: u16 = 8;
const KEY_8: u16 = 9;
const KEY_9: u16 = 10;
const KEY_0: u16 = 11;
const KEY_MINUS: u16 = 12;
const KEY_EQUAL: u16 = 13;
const KEY_BACKSPACE: u16 = 14;
const KEY_TAB: u16 = 15;
const KEY_Q: u16 = 16;
const KEY_W: u16 = 17;
const KEY_E: u16 = 18;
const KEY_R: u16 = 19;
const KEY_T: u16 = 20;
const KEY_Y: u16 = 21;
const KEY_U: u16 = 22;
const KEY_I: u16 = 23;
const KEY_O: u16 = 24;
const KEY_P: u16 = 25;
const KEY_LEFTBRACE: u16 = 26;
const KEY_RIGHTBRACE: u16 = 27;
const KEY_ENTER: u16 = 28;
const KEY_LEFTCTRL: u16 = 29;
const KEY_A: u16 = 30;
const KEY_S: u16 = 31;
const KEY_D: u16 = 32;
const KEY_F: u16 = 33;
const KEY_G: u16 = 34;
const KEY_H: u16 = 35;
const KEY_J: u16 = 36;
const KEY_K: u16 = 37;
const KEY_L: u16 = 38;
const KEY_SEMICOLON: u16 = 39;
const KEY_APOSTROPHE: u16 = 40;
const KEY_GRAVE: u16 = 41;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_BACKSLASH: u16 = 43;
const KEY_Z: u16 = 44;
const KEY_X: u16 = 45;
const KEY_C: u16 = 46;
const KEY_V: u16 = 47;
const KEY_B: u16 = 48;
const KEY_N: u16 = 49;
const KEY_M: u16 = 50;
const KEY_COMMA: u16 = 51;
const KEY_DOT: u16 = 52;
const KEY_SLASH: u16 = 53;
const KEY_LEFTALT: u16 = 56;
const KEY_SPACE: u16 = 57;
const KEY_F1: u16 = 59;
const KEY_F2: u16 = 60;
const KEY_F3: u16 = 61;
const KEY_F4: u16 = 62;
const KEY_F5: u16 = 63;
const KEY_F6: u16 = 64;
const KEY_F7: u16 = 65;
const KEY_F8: u16 = 66;
const KEY_F9: u16 = 67;
const KEY_F10: u16 = 68;
const KEY_F11: u16 = 87;
const KEY_F12: u16 = 88;
const KEY_HOME: u16 = 102;
const KEY_UP: u16 = 103;
const KEY_PAGEUP: u16 = 104;
const KEY_LEFT: u16 = 105;
const KEY_RIGHT: u16 = 106;
const KEY_END: u16 = 107;
const KEY_DOWN: u16 = 108;
const KEY_PAGEDOWN: u16 = 109;
const KEY_DELETE: u16 = 111;
const KEY_MUTE: u16 = 113;
const KEY_VOLUMEDOWN: u16 = 114;
const KEY_VOLUMEUP: u16 = 115;
const KEY_LEFTMETA: u16 = 125;
const KEY_NEXTSONG: u16 = 163;
const KEY_PLAYPAUSE: u16 = 164;
const KEY_PREVIOUSSONG: u16 = 165;
const KEY_STOPCD: u16 = 166;

// ioctl numbers for Linux uinput
const UI_SET_EVBIT: libc::c_ulong = 0x40045564;
const UI_SET_KEYBIT: libc::c_ulong = 0x40045565;
const UI_SET_RELBIT: libc::c_ulong = 0x40045566;
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;

#[repr(C)]
struct UinputUserDev {
    name: [u8; 80],
    id_bustype: u16,
    id_vendor: u16,
    id_product: u16,
    id_version: u16,
    ff_effects_max: u32,
    absmax: [i32; 64],
    absmin: [i32; 64],
    absfuzz: [i32; 64],
    absflat: [i32; 64],
}

#[repr(C)]
struct InputEvent {
    tv_sec: libc::time_t,
    tv_usec: libc::suseconds_t,
    type_: u16,
    code: u16,
    value: i32,
}

pub struct VirtualInput {
    mouse: Mutex<File>,
    keyboard: Mutex<File>,
}

impl VirtualInput {
    fn create_device(name: &[u8], setup: impl FnOnce(libc::c_int) -> bool) -> Option<File> {
        let mut file = OpenOptions::new().write(true).open("/dev/uinput").ok()?;
        let fd = file.as_raw_fd();
        if !setup(fd) {
            return None;
        }
        let mut dev = UinputUserDev {
            name: [0; 80],
            id_bustype: 0x03, // BUS_USB
            id_vendor: 0x1234,
            id_product: 0x5678,
            id_version: 1,
            ff_effects_max: 0,
            absmax: [0; 64],
            absmin: [0; 64],
            absfuzz: [0; 64],
            absflat: [0; 64],
        };
        let len = name.len().min(79);
        dev.name[..len].copy_from_slice(&name[..len]);

        let dev_bytes = unsafe {
            std::slice::from_raw_parts(
                (&dev as *const UinputUserDev) as *const u8,
                std::mem::size_of::<UinputUserDev>(),
            )
        };
        if file.write_all(dev_bytes).is_err() {
            return None;
        }
        unsafe {
            if libc::ioctl(fd, UI_DEV_CREATE) < 0 {
                return None;
            }
        }
        Some(file)
    }

    pub fn open() -> Option<Self> {
        let mouse = Self::create_device(b"SYNKRO Virtual Mouse", |fd| unsafe {
            if libc::ioctl(fd, UI_SET_EVBIT, EV_KEY as libc::c_int) < 0 {
                return false;
            }
            if libc::ioctl(fd, UI_SET_EVBIT, EV_REL as libc::c_int) < 0 {
                return false;
            }
            for rel in [REL_X, REL_Y, REL_WHEEL, REL_HWHEEL] {
                if libc::ioctl(fd, UI_SET_RELBIT, rel as libc::c_int) < 0 {
                    return false;
                }
            }
            for btn in [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE] {
                if libc::ioctl(fd, UI_SET_KEYBIT, btn as libc::c_int) < 0 {
                    return false;
                }
            }
            true
        })?;

        let keyboard = Self::create_device(b"SYNKRO Virtual Keyboard", |fd| unsafe {
            if libc::ioctl(fd, UI_SET_EVBIT, EV_KEY as libc::c_int) < 0 {
                return false;
            }
            for code in 1..=127u16 {
                let _ = libc::ioctl(fd, UI_SET_KEYBIT, code as libc::c_int);
            }
            for code in [KEY_NEXTSONG, KEY_PLAYPAUSE, KEY_PREVIOUSSONG, KEY_STOPCD] {
                let _ = libc::ioctl(fd, UI_SET_KEYBIT, code as libc::c_int);
            }
            true
        })?;

        // Give udev/compositor a brief moment to register the virtual input devices
        thread::sleep(Duration::from_millis(80));
        Some(Self {
            mouse: Mutex::new(mouse),
            keyboard: Mutex::new(keyboard),
        })
    }

    fn emit_mouse(&self, type_: u16, code: u16, value: i32) -> bool {
        let Ok(mut f) = self.mouse.lock() else {
            return false;
        };
        Self::write_event(&mut f, type_, code, value)
            && Self::write_event(&mut f, EV_SYN, SYN_REPORT, 0)
    }

    fn write_event(f: &mut File, type_: u16, code: u16, value: i32) -> bool {
        let ev = InputEvent {
            tv_sec: 0,
            tv_usec: 0,
            type_,
            code,
            value,
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&ev as *const InputEvent) as *const u8,
                std::mem::size_of::<InputEvent>(),
            )
        };
        f.write_all(bytes).is_ok()
    }

    pub fn move_rel(&self, dx: i32, dy: i32) -> bool {
        let Ok(mut f) = self.mouse.lock() else {
            return false;
        };
        let mut ok = true;
        if dx != 0 {
            ok &= Self::write_event(&mut f, EV_REL, REL_X, dx);
        }
        if dy != 0 {
            ok &= Self::write_event(&mut f, EV_REL, REL_Y, dy);
        }
        ok && Self::write_event(&mut f, EV_SYN, SYN_REPORT, 0)
    }

    pub fn click(&self, button: u16, double: bool) -> bool {
        let count = if double { 2 } else { 1 };
        for i in 0..count {
            if !self.emit_mouse(EV_KEY, button, 1) || !self.emit_mouse(EV_KEY, button, 0) {
                return false;
            }
            if double && i == 0 {
                thread::sleep(Duration::from_millis(40));
            }
        }
        true
    }

    pub fn scroll(&self, direction: &str) -> bool {
        match direction {
            "up" => self.emit_mouse(EV_REL, REL_WHEEL, 1),
            "down" => self.emit_mouse(EV_REL, REL_WHEEL, -1),
            "left" => self.emit_mouse(EV_REL, REL_HWHEEL, -1),
            "right" => self.emit_mouse(EV_REL, REL_HWHEEL, 1),
            _ => self.emit_mouse(EV_REL, REL_WHEEL, -1),
        }
    }

    pub fn key_tap(&self, code: u16, shift: bool) -> bool {
        let Ok(mut f) = self.keyboard.lock() else {
            return false;
        };
        let mut ok = true;
        if shift {
            ok &= Self::write_event(&mut f, EV_KEY, KEY_LEFTSHIFT, 1);
            ok &= Self::write_event(&mut f, EV_SYN, SYN_REPORT, 0);
        }
        ok &= Self::write_event(&mut f, EV_KEY, code, 1);
        ok &= Self::write_event(&mut f, EV_SYN, SYN_REPORT, 0);
        ok &= Self::write_event(&mut f, EV_KEY, code, 0);
        ok &= Self::write_event(&mut f, EV_SYN, SYN_REPORT, 0);
        if shift {
            ok &= Self::write_event(&mut f, EV_KEY, KEY_LEFTSHIFT, 0);
            ok &= Self::write_event(&mut f, EV_SYN, SYN_REPORT, 0);
        }
        ok
    }

    pub fn key_press_name(&self, name: &str) -> bool {
        if let Some(code) = map_key_name(name) {
            return self.key_tap(code, false);
        }
        false
    }

    pub fn type_text(&self, text: &str) -> bool {
        for ch in text.chars() {
            if let Some((code, shift)) = map_char(ch) {
                if !self.key_tap(code, shift) {
                    return false;
                }
            }
        }
        true
    }
}

impl Drop for VirtualInput {
    fn drop(&mut self) {
        if let Ok(f) = self.mouse.lock() {
            unsafe {
                let _ = libc::ioctl(f.as_raw_fd(), UI_DEV_DESTROY);
            }
        }
        if let Ok(f) = self.keyboard.lock() {
            unsafe {
                let _ = libc::ioctl(f.as_raw_fd(), UI_DEV_DESTROY);
            }
        }
    }
}

fn map_key_name(name: &str) -> Option<u16> {
    let lower = name.trim().to_ascii_lowercase();
    match lower.as_str() {
        "return" | "enter" => Some(KEY_ENTER),
        "backspace" => Some(KEY_BACKSPACE),
        "escape" | "esc" => Some(KEY_ESC),
        "tab" => Some(KEY_TAB),
        "space" => Some(KEY_SPACE),
        "up" => Some(KEY_UP),
        "down" => Some(KEY_DOWN),
        "left" => Some(KEY_LEFT),
        "right" => Some(KEY_RIGHT),
        "home" => Some(KEY_HOME),
        "end" => Some(KEY_END),
        "page_up" | "prior" => Some(KEY_PAGEUP),
        "page_down" | "next" => Some(KEY_PAGEDOWN),
        "delete" => Some(KEY_DELETE),
        "super_l" | "meta_l" | "super" => Some(KEY_LEFTMETA),
        "control_l" | "ctrl" => Some(KEY_LEFTCTRL),
        "alt_l" | "alt" => Some(KEY_LEFTALT),
        "f1" => Some(KEY_F1),
        "f2" => Some(KEY_F2),
        "f3" => Some(KEY_F3),
        "f4" => Some(KEY_F4),
        "f5" => Some(KEY_F5),
        "f6" => Some(KEY_F6),
        "f7" => Some(KEY_F7),
        "f8" => Some(KEY_F8),
        "f9" => Some(KEY_F9),
        "f10" => Some(KEY_F10),
        "f11" => Some(KEY_F11),
        "f12" => Some(KEY_F12),
        "xf86audioplay" | "xf86audiopause" => Some(KEY_PLAYPAUSE),
        "xf86audionext" => Some(KEY_NEXTSONG),
        "xf86audioprev" => Some(KEY_PREVIOUSSONG),
        "xf86audiostop" => Some(KEY_STOPCD),
        "xf86audioraisevolume" => Some(KEY_VOLUMEUP),
        "xf86audiolowervolume" => Some(KEY_VOLUMEDOWN),
        "xf86audiomute" => Some(KEY_MUTE),
        s if s.chars().count() == 1 => {
            map_char(s.chars().next()?).map(|(code, _)| code)
        }
        _ => None,
    }
}

fn map_char(ch: char) -> Option<(u16, bool)> {
    match ch {
        'a' => Some((KEY_A, false)),
        'b' => Some((KEY_B, false)),
        'c' => Some((KEY_C, false)),
        'd' => Some((KEY_D, false)),
        'e' => Some((KEY_E, false)),
        'f' => Some((KEY_F, false)),
        'g' => Some((KEY_G, false)),
        'h' => Some((KEY_H, false)),
        'i' => Some((KEY_I, false)),
        'j' => Some((KEY_J, false)),
        'k' => Some((KEY_K, false)),
        'l' => Some((KEY_L, false)),
        'm' => Some((KEY_M, false)),
        'n' => Some((KEY_N, false)),
        'o' => Some((KEY_O, false)),
        'p' => Some((KEY_P, false)),
        'q' => Some((KEY_Q, false)),
        'r' => Some((KEY_R, false)),
        's' => Some((KEY_S, false)),
        't' => Some((KEY_T, false)),
        'u' => Some((KEY_U, false)),
        'v' => Some((KEY_V, false)),
        'w' => Some((KEY_W, false)),
        'x' => Some((KEY_X, false)),
        'y' => Some((KEY_Y, false)),
        'z' => Some((KEY_Z, false)),
        'A'..='Z' => map_char(ch.to_ascii_lowercase()).map(|(c, _)| (c, true)),
        '1' => Some((KEY_1, false)),
        '2' => Some((KEY_2, false)),
        '3' => Some((KEY_3, false)),
        '4' => Some((KEY_4, false)),
        '5' => Some((KEY_5, false)),
        '6' => Some((KEY_6, false)),
        '7' => Some((KEY_7, false)),
        '8' => Some((KEY_8, false)),
        '9' => Some((KEY_9, false)),
        '0' => Some((KEY_0, false)),
        '!' => Some((KEY_1, true)),
        '@' => Some((KEY_2, true)),
        '#' => Some((KEY_3, true)),
        '$' => Some((KEY_4, true)),
        '%' => Some((KEY_5, true)),
        '^' => Some((KEY_6, true)),
        '&' => Some((KEY_7, true)),
        '*' => Some((KEY_8, true)),
        '(' => Some((KEY_9, true)),
        ')' => Some((KEY_0, true)),
        '-' => Some((KEY_MINUS, false)),
        '_' => Some((KEY_MINUS, true)),
        '=' => Some((KEY_EQUAL, false)),
        '+' => Some((KEY_EQUAL, true)),
        '[' => Some((KEY_LEFTBRACE, false)),
        '{' => Some((KEY_LEFTBRACE, true)),
        ']' => Some((KEY_RIGHTBRACE, false)),
        '}' => Some((KEY_RIGHTBRACE, true)),
        ';' => Some((KEY_SEMICOLON, false)),
        ':' => Some((KEY_SEMICOLON, true)),
        '\'' => Some((KEY_APOSTROPHE, false)),
        '"' => Some((KEY_APOSTROPHE, true)),
        '`' => Some((KEY_GRAVE, false)),
        '~' => Some((KEY_GRAVE, true)),
        '\\' => Some((KEY_BACKSLASH, false)),
        '|' => Some((KEY_BACKSLASH, true)),
        ',' => Some((KEY_COMMA, false)),
        '<' => Some((KEY_COMMA, true)),
        '.' => Some((KEY_DOT, false)),
        '>' => Some((KEY_DOT, true)),
        '/' => Some((KEY_SLASH, false)),
        '?' => Some((KEY_SLASH, true)),
        ' ' => Some((KEY_SPACE, false)),
        '\n' => Some((KEY_ENTER, false)),
        '\t' => Some((KEY_TAB, false)),
        _ => None,
    }
}
