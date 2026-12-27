// SPDX-License-Identifier: GPL-3.0-or-later
// Unified previous/next track controller for MPRIS media transport.
// Supports X/B (default), LT/RT (analog triggers with hysteresis), LB/RB, D-Pad Up/Down,
// custom PengVIn hotkey actions (keyboard default J/L, optional custom PadChord), and Disabled.
use crate::backend::{FOCUSED, PAUSED, POWERED, SELECTED, WHEEL, now};
use pengvin_mod::{
    Host,
    input::{
        PAD_B, PAD_DPAD_DOWN, PAD_DPAD_UP, PAD_LEFT_SHOULDER, PAD_RIGHT_SHOULDER, PAD_X,
        PadVendor, VK_0, VK_9, VK_A, VK_Z,
    },
};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering},
};

pub const CMD_NEXT: u8 = 1;
pub const CMD_PREV: u8 = 2;

pub const CAP_CONTROL: u8 = 1;
pub const CAP_PREV: u8 = 2;
pub const CAP_NEXT: u8 = 4;

pub const PAD_MODE_LABELS: [&str; 6] = [
    "X / B (Default)",
    "LT / RT",
    "LB / RB",
    "D-Pad Up / Down",
    "Custom Action Binding",
    "Disabled (Keyboard Only)",
];

const MODE_XB: u8 = 0;
const MODE_TRIGGERS: u8 = 1;
const MODE_BUMPERS: u8 = 2;
const MODE_DPAD: u8 = 3;
const MODE_CUSTOM: u8 = 4;
const MODE_DISABLED: u8 = 5;

const TRIGGER_PRESS: f32 = 0.55;
const TRIGGER_RELEASE: f32 = 0.30;
const DEBOUNCE_NS: u64 = 150_000_000;
const FLASH_NS: u64 = 180_000_000;
const LABEL_REFRESH_NS: u64 = 500_000_000;

static PAD_MODE: AtomicU8 = AtomicU8::new(MODE_XB);
static CAPS: AtomicU8 = AtomicU8::new(CAP_CONTROL | CAP_PREV | CAP_NEXT);
static PENDING_CMD: AtomicU8 = AtomicU8::new(0);
static PREV_ACTION_ID: AtomicU32 = AtomicU32::new(0);
static NEXT_ACTION_ID: AtomicU32 = AtomicU32::new(0);
static PAD_VENDOR: AtomicU8 = AtomicU8::new(0);
static LAST_FIRE_NS: AtomicU64 = AtomicU64::new(0);
static FLASH_PREV_UNTIL: AtomicU64 = AtomicU64::new(0);
static FLASH_NEXT_UNTIL: AtomicU64 = AtomicU64::new(0);

// Edge memory updated continuously so already-held triggers/buttons never fire when opening the wheel.
static PREV_BUTTONS: AtomicU32 = AtomicU32::new(0);
static PREV_LT: AtomicBool = AtomicBool::new(false);
static PREV_RT: AtomicBool = AtomicBool::new(false);

struct LabelCache {
    mode: u8,
    vendor: u8,
    updated_at: u64,
    prev: String,
    next: String,
}

static LABEL_CACHE: Mutex<LabelCache> = Mutex::new(LabelCache {
    mode: u8::MAX,
    vendor: u8::MAX,
    updated_at: 0,
    prev: String::new(),
    next: String::new(),
});

pub fn set_pad_mode(index: u32) {
    let clamped = index.min((PAD_MODE_LABELS.len() - 1) as u32) as u8;
    PAD_MODE.store(clamped, Ordering::Relaxed);
}

pub fn bind_actions(prev_id: u32, next_id: u32) {
    PREV_ACTION_ID.store(prev_id, Ordering::Relaxed);
    NEXT_ACTION_ID.store(next_id, Ordering::Relaxed);
}

pub fn set_caps(bits: u8) {
    CAPS.store(bits, Ordering::Relaxed);
}

pub fn caps() -> u8 {
    CAPS.load(Ordering::Relaxed)
}

pub fn set_pad_vendor(vendor: PadVendor) {
    PAD_VENDOR.store(vendor as u8, Ordering::Relaxed);
}

pub fn flash_states(t: u64) -> (bool, bool) {
    (
        t < FLASH_PREV_UNTIL.load(Ordering::Relaxed),
        t < FLASH_NEXT_UNTIL.load(Ordering::Relaxed),
    )
}

pub fn can_skip(flags: u32, popup_open: bool) -> bool {
    const MASK: u32 = WHEEL | SELECTED | POWERED | FOCUSED;
    !popup_open && (flags & (MASK | PAUSED) == MASK)
}

pub fn request(cmd: u8, flags: u32, popup_open: bool) -> bool {
    if !can_skip(flags, popup_open) {
        return false;
    }
    let caps = CAPS.load(Ordering::Relaxed);
    let allowed = match cmd {
        CMD_PREV => caps & (CAP_CONTROL | CAP_PREV) == (CAP_CONTROL | CAP_PREV),
        CMD_NEXT => caps & (CAP_CONTROL | CAP_NEXT) == (CAP_CONTROL | CAP_NEXT),
        _ => false,
    };
    if !allowed {
        return false;
    }
    let t = now();
    let last = LAST_FIRE_NS.load(Ordering::Relaxed);
    if last != 0 && t.saturating_sub(last) < DEBOUNCE_NS {
        return false;
    }
    LAST_FIRE_NS.store(t, Ordering::Relaxed);
    PENDING_CMD.store(cmd, Ordering::Release);
    match cmd {
        CMD_PREV => FLASH_PREV_UNTIL.store(t + FLASH_NS, Ordering::Relaxed),
        CMD_NEXT => FLASH_NEXT_UNTIL.store(t + FLASH_NS, Ordering::Relaxed),
        _ => {}
    }
    true
}

pub fn take_pending() -> u8 {
    PENDING_CMD.swap(0, Ordering::AcqRel)
}

/// Pure lock-free hot path called from `on_gamepad`. Always returns 0 (never consumes title buttons).
pub fn on_gamepad(
    buttons: u32,
    left_trigger: f32,
    right_trigger: f32,
    flags: u32,
    popup_open: bool,
) {
    let prev_buttons = PREV_BUTTONS.swap(buttons, Ordering::Relaxed);
    let rising = buttons & !prev_buttons;

    let lt_was = PREV_LT.load(Ordering::Relaxed);
    let lt_now = if lt_was {
        left_trigger > TRIGGER_RELEASE
    } else {
        left_trigger >= TRIGGER_PRESS
    };
    PREV_LT.store(lt_now, Ordering::Relaxed);
    let lt_edge = lt_now && !lt_was;

    let rt_was = PREV_RT.load(Ordering::Relaxed);
    let rt_now = if rt_was {
        right_trigger > TRIGGER_RELEASE
    } else {
        right_trigger >= TRIGGER_PRESS
    };
    PREV_RT.store(rt_now, Ordering::Relaxed);
    let rt_edge = rt_now && !rt_was;

    if !can_skip(flags, popup_open) {
        return;
    }
    let (prev_edge, next_edge) = match PAD_MODE.load(Ordering::Relaxed) {
        MODE_XB => (rising & PAD_X != 0, rising & PAD_B != 0),
        MODE_TRIGGERS => (lt_edge, rt_edge),
        MODE_BUMPERS => (
            rising & PAD_LEFT_SHOULDER != 0,
            rising & PAD_RIGHT_SHOULDER != 0,
        ),
        MODE_DPAD => (rising & PAD_DPAD_UP != 0, rising & PAD_DPAD_DOWN != 0),
        _ => (false, false),
    };
    if prev_edge {
        let _ = request(CMD_PREV, flags, popup_open);
    } else if next_edge {
        let _ = request(CMD_NEXT, flags, popup_open);
    }
}

fn format_vk_short(vk: u8) -> String {
    if (VK_A..=VK_Z).contains(&vk) || (VK_0..=VK_9).contains(&vk) {
        return (vk as char).to_string();
    }
    match vk {
        0x25 => "LEFT".into(),
        0x26 => "UP".into(),
        0x27 => "RIGHT".into(),
        0x28 => "DOWN".into(),
        0xDB => "[".into(),
        0xDD => "]".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBA => ";".into(),
        0xDE => "'".into(),
        0xBD => "-".into(),
        0xBB => "=".into(),
        _ => format!("K{vk:02X}"),
    }
}

fn pad_mode_labels(mode: u8, vendor: PadVendor, host: Option<Host>) -> (String, String) {
    match mode {
        MODE_XB => match vendor {
            PadVendor::PlayStation => ("SQ".into(), "O".into()),
            PadVendor::Switch => ("Y".into(), "A".into()),
            _ => ("X".into(), "B".into()),
        },
        MODE_TRIGGERS => match vendor {
            PadVendor::PlayStation => ("L2".into(), "R2".into()),
            PadVendor::Switch => ("ZL".into(), "ZR".into()),
            _ => ("LT".into(), "RT".into()),
        },
        MODE_BUMPERS => match vendor {
            PadVendor::PlayStation => ("L1".into(), "R1".into()),
            PadVendor::Switch => ("L".into(), "R".into()),
            _ => ("LB".into(), "RB".into()),
        },
        MODE_DPAD => ("UP".into(), "DN".into()),
        MODE_CUSTOM => {
            let fmt = |id: u32, fallback: &str| {
                host.and_then(|h| (id != 0).then(|| h.actions_ext().format_binding(id)).flatten())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| fallback.into())
            };
            (
                fmt(PREV_ACTION_ID.load(Ordering::Relaxed), "J"),
                fmt(NEXT_ACTION_ID.load(Ordering::Relaxed), "L"),
            )
        }
        _ => {
            let fmt_key = |id: u32, fallback: &str| {
                host.and_then(|h| (id != 0).then(|| h.actions_ext().get_binding(id)).flatten())
                    .and_then(|(k, _)| k.is_bound().then(|| format_vk_short(k.vk)))
                    .unwrap_or_else(|| fallback.into())
            };
            (
                fmt_key(PREV_ACTION_ID.load(Ordering::Relaxed), "J"),
                fmt_key(NEXT_ACTION_ID.load(Ordering::Relaxed), "L"),
            )
        }
    }
}

/// Cached key hint labels for the overlay pill (zero allocations per frame after warmup).
pub fn hint_labels(host: Option<Host>, t: u64) -> (String, String) {
    let mode = PAD_MODE.load(Ordering::Relaxed);
    let vendor = PAD_VENDOR.load(Ordering::Relaxed);
    let mut cache = LABEL_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let dynamic_binding = mode == MODE_CUSTOM || mode == MODE_DISABLED;
    let stale = dynamic_binding && t.saturating_sub(cache.updated_at) >= LABEL_REFRESH_NS;
    if cache.mode != mode || cache.vendor != vendor || stale {
        let (prev, next) = pad_mode_labels(mode, PadVendor::from_u8(vendor), host);
        cache.mode = mode;
        cache.vendor = vendor;
        cache.updated_at = t;
        cache.prev = prev;
        cache.next = next;
    }
    (cache.prev.clone(), cache.next.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() {
        PAD_MODE.store(MODE_XB, Ordering::Relaxed);
        CAPS.store(CAP_CONTROL | CAP_PREV | CAP_NEXT, Ordering::Relaxed);
        PENDING_CMD.store(0, Ordering::Relaxed);
        LAST_FIRE_NS.store(0, Ordering::Relaxed);
        PREV_BUTTONS.store(0, Ordering::Relaxed);
        PREV_LT.store(false, Ordering::Relaxed);
        PREV_RT.store(false, Ordering::Relaxed);
        FLASH_PREV_UNTIL.store(0, Ordering::Relaxed);
        FLASH_NEXT_UNTIL.store(0, Ordering::Relaxed);
    }

    #[test]
    fn default_mode_is_xb_and_skips_only_when_wheel_active() {
        static GUARD: Mutex<()> = Mutex::new(());
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let active = WHEEL | SELECTED | POWERED | FOCUSED;

        // Wheel closed -> X/B ignored.
        on_gamepad(PAD_X, 0.0, 0.0, SELECTED | POWERED | FOCUSED, false);
        assert_eq!(take_pending(), 0);
        // Release before active test.
        on_gamepad(0, 0.0, 0.0, active, false);

        // Popup open -> X/B ignored.
        on_gamepad(PAD_B, 0.0, 0.0, active, true);
        assert_eq!(take_pending(), 0);
        on_gamepad(0, 0.0, 0.0, active, false);

        // Wheel active -> X triggers prev, B triggers next.
        on_gamepad(PAD_X, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), CMD_PREV);
        LAST_FIRE_NS.store(0, Ordering::Relaxed);
        on_gamepad(PAD_B, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), CMD_NEXT);
    }

    #[test]
    fn triggers_require_fresh_press_and_respect_hysteresis() {
        static GUARD: Mutex<()> = Mutex::new(());
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        set_pad_mode(1); // LT / RT
        let active = WHEEL | SELECTED | POWERED | FOCUSED;

        // Holding RT while driving BEFORE opening wheel must NOT skip when wheel opens.
        on_gamepad(0, 0.0, 0.9, SELECTED | POWERED | FOCUSED, false);
        on_gamepad(0, 0.0, 0.9, active, false);
        assert_eq!(take_pending(), 0);

        // Partial release (0.40 > 0.30) must NOT re-arm trigger.
        on_gamepad(0, 0.0, 0.40, active, false);
        on_gamepad(0, 0.0, 0.85, active, false);
        assert_eq!(take_pending(), 0);

        // Full release (0.20 <= 0.30) then fresh press fires CMD_NEXT.
        on_gamepad(0, 0.0, 0.20, active, false);
        on_gamepad(0, 0.0, 0.80, active, false);
        assert_eq!(take_pending(), CMD_NEXT);
    }

    #[test]
    fn capabilities_gate_and_vendor_labels() {
        static GUARD: Mutex<()> = Mutex::new(());
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let active = WHEEL | SELECTED | POWERED | FOCUSED;
        set_caps(CAP_CONTROL | CAP_NEXT); // prev unavailable
        assert!(!request(CMD_PREV, active, false));
        assert!(request(CMD_NEXT, active, false));
        assert_eq!(take_pending(), CMD_NEXT);

        assert_eq!(
            pad_mode_labels(MODE_XB, PadVendor::Xbox, None),
            ("X".into(), "B".into())
        );
        assert_eq!(
            pad_mode_labels(MODE_TRIGGERS, PadVendor::Xbox, None),
            ("LT".into(), "RT".into())
        );
        assert_eq!(
            pad_mode_labels(MODE_TRIGGERS, PadVendor::PlayStation, None),
            ("L2".into(), "R2".into())
        );
        assert_eq!(
            pad_mode_labels(MODE_TRIGGERS, PadVendor::Switch, None),
            ("ZL".into(), "ZR".into())
        );
    }
}
