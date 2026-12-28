// SPDX-License-Identifier: GPL-3.0-or-later
// Unified previous/next track controller for MPRIS media transport (no overlay prompt UI).
// Supports X/B (default), LT/RT (analog triggers with hysteresis), D-Pad Up/Down,
// custom PengVIn hotkey actions (keyboard default J/L, optional custom PadChord), and Disabled.
use crate::backend::{FOCUSED, PAUSED, POWERED, SELECTED, WHEEL, now};
use pengvin_mod::input::{
    PAD_B, PAD_DPAD_DOWN, PAD_DPAD_UP, PAD_LEFT_SHOULDER, PAD_LEFT_THUMB, PAD_MENU,
    PAD_RIGHT_SHOULDER, PAD_RIGHT_THUMB, PAD_VIEW, PAD_X,
};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

pub const CMD_NEXT: u8 = 1;
pub const CMD_PREV: u8 = 2;

pub const CAP_CONTROL: u8 = 1;
pub const CAP_PREV: u8 = 2;
pub const CAP_NEXT: u8 = 4;

pub const PAD_MODE_LABELS: [&str; 5] = [
    "X / B (Default / 默认)",
    "LT / RT (Triggers / 扳机)",
    "D-Pad Up / Down (十字键上下)",
    "Custom Action Binding / 自定义绑定",
    "Disabled (Keyboard Only / 仅键盘)",
];

const MODE_XB: u8 = 0;
const MODE_TRIGGERS: u8 = 1;
const MODE_DPAD: u8 = 2;

// Ignore skip when chord modifiers are held so combos like RB+D-Pad Up or LS+RS don't skip.
// Deliberately leaves LT/RT unblocked in X/B and D-Pad modes so skipping works while driving.
const PAD_MODIFIER_MASK: u32 = PAD_LEFT_SHOULDER
    | PAD_RIGHT_SHOULDER
    | PAD_LEFT_THUMB
    | PAD_RIGHT_THUMB
    | PAD_MENU
    | PAD_VIEW;

const TRIGGER_PRESS: f32 = 0.55;
const TRIGGER_RELEASE: f32 = 0.30;
const DEBOUNCE_NS: u64 = 150_000_000;

static PAD_MODE: AtomicU8 = AtomicU8::new(MODE_XB);
static CAPS: AtomicU8 = AtomicU8::new(CAP_CONTROL | CAP_PREV | CAP_NEXT);
static PENDING_CMD: AtomicU8 = AtomicU8::new(0);
static LAST_FIRE_NS: AtomicU64 = AtomicU64::new(0);

// Edge memory updated continuously so already-held triggers/buttons never fire when opening the wheel.
static PREV_BUTTONS: AtomicU32 = AtomicU32::new(0);
static PREV_LT: AtomicBool = AtomicBool::new(false);
static PREV_RT: AtomicBool = AtomicBool::new(false);

pub fn set_pad_mode(index: u32) {
    let clamped = index.min((PAD_MODE_LABELS.len() - 1) as u32) as u8;
    PAD_MODE.store(clamped, Ordering::Relaxed);
}

pub fn set_caps(bits: u8) {
    CAPS.store(bits, Ordering::Relaxed);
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
    true
}

pub fn take_pending() -> u8 {
    PENDING_CMD.swap(0, Ordering::AcqRel)
}

/// Pure lock-free hot path called from `on_gamepad` (never consumes title buttons).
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

    if !can_skip(flags, popup_open) || buttons & PAD_MODIFIER_MASK != 0 {
        return;
    }
    let (prev_edge, next_edge) = match PAD_MODE.load(Ordering::Relaxed) {
        MODE_XB => {
            if buttons & (PAD_X | PAD_B) == (PAD_X | PAD_B) {
                (false, false)
            } else {
                (rising & PAD_X != 0, rising & PAD_B != 0)
            }
        }
        MODE_TRIGGERS => {
            if lt_now && rt_now {
                (false, false)
            } else {
                (lt_edge, rt_edge)
            }
        }
        MODE_DPAD => {
            if buttons & (PAD_DPAD_UP | PAD_DPAD_DOWN) == (PAD_DPAD_UP | PAD_DPAD_DOWN) {
                (false, false)
            } else {
                (rising & PAD_DPAD_UP != 0, rising & PAD_DPAD_DOWN != 0)
            }
        }
        _ => (false, false),
    };
    if prev_edge {
        let _ = request(CMD_PREV, flags, popup_open);
    } else if next_edge {
        let _ = request(CMD_NEXT, flags, popup_open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_GUARD: Mutex<()> = Mutex::new(());

    fn reset() {
        PAD_MODE.store(MODE_XB, Ordering::Relaxed);
        CAPS.store(CAP_CONTROL | CAP_PREV | CAP_NEXT, Ordering::Relaxed);
        PENDING_CMD.store(0, Ordering::Relaxed);
        LAST_FIRE_NS.store(0, Ordering::Relaxed);
        PREV_BUTTONS.store(0, Ordering::Relaxed);
        PREV_LT.store(false, Ordering::Relaxed);
        PREV_RT.store(false, Ordering::Relaxed);
    }

    #[test]
    fn default_mode_is_xb_and_skips_only_when_wheel_active() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let active = WHEEL | SELECTED | POWERED | FOCUSED;

        on_gamepad(PAD_X, 0.0, 0.0, SELECTED | POWERED | FOCUSED, false);
        assert_eq!(take_pending(), 0);
        on_gamepad(0, 0.0, 0.0, active, false);

        on_gamepad(PAD_B, 0.0, 0.0, active, true);
        assert_eq!(take_pending(), 0);
        on_gamepad(0, 0.0, 0.0, active, false);

        on_gamepad(PAD_X, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), CMD_PREV);
        LAST_FIRE_NS.store(0, Ordering::Relaxed);
        on_gamepad(PAD_B, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), CMD_NEXT);
    }

    #[test]
    fn triggers_require_fresh_press_and_respect_hysteresis() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        set_pad_mode(1);
        let active = WHEEL | SELECTED | POWERED | FOCUSED;

        on_gamepad(0, 0.0, 0.9, SELECTED | POWERED | FOCUSED, false);
        on_gamepad(0, 0.0, 0.9, active, false);
        assert_eq!(take_pending(), 0);

        on_gamepad(0, 0.0, 0.40, active, false);
        on_gamepad(0, 0.0, 0.85, active, false);
        assert_eq!(take_pending(), 0);

        on_gamepad(0, 0.0, 0.20, active, false);
        on_gamepad(0, 0.0, 0.80, active, false);
        assert_eq!(take_pending(), CMD_NEXT);
    }

    #[test]
    fn capabilities_gate_requests() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let active = WHEEL | SELECTED | POWERED | FOCUSED;
        set_caps(CAP_CONTROL | CAP_NEXT);
        assert!(!request(CMD_PREV, active, false));
        assert!(request(CMD_NEXT, active, false));
        assert_eq!(take_pending(), CMD_NEXT);
    }

    #[test]
    fn modifier_chords_do_not_skip_but_driving_triggers_allow_xb_skip() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let active = WHEEL | SELECTED | POWERED | FOCUSED;

        // X/B while holding LB/RB/LS/RS/Menu/View or both X+B must not skip.
        on_gamepad(PAD_LEFT_SHOULDER | PAD_B, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), 0);
        on_gamepad(PAD_X | PAD_B, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), 0);
        on_gamepad(0, 0.0, 0.0, active, false);

        // X/B while holding RT (gas) still skips normally.
        on_gamepad(PAD_B, 0.0, 0.9, active, false);
        assert_eq!(take_pending(), CMD_NEXT);
        LAST_FIRE_NS.store(0, Ordering::Relaxed);
        on_gamepad(0, 0.0, 0.9, active, false);

        // D-Pad preset ignores RB + D-Pad Up combos (e.g., menu chords).
        set_pad_mode(MODE_DPAD as u32);
        on_gamepad(PAD_RIGHT_SHOULDER | PAD_DPAD_UP, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), 0);
        on_gamepad(0, 0.0, 0.0, active, false);
        on_gamepad(PAD_DPAD_UP, 0.0, 0.0, active, false);
        assert_eq!(take_pending(), CMD_PREV);
    }
}
