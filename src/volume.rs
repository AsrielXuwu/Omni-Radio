// SPDX-License-Identifier: GPL-3.0-or-later
// Fine-grained Omni Radio DSP volume (0..=100%), synced with PengVIn's native Mods settings
// slider and rebindable hotkey action, native GET_ENTITY_RADIO_LOUDNESS tiers, native-style
// fine volume overlay bar, and radio wheel percentage pill.
use crate::{
    Services,
    backend::{FOCUSED, PAUSED, SELECTED, WHEEL, now},
};
use pengvin_mod::{
    input::{MOD_ALT, MOD_CTRL},
    overlay::{Overlay, Utf8},
};
use std::{
    collections::VecDeque,
    fs,
    mem::offset_of,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering},
    },
};

// Matched in dB step ratios to PengVIn's native Radio Volume (-5.0 / 0.0 / +2.5 dB):
// HIGH = 100% (0.0 dB), MED = 75% (-2.5 dB), LOW = 42% (-7.5 dB).
pub const PRESET_LOW: u8 = 42;
pub const PRESET_MEDIUM: u8 = 75;
pub const PRESET_HIGH: u8 = 100;
pub const NATIVE_MEDIUM_LOUDNESS: f32 = 0.75;

const REPEAT_INITIAL_NS: u64 = 260_000_000;
const REPEAT_INTERVAL_NS: u64 = 55_000_000;
const TOAST_DURATION_NS: u64 = 1_400_000_000;
const IDLE_CLOSE_NS: u64 = 3_000_000_000;
const SELF_ECHO_WINDOW_NS: u64 = 1_500_000_000;

const VK_SHIFT: u8 = 0x10;
const VK_LSHIFT: u8 = 0xA0;
const VK_RSHIFT: u8 = 0xA1;
const VK_RETURN: u8 = 0x0D;
const VK_ESCAPE: u8 = 0x1B;
const VK_LEFT: u8 = 0x25;
const VK_RIGHT: u8 = 0x27;

const PAD_A: u32 = 1 << 2;
const PAD_B: u32 = 1 << 3;
const PAD_DPAD_LEFT: u32 = 1 << 8;
const PAD_DPAD_RIGHT: u32 = 1 << 9;
const PAD_BLOCK_MASK: u32 = PAD_A | PAD_B | PAD_DPAD_LEFT | PAD_DPAD_RIGHT;
const MAX_PAD_SLOTS: usize = 8;

const SWALLOW_LEFT: u8 = 1 << 0;
const SWALLOW_RIGHT: u8 = 1 << 1;
const SWALLOW_RETURN: u8 = 1 << 2;
const SWALLOW_ESCAPE: u8 = 1 << 3;

fn swallow_key_bit(vk: u8) -> u8 {
    match vk {
        VK_LEFT => SWALLOW_LEFT,
        VK_RIGHT => SWALLOW_RIGHT,
        VK_RETURN => SWALLOW_RETURN,
        VK_ESCAPE => SWALLOW_ESCAPE,
        _ => 0,
    }
}

// Fast lock-free snapshots for hot paths.
static POPUP_OPEN: AtomicBool = AtomicBool::new(false);
static PERCENT: AtomicU8 = AtomicU8::new(PRESET_MEDIUM);
static CONFIG_ID: AtomicU32 = AtomicU32::new(0);
static LAST_FLAGS: AtomicU32 = AtomicU32::new(0);
static TOAST_UNTIL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Low,
    Medium,
    High,
}

impl Tier {
    pub fn from_loudness(v: f32) -> Self {
        if v <= 0.35 {
            Self::Low
        } else if v <= 0.85 {
            Self::Medium
        } else {
            Self::High
        }
    }

    pub fn preset(self) -> u8 {
        match self {
            Self::Low => PRESET_LOW,
            Self::Medium => PRESET_MEDIUM,
            Self::High => PRESET_HIGH,
        }
    }
}

#[derive(Default)]
struct HoldRepeat {
    dir: i8,
    next_at: u64,
}

impl HoldRepeat {
    fn step(&mut self, dir: i8, t: u64) -> i8 {
        if dir == 0 {
            self.dir = 0;
            self.next_at = 0;
            return 0;
        }
        if dir != self.dir {
            self.dir = dir;
            self.next_at = t + REPEAT_INITIAL_NS;
            return dir;
        }
        if t >= self.next_at {
            self.next_at = t + REPEAT_INTERVAL_NS;
            return dir;
        }
        0
    }
}

struct VolumeState {
    path: Option<PathBuf>,
    dirty: bool,
    last_entity: Option<[u64; 2]>,
    last_tier: Option<Tier>,
    key_left: bool,
    key_right: bool,
    shift: bool,
    pad_dir: i8,
    active_pad_slot: Option<u32>,
    repeat: HoldRepeat,
    last_adjust_at: u64,
    sent_configs: VecDeque<(u8, u64)>,
    swallow_pad: [u32; MAX_PAD_SLOTS],
    last_pad_buttons: [u32; MAX_PAD_SLOTS],
    swallow_keys: u8,
}

static STATE: Mutex<VolumeState> = Mutex::new(VolumeState {
    path: None,
    dirty: false,
    last_entity: None,
    last_tier: None,
    key_left: false,
    key_right: false,
    shift: false,
    pad_dir: 0,
    active_pad_slot: None,
    repeat: HoldRepeat { dir: 0, next_at: 0 },
    last_adjust_at: 0,
    sent_configs: VecDeque::new(),
    swallow_pad: [0; MAX_PAD_SLOTS],
    last_pad_buttons: [0; MAX_PAD_SLOTS],
    swallow_keys: 0,
});

fn lock() -> std::sync::MutexGuard<'static, VolumeState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn volume_file(data_dir: &Path) -> PathBuf {
    data_dir.join("volume.txt")
}

fn parse_percent(text: &str) -> Option<u8> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u8>().ok().map(|v| v.min(100))
}

fn persist(path: &Path, percent: u8) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, format!("{percent}\n")).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

pub fn init(data_dir: &Path) {
    let path = volume_file(data_dir);
    let loaded = fs::read_to_string(&path)
        .ok()
        .and_then(|s| parse_percent(&s));
    let pct = loaded.unwrap_or(PRESET_MEDIUM);
    PERCENT.store(pct, Ordering::Relaxed);
    POPUP_OPEN.store(false, Ordering::Relaxed);
    LAST_FLAGS.store(0, Ordering::Relaxed);
    TOAST_UNTIL.store(0, Ordering::Relaxed);
    let mut st = lock();
    st.path = Some(path);
    st.dirty = false;
    st.last_entity = None;
    st.last_tier = None;
    st.key_left = false;
    st.key_right = false;
    st.shift = false;
    st.pad_dir = 0;
    st.active_pad_slot = None;
    st.repeat = HoldRepeat::default();
    st.last_adjust_at = 0;
    st.sent_configs.clear();
    st.swallow_pad = [0; MAX_PAD_SLOTS];
    st.last_pad_buttons = [0; MAX_PAD_SLOTS];
    st.swallow_keys = 0;
}

pub fn bind_config_id(id: u32) {
    CONFIG_ID.store(id, Ordering::Relaxed);
}

fn record_sent_config_at(st: &mut VolumeState, pct: u8, t: u64) {
    while st
        .sent_configs
        .front()
        .is_some_and(|&(_, ts)| t.saturating_sub(ts) > SELF_ECHO_WINDOW_NS)
    {
        st.sent_configs.pop_front();
    }
    if st.sent_configs.len() >= 16 {
        st.sent_configs.pop_front();
    }
    st.sent_configs.push_back((pct, t));
}

fn consume_sent_config_echo_at(st: &mut VolumeState, pct: u8, t: u64) -> bool {
    while st
        .sent_configs
        .front()
        .is_some_and(|&(_, ts)| t.saturating_sub(ts) > SELF_ECHO_WINDOW_NS)
    {
        st.sent_configs.pop_front();
    }
    if let Some(pos) = st.sent_configs.iter().position(|&(v, _)| v == pct) {
        st.sent_configs.remove(pos);
        return true;
    }
    false
}

pub fn set_from_config(val: i64) {
    let pct = val.clamp(0, 100) as u8;
    let t = now();
    let to_save = {
        let mut st = lock();
        if consume_sent_config_echo_at(&mut st, pct, t) {
            return;
        }
        PERCENT.store(pct, Ordering::Relaxed);
        if !POPUP_OPEN.load(Ordering::Relaxed) {
            TOAST_UNTIL.store(t + TOAST_DURATION_NS, Ordering::Relaxed);
        }
        st.path.clone().map(|p| (p, pct))
    };
    if let Some((path, pct)) = to_save {
        persist(&path, pct);
    }
}

fn sync_config_to_host(s: &Services, pct: u8) {
    let id = CONFIG_ID.load(Ordering::Relaxed);
    if id != 0 {
        let cfg = s.host.config();
        let target = i64::from(pct);
        if cfg.get_int(id) == target {
            return;
        }
        {
            let mut st = lock();
            record_sent_config_at(&mut st, pct, now());
        }
        let _ = cfg.set_int(id, target);
    }
}

pub fn reset_on_shutdown() {
    POPUP_OPEN.store(false, Ordering::Relaxed);
    let to_save = {
        let mut st = lock();
        st.swallow_pad = [0; MAX_PAD_SLOTS];
        st.last_pad_buttons = [0; MAX_PAD_SLOTS];
        st.swallow_keys = 0;
        if st.dirty {
            st.dirty = false;
            st.path.clone().map(|p| (p, PERCENT.load(Ordering::Relaxed)))
        } else {
            None
        }
    };
    if let Some((path, pct)) = to_save {
        persist(&path, pct);
    }
}

pub fn percent() -> u8 {
    PERCENT.load(Ordering::Relaxed)
}

pub fn gain() -> f32 {
    (PERCENT.load(Ordering::Relaxed) as f32 / 100.0).clamp(0.0, 1.0)
}

pub fn popup_open() -> bool {
    POPUP_OPEN.load(Ordering::Relaxed)
}

pub fn last_flags() -> u32 {
    LAST_FLAGS.load(Ordering::Relaxed)
}

/// Called by the rebindable PengVIn action callback (`Pause -> Settings -> PengVIn -> Mods`).
/// Opening is allowed only while the radio wheel is open with Folia selected (focused and unpaused);
/// closing is always allowed.
fn can_open_with(flags: u32) -> bool {
    const OPEN_MASK: u32 = WHEEL | SELECTED | FOCUSED;
    flags & (OPEN_MASK | PAUSED) == OPEN_MASK
}

fn latch_held_inputs(st: &mut VolumeState) -> (u32, u8) {
    let mut pad_union = 0u32;
    for slot in 0..MAX_PAD_SLOTS {
        let held = st.last_pad_buttons[slot] & PAD_BLOCK_MASK;
        st.swallow_pad[slot] |= held;
        pad_union |= st.swallow_pad[slot];
    }
    if st.key_left {
        st.swallow_keys |= SWALLOW_LEFT;
    }
    if st.key_right {
        st.swallow_keys |= SWALLOW_RIGHT;
    }
    (pad_union, st.swallow_keys)
}

pub fn toggle_popup(s: Option<&Services>) {
    if POPUP_OPEN.load(Ordering::Relaxed) {
        close_popup_with(s, "toggle");
        return;
    }
    if !can_open_with(LAST_FLAGS.load(Ordering::Relaxed)) {
        return;
    }
    POPUP_OPEN.store(true, Ordering::Relaxed);
    let mut st = lock();
    st.repeat = HoldRepeat::default();
    st.key_left = false;
    st.key_right = false;
    st.shift = false;
    st.pad_dir = 0;
    st.active_pad_slot = None;
    st.last_adjust_at = now();
    st.swallow_keys = 0;
}

pub fn close_if_open(s: Option<&Services>, reason: &str) {
    close_popup_with(s, reason);
}

fn close_popup_with(s: Option<&Services>, reason: &str) {
    if !POPUP_OPEN.swap(false, Ordering::Relaxed) {
        return;
    }
    let pct = PERCENT.load(Ordering::Relaxed);
    let (to_save, pad_mask, key_mask) = {
        let mut st = lock();
        let (pad_mask, key_mask) = latch_held_inputs(&mut st);
        st.repeat = HoldRepeat::default();
        st.key_left = false;
        st.key_right = false;
        st.shift = false;
        st.pad_dir = 0;
        st.active_pad_slot = None;
        st.last_adjust_at = 0;
        let to_save = if st.dirty {
            st.dirty = false;
            st.path.clone().map(|p| (p, pct))
        } else {
            None
        };
        (to_save, pad_mask, key_mask)
    };
    if let Some((path, pct)) = to_save {
        persist(&path, pct);
        if let Some(s) = s {
            sync_config_to_host(s, pct);
        }
    }
    if let Some(s) = s {
        s.log(&format!(
            "Omni Radio: volume popup closed ({reason}, pct={pct}%, swallow_pad=0x{pad_mask:x}, swallow_keys=0x{key_mask:x})"
        ));
    }
}

/// Sync fine DSP volume only when the SAME entity's native radio loudness tier changes
/// while the radio wheel is open, Folia is selected, and the title is unpaused.
/// Switching entities (ped <-> vehicle, vehicle A <-> vehicle B) or receiving updates
/// outside the active Folia wheel only refreshes the baseline without altering Folia's volume.
pub fn sync_native_loudness(
    s: Option<&Services>,
    entity: [u64; 2],
    is_vehicle: bool,
    loudness: f32,
    allow_apply: bool,
    flags: u32,
) {
    let kind = if is_vehicle { "vehicle" } else { "ped" };
    let valid = loudness.is_finite() && loudness > 0.0;
    let mut to_save: Option<(PathBuf, u8)> = None;
    let mut log_msg: Option<String> = None;
    {
        let mut st = lock();
        if st.last_entity != Some(entity) {
            st.last_entity = Some(entity);
            if valid {
                let tier = Tier::from_loudness(loudness);
                st.last_tier = Some(tier);
                let cur = PERCENT.load(Ordering::Relaxed);
                log_msg = Some(format!(
                    "Omni Radio: volume baseline {kind} loudness={loudness:.2} ({tier:?}) flags=0x{flags:x}; keeping {cur}%"
                ));
            } else {
                st.last_tier = None;
            }
        } else if valid {
            let tier = Tier::from_loudness(loudness);
            match st.last_tier {
                None => {
                    st.last_tier = Some(tier);
                    let cur = PERCENT.load(Ordering::Relaxed);
                    log_msg = Some(format!(
                        "Omni Radio: volume baseline {kind} loudness={loudness:.2} ({tier:?}) flags=0x{flags:x}; keeping {cur}%"
                    ));
                }
                Some(prev) if prev == tier => {}
                Some(prev) if !allow_apply => {
                    st.last_tier = Some(tier);
                    let cur = PERCENT.load(Ordering::Relaxed);
                    log_msg = Some(format!(
                        "Omni Radio: native {kind} loudness {prev:?}->{tier:?} ({loudness:.2}) outside active radio wheel (flags=0x{flags:x}); keeping {cur}%"
                    ));
                }
                Some(prev) => {
                    st.last_tier = Some(tier);
                    let prev_pct = PERCENT.load(Ordering::Relaxed);
                    let next = tier.preset();
                    PERCENT.store(next, Ordering::Relaxed);
                    st.dirty = false;
                    TOAST_UNTIL.store(now() + TOAST_DURATION_NS, Ordering::Relaxed);
                    to_save = st.path.clone().map(|p| (p, next));
                    log_msg = Some(format!(
                        "Omni Radio: volume {prev_pct}% -> {next}% (native {kind} {prev:?}->{tier:?} loudness={loudness:.2} flags=0x{flags:x})"
                    ));
                }
            }
        }
    }
    if let Some((path, pct)) = to_save {
        persist(&path, pct);
        if let Some(s) = s {
            sync_config_to_host(s, pct);
        }
    }
    if let (Some(s), Some(msg)) = (s, log_msg) {
        s.log(&msg);
    }
}

/// Handles keyboard edges in ABI v1.6+. Returns `true` to consume the key from the title.
/// Leaves Ctrl/Alt-modified chords (e.g. Alt+Enter, Ctrl+Left/Right, Ctrl+Esc) unconsumed.
pub fn on_key(s: Option<&Services>, vk: u8, down: bool, modifiers: u8) -> bool {
    if vk == VK_SHIFT || vk == VK_LSHIFT || vk == VK_RSHIFT {
        lock().shift = down;
        return false;
    }
    if !POPUP_OPEN.load(Ordering::Relaxed) {
        let bit = swallow_key_bit(vk);
        if bit != 0 {
            let mut st = lock();
            if st.swallow_keys & bit != 0 {
                if !down {
                    st.swallow_keys &= !bit;
                }
                return true;
            }
        }
        return false;
    }
    let has_ctrl_alt = modifiers & (MOD_CTRL | MOD_ALT) != 0;
    match vk {
        VK_LEFT => {
            let mut st = lock();
            if has_ctrl_alt {
                if !down {
                    st.key_left = false;
                }
                return false;
            }
            if down && !st.key_left {
                st.last_adjust_at = now();
            }
            st.key_left = down;
            true
        }
        VK_RIGHT => {
            let mut st = lock();
            if has_ctrl_alt {
                if !down {
                    st.key_right = false;
                }
                return false;
            }
            if down && !st.key_right {
                st.last_adjust_at = now();
            }
            st.key_right = down;
            true
        }
        VK_RETURN | VK_ESCAPE => {
            if has_ctrl_alt {
                return false;
            }
            if down {
                lock().swallow_keys |= swallow_key_bit(vk);
                close_popup_with(s, if vk == VK_RETURN { "key_enter" } else { "key_esc" });
            }
            true
        }
        _ => false,
    }
}

/// Handles gamepad state in ABI v1.6+. Returns consumed button bitmask.
/// Uses D-Pad Left/Right only (left stick is never captured so steering always works)
/// and clears held state on disconnect.
pub fn on_gamepad(
    s: Option<&Services>,
    slot: u32,
    connected: bool,
    buttons: u32,
    _left_x: f32,
) -> u32 {
    let slot_idx = (slot as usize).min(MAX_PAD_SLOTS - 1);
    let track_slot = (slot as usize) < MAX_PAD_SLOTS;
    if !connected {
        let mut st = lock();
        if track_slot {
            st.swallow_pad[slot_idx] = 0;
            st.last_pad_buttons[slot_idx] = 0;
        }
        if st.active_pad_slot == Some(slot) {
            st.pad_dir = 0;
            st.active_pad_slot = None;
            st.repeat = HoldRepeat::default();
        }
        return 0;
    }
    if !POPUP_OPEN.load(Ordering::Relaxed) {
        if track_slot {
            let mut st = lock();
            st.last_pad_buttons[slot_idx] = buttons;
            let held = st.swallow_pad[slot_idx] & buttons;
            st.swallow_pad[slot_idx] = held;
            return held;
        }
        return 0;
    }
    let dpad_left = buttons & PAD_DPAD_LEFT != 0;
    let dpad_right = buttons & PAD_DPAD_RIGHT != 0;
    let next_dir = i8::from(dpad_right) - i8::from(dpad_left);
    {
        let mut st = lock();
        if track_slot {
            st.last_pad_buttons[slot_idx] = buttons;
        }
        if st.active_pad_slot.is_none() || st.active_pad_slot == Some(slot) {
            if next_dir != 0 && next_dir != st.pad_dir {
                st.last_adjust_at = now();
            }
            st.pad_dir = next_dir;
            st.active_pad_slot = (next_dir != 0).then_some(slot);
        }
    }
    if buttons & (PAD_A | PAD_B) != 0 {
        if track_slot {
            lock().swallow_pad[slot_idx] |= buttons & PAD_BLOCK_MASK;
        }
        let reason = if buttons & PAD_B != 0 { "pad_b" } else { "pad_a" };
        close_popup_with(s, reason);
    }
    PAD_BLOCK_MASK
}

fn should_close_after_idle(flags: u32, t: u64, last_adjust_at: u64) -> bool {
    if flags & FOCUSED == 0 || flags & PAUSED != 0 {
        return true;
    }
    t.saturating_sub(last_adjust_at) >= IDLE_CLOSE_NS
}

/// Advances step repeats and closes the popup cleanly on pause, focus loss, or once
/// the user stops adjusting and the radio wheel / station selection stays inactive past the grace window.
pub fn tick(s: &Services, flags: u32) {
    LAST_FLAGS.store(flags, Ordering::Relaxed);
    if !POPUP_OPEN.load(Ordering::Relaxed) {
        let active_swallow = {
            let mut st = lock();
            if st.swallow_keys == 0 {
                0
            } else {
                let inp = s.host.input();
                for (bit, vk) in [
                    (SWALLOW_LEFT, VK_LEFT),
                    (SWALLOW_RIGHT, VK_RIGHT),
                    (SWALLOW_RETURN, VK_RETURN),
                    (SWALLOW_ESCAPE, VK_ESCAPE),
                ] {
                    if st.swallow_keys & bit != 0 && !inp.is_key_down(vk) {
                        st.swallow_keys &= !bit;
                    }
                }
                st.swallow_keys
            }
        };
        if active_swallow != 0 {
            let ext = s.host.input_ext();
            for (bit, vk) in [
                (SWALLOW_LEFT, VK_LEFT),
                (SWALLOW_RIGHT, VK_RIGHT),
                (SWALLOW_RETURN, VK_RETURN),
                (SWALLOW_ESCAPE, VK_ESCAPE),
            ] {
                if active_swallow & bit != 0 {
                    ext.block_key(vk);
                }
            }
        }
        return;
    }
    let t = now();
    let should_close = {
        let st = lock();
        should_close_after_idle(flags, t, st.last_adjust_at)
    };
    if should_close {
        let reason = if flags & FOCUSED == 0 {
            "blur"
        } else if flags & PAUSED != 0 {
            "pause"
        } else {
            "idle"
        };
        close_popup_with(Some(s), reason);
        return;
    }
    let inp = s.host.input();
    let shift_down = [VK_SHIFT, VK_LSHIFT, VK_RSHIFT]
        .iter()
        .any(|&vk| inp.is_key_down(vk));
    let ctrl_or_alt_down = [0x11u8, 0xA2, 0xA3, 0x12, 0xA4, 0xA5]
        .iter()
        .any(|&vk| inp.is_key_down(vk));
    let changed = {
        let mut st = lock();
        st.shift = shift_down;
        let key_dir = i8::from(st.key_right) - i8::from(st.key_left);
        let dir = if key_dir != 0 { key_dir } else { st.pad_dir };
        let step = st.repeat.step(dir, t);
        if step != 0 {
            let cur = PERCENT.load(Ordering::Relaxed);
            let delta = if shift_down { 5i16 } else { 1i16 } * step as i16;
            let next = (cur as i16 + delta).clamp(0, 100) as u8;
            if next != cur {
                PERCENT.store(next, Ordering::Relaxed);
                st.dirty = true;
                st.last_adjust_at = t;
                Some(next)
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some(pct) = changed {
        sync_config_to_host(s, pct);
    }
    inp.block_title(pengvin_mod::input::BLOCK_PAD_NAV);
    if !ctrl_or_alt_down {
        for vk in [VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE] {
            s.host.input_ext().block_key(vk);
        }
    }
}

#[cfg(test)]
fn format_pill_label(pct: u8) -> String {
    match pct {
        PRESET_LOW => "LOW  42%".to_owned(),
        PRESET_MEDIUM => "MED  75%".to_owned(),
        PRESET_HIGH => "HIGH 100%".to_owned(),
        _ => format!("VOL  {pct}%"),
    }
}

pub fn draw_overlay(o: &Overlay) {
    let open = POPUP_OPEN.load(Ordering::Relaxed);
    let toast_until = TOAST_UNTIL.load(Ordering::Relaxed);
    let t = now();
    let toast_left = toast_until.saturating_sub(t);
    let show_toast = !open && toast_left > 0;
    if !open && !show_toast {
        return;
    }
    let pct = PERCENT.load(Ordering::Relaxed);
    let toast_alpha = if show_toast {
        (toast_left as f32 / 300_000_000.0).clamp(0.0, 1.0)
    } else {
        1.0
    };

    let u = (o.height / 1080.0).clamp(0.75, 2.5);
    // Overlay::text `scale` is a multiplier on PengVIn's resolution-aware HUD atlas
    // (NOT pixel height: body text is ~0.94..1.0, headings ~1.5..2.0).
    let ts = (o.height / 1080.0).clamp(0.70, 1.0);
    let has_v25 = o.size as usize >= offset_of!(Overlay, draw_mesh);

    let accent_top = [0.95f32, 0.36, 0.56, 1.0];
    let accent_bot = [0.82f32, 0.19, 0.42, 1.0];
    let card_top = [0.09f32, 0.06, 0.10, 0.92];
    let card_bot = [0.05f32, 0.04, 0.07, 0.95];

    let measure_h = |o: &Overlay, s: &str, scale: f32| -> f32 {
        let mut tw = 0.0f32;
        let mut th = 0.0f32;
        unsafe { (o.measure)(o.ctx, Utf8::new(s), scale, &mut tw, &mut th) };
        th
    };

    unsafe {
        // Fine-grained percentage popup bar (F8 / LS) and transient adjustment toast.
        // Volume tier percentage is shown inline in the native VOLUME widget (e.g. "音量（中） (75%)").
        if open {
            let w = 480.0 * u;
            let h = 118.0 * u;
            let x = (o.width - w) * 0.5;
            let y = o.height * 0.77;

            (o.rect)(
                o.ctx,
                x - 3.0 * u,
                y + 4.0 * u,
                w + 6.0 * u,
                h + 4.0 * u,
                0.0,
                0.0,
                0.0,
                0.42,
                8.0 * u,
            );
            if has_v25 {
                let corners = [card_top, card_top, card_bot, card_bot];
                (o.rect_gradient)(o.ctx, x, y, w, h, corners.as_ptr());
            } else {
                (o.rect)(o.ctx, x, y, w, h, 0.07, 0.05, 0.08, 0.93, 6.0 * u);
            }
            (o.outline)(o.ctx, x, y, w, h, 1.0, 1.0, 1.0, 0.16, 6.0 * u, 1.2 * u);

            let bar_w = 4.5 * u;
            if has_v25 {
                let corners = [accent_top, accent_top, accent_bot, accent_bot];
                (o.rect_gradient)(o.ctx, x, y, bar_w, h, corners.as_ptr());
            } else {
                (o.rect)(o.ctx, x, y, bar_w, h, accent_top[0], accent_top[1], accent_top[2], 1.0, 2.0 * u);
            }

            let pad_x = 24.0 * u;
            let inner_w = w - pad_x * 2.0;

            let title = "OMNI RADIO  /  VOLUME";
            let title_scale = 0.85 * ts;
            let title_h = measure_h(o, title, title_scale);
            let pct_label = format!("{pct}%");
            let pct_scale = 1.55 * ts;
            let pct_h = measure_h(o, &pct_label, pct_scale);
            let header_mid = y + 29.0 * u;

            (o.text)(
                o.ctx,
                x + pad_x,
                header_mid - title_h * 0.5,
                Utf8::new(title),
                title_scale,
                0.92,
                0.92,
                0.96,
                0.85,
                0,
            );

            (o.text)(
                o.ctx,
                x + w - pad_x,
                header_mid - pct_h * 0.5,
                Utf8::new(&pct_label),
                pct_scale,
                1.0,
                1.0,
                1.0,
                1.0,
                2,
            );

            let track_x = x + pad_x;
            let track_y = y + 58.0 * u;
            let track_h = 8.0 * u;
            let frac = (pct as f32 / 100.0).clamp(0.0, 1.0);
            let fill_w = (inner_w * frac).max(0.0);

            (o.rect)(o.ctx, track_x, track_y, inner_w, track_h, 1.0, 1.0, 1.0, 0.16, track_h * 0.5);
            if fill_w > 0.5 {
                if has_v25 {
                    let corners = [accent_bot, accent_top, accent_top, accent_bot];
                    (o.rect_gradient)(o.ctx, track_x, track_y, fill_w, track_h, corners.as_ptr());
                } else {
                    (o.rect)(o.ctx, track_x, track_y, fill_w, track_h, accent_top[0], accent_top[1], accent_top[2], 1.0, track_h * 0.5);
                }
            }

            let preset_scale = 0.65 * ts;
            for (preset, name) in [(PRESET_LOW, "LOW"), (PRESET_MEDIUM, "MED"), (PRESET_HIGH, "HIGH")] {
                let tx = track_x + inner_w * (preset as f32 / 100.0);
                let active = pct == preset;
                (o.line)(
                    o.ctx,
                    tx,
                    track_y + track_h + 3.0 * u,
                    tx,
                    track_y + track_h + 8.0 * u,
                    1.0,
                    1.0,
                    1.0,
                    if active { 0.95 } else { 0.30 },
                    1.2 * u,
                );
                (o.text)(
                    o.ctx,
                    tx,
                    track_y + track_h + 10.0 * u,
                    Utf8::new(name),
                    preset_scale,
                    1.0,
                    1.0,
                    1.0,
                    if active { 0.95 } else { 0.45 },
                    if preset == PRESET_HIGH { 2 } else { 1 },
                );
            }

            let thumb_x = track_x + fill_w;
            let thumb_y = track_y + track_h * 0.5;
            if has_v25 {
                (o.circle)(o.ctx, thumb_x, thumb_y, 12.0 * u, 0.95, 0.36, 0.56, 0.28, 0.0);
                (o.circle)(o.ctx, thumb_x, thumb_y, 7.5 * u, 1.0, 1.0, 1.0, 1.0, 0.0);
            } else {
                (o.rect)(o.ctx, thumb_x - 6.0 * u, thumb_y - 8.0 * u, 12.0 * u, 16.0 * u, 1.0, 1.0, 1.0, 1.0, 3.0 * u);
            }

            let hint = "L/R +/-1%    SHIFT +/-5%    ENTER / A DONE";
            let hint_scale = 0.66 * ts;
            let hint_h = measure_h(o, hint, hint_scale);
            (o.text)(
                o.ctx,
                x + w * 0.5,
                y + h - 10.0 * u - hint_h,
                Utf8::new(hint),
                hint_scale,
                1.0,
                1.0,
                1.0,
                0.52,
                1,
            );
        } else if show_toast {
            let label = format!("OMNI VOLUME  {pct}%");
            let toast_scale = 0.86 * ts;
            let mut text_w = 0.0f32;
            let mut text_h = 0.0f32;
            (o.measure)(o.ctx, Utf8::new(&label), toast_scale, &mut text_w, &mut text_h);
            let w = (text_w + 48.0 * u).max(220.0 * u);
            let h = (text_h + 18.0 * u).max(40.0 * u);
            let x = (o.width - w) * 0.5;
            let y = o.height * 0.80;
            let ct = [card_top[0], card_top[1], card_top[2], card_top[3] * toast_alpha];
            let cb = [card_bot[0], card_bot[1], card_bot[2], card_bot[3] * toast_alpha];
            let at = [accent_top[0], accent_top[1], accent_top[2], toast_alpha];
            let ab = [accent_bot[0], accent_bot[1], accent_bot[2], toast_alpha];
            if has_v25 {
                let corners = [ct, ct, cb, cb];
                (o.rect_gradient)(o.ctx, x, y, w, h, corners.as_ptr());
                let accent = [at, at, ab, ab];
                (o.rect_gradient)(o.ctx, x, y, 4.0 * u, h, accent.as_ptr());
            } else {
                (o.rect)(o.ctx, x, y, w, h, 0.07, 0.05, 0.08, 0.90 * toast_alpha, 5.0 * u);
            }
            (o.outline)(o.ctx, x, y, w, h, 1.0, 1.0, 1.0, 0.16 * toast_alpha, 5.0 * u, 1.0 * u);
            (o.text)(
                o.ctx,
                x + w * 0.5,
                y + (h - text_h) * 0.5,
                Utf8::new(&label),
                toast_scale,
                1.0,
                1.0,
                1.0,
                0.95 * toast_alpha,
                1,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn tier_mapping_matches_radio_volume_presets() {
        assert_eq!(Tier::from_loudness(0.25), Tier::Low);
        assert_eq!(Tier::from_loudness(0.35), Tier::Low);
        assert_eq!(Tier::from_loudness(0.50), Tier::Medium);
        assert_eq!(Tier::from_loudness(0.75), Tier::Medium);
        assert_eq!(Tier::from_loudness(0.85), Tier::Medium);
        assert_eq!(Tier::from_loudness(1.00), Tier::High);
        assert_eq!(Tier::Low.preset(), 42);
        assert_eq!(Tier::Medium.preset(), 75);
        assert_eq!(Tier::High.preset(), 100);
    }

    #[test]
    fn parse_percent_clamps_and_rejects_invalid() {
        assert_eq!(parse_percent("0\n"), Some(0));
        assert_eq!(parse_percent(" 73 "), Some(73));
        assert_eq!(parse_percent("150"), Some(100));
        assert_eq!(parse_percent(""), None);
        assert_eq!(parse_percent("-5"), None);
        assert_eq!(parse_percent("abc"), None);
    }

    #[test]
    fn pill_label_shows_preset_or_custom_percent() {
        assert_eq!(format_pill_label(42), "LOW  42%");
        assert_eq!(format_pill_label(75), "MED  75%");
        assert_eq!(format_pill_label(100), "HIGH 100%");
        assert_eq!(format_pill_label(41), "VOL  41%");
    }

    #[test]
    fn toggle_popup_opens_only_when_wheel_selected_and_focused() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        assert!(!can_open_with(0));
        assert!(!can_open_with(SELECTED | FOCUSED));
        assert!(!can_open_with(WHEEL | FOCUSED));
        assert!(!can_open_with(WHEEL | SELECTED | FOCUSED | PAUSED));
        assert!(can_open_with(WHEEL | SELECTED | FOCUSED));

        POPUP_OPEN.store(false, Ordering::Relaxed);
        LAST_FLAGS.store(SELECTED | FOCUSED, Ordering::Relaxed);
        toggle_popup(None);
        assert!(!popup_open());

        LAST_FLAGS.store(WHEEL | SELECTED | FOCUSED, Ordering::Relaxed);
        toggle_popup(None);
        assert!(popup_open());

        // Closing remains allowed even if wheel closes or flickers.
        LAST_FLAGS.store(0, Ordering::Relaxed);
        toggle_popup(None);
        assert!(!popup_open());
    }

    #[test]
    fn sync_native_loudness_ignores_entity_switches_and_inactive_wheel() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let ped = [1u64, 1];
        let car_a = [2u64, 1];
        let car_b = [3u64, 1];
        let active = SELECTED | WHEEL;

        let reset = |pct: u8| {
            PERCENT.store(pct, Ordering::Relaxed);
            TOAST_UNTIL.store(0, Ordering::Relaxed);
            let mut st = lock();
            st.path = None;
            st.dirty = false;
            st.last_entity = None;
            st.last_tier = None;
        };

        // 1. Entering a vehicle whose native loudness is 1.0 (HIGH) keeps custom 55%.
        reset(55);
        sync_native_loudness(None, ped, false, 0.75, true, active);
        assert_eq!(percent(), 55);
        sync_native_loudness(None, car_a, true, 1.0, true, active);
        assert_eq!(percent(), 55);
        assert_eq!(TOAST_UNTIL.load(Ordering::Relaxed), 0);

        // 2. Switching from car A (LOW) to car B (HIGH) keeps custom 55%.
        sync_native_loudness(None, car_a, true, 0.25, false, SELECTED);
        assert_eq!(percent(), 55);
        sync_native_loudness(None, car_b, true, 1.0, true, active);
        assert_eq!(percent(), 55);

        // 3. Vehicle returning 0.0 on first frame then 1.0 later keeps custom 60%.
        reset(60);
        sync_native_loudness(None, ped, false, 0.75, false, 0);
        sync_native_loudness(None, car_a, true, 0.0, true, active);
        assert_eq!(percent(), 60);
        sync_native_loudness(None, car_a, true, 1.0, true, active);
        assert_eq!(percent(), 60);

        // 4. Same entity changing tier while wheel is closed keeps custom 60%.
        sync_native_loudness(None, car_a, true, 0.25, false, SELECTED);
        assert_eq!(percent(), 60);

        // 5. Same entity changing tier with wheel open + Folia selected updates preset & toast.
        sync_native_loudness(None, car_a, true, 1.0, true, active);
        assert_eq!(percent(), PRESET_HIGH);
        assert!(TOAST_UNTIL.load(Ordering::Relaxed) > 0);

        sync_native_loudness(None, car_a, true, 0.25, true, active);
        assert_eq!(percent(), PRESET_LOW);

        sync_native_loudness(None, car_a, true, 0.75, true, active);
        assert_eq!(percent(), PRESET_MEDIUM);
    }

    #[test]
    fn hold_repeat_accelerates_cleanly() {
        let mut r = HoldRepeat::default();
        assert_eq!(r.step(1, 0), 1);
        assert_eq!(r.step(1, REPEAT_INITIAL_NS - 1), 0);
        assert_eq!(r.step(1, REPEAT_INITIAL_NS), 1);
        assert_eq!(r.step(1, REPEAT_INITIAL_NS + REPEAT_INTERVAL_NS - 1), 0);
        assert_eq!(r.step(1, REPEAT_INITIAL_NS + REPEAT_INTERVAL_NS), 1);
        assert_eq!(r.step(-1, REPEAT_INITIAL_NS + REPEAT_INTERVAL_NS + 1), -1);
        assert_eq!(r.step(0, 1_000_000_000), 0);
    }

    #[test]
    fn popup_auto_closes_after_idle_timeout_and_immediately_on_pause_or_blur() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let active = WHEEL | SELECTED | FOCUSED;
        let start = 1_000_000_000u64;

        // Before 3s of inactivity, stays open regardless of wheel state.
        assert!(!should_close_after_idle(active, start + IDLE_CLOSE_NS - 1, start));
        assert!(!should_close_after_idle(FOCUSED, start + IDLE_CLOSE_NS - 1, start));

        // At 3s without any volume adjustment, closes cleanly even with wheel open.
        assert!(should_close_after_idle(active, start + IDLE_CLOSE_NS, start));
        assert!(should_close_after_idle(FOCUSED, start + IDLE_CLOSE_NS, start));

        // Refreshing last_adjust_at (e.g., tapping every 1s for 15s) keeps popup open.
        let mut last = start;
        for step in 1..=15u64 {
            let t = start + step * 1_000_000_000;
            assert!(!should_close_after_idle(FOCUSED, t, last));
            last = t;
        }
        // Pausing for 3s after the last tap closes it.
        assert!(should_close_after_idle(FOCUSED, last + IDLE_CLOSE_NS, last));

        // Pause or focus loss closes immediately.
        assert!(should_close_after_idle(active | PAUSED, start + 10, start));
        assert!(should_close_after_idle(WHEEL | SELECTED, start + 10, start));
    }

    #[test]
    fn left_stick_never_adjusts_volume_or_masks_pad() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        POPUP_OPEN.store(true, Ordering::Relaxed);
        {
            let mut st = lock();
            st.pad_dir = 0;
            st.active_pad_slot = None;
            st.last_adjust_at = 1_000;
        }
        for flags in [FOCUSED, WHEEL | SELECTED | FOCUSED] {
            LAST_FLAGS.store(flags, Ordering::Relaxed);
            for i in 0..300u64 {
                let consumed = on_gamepad(None, 0, true, 0, 0.75);
                assert_eq!(consumed, PAD_BLOCK_MASK, "left stick must never capture the full controller");
                let st = lock();
                assert_eq!(st.pad_dir, 0, "left stick must never adjust volume");
                assert_eq!(st.last_adjust_at, 1_000, "steering must not refresh idle timer");
                drop(st);
                let t = 1_000 + i * 100_000_000;
                if should_close_after_idle(flags, t, 1_000) {
                    POPUP_OPEN.store(false, Ordering::Relaxed);
                    break;
                }
            }
            assert!(!POPUP_OPEN.load(Ordering::Relaxed), "popup must close after 3s idle while steering");
            POPUP_OPEN.store(true, Ordering::Relaxed);
        }
        POPUP_OPEN.store(false, Ordering::Relaxed);
    }

    #[test]
    fn disconnecting_controlling_pad_clears_latched_direction() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        POPUP_OPEN.store(true, Ordering::Relaxed);
        LAST_FLAGS.store(WHEEL | SELECTED | FOCUSED, Ordering::Relaxed);
        PERCENT.store(75, Ordering::Relaxed);
        assert_eq!(on_gamepad(None, 0, true, PAD_DPAD_RIGHT, 0.0), PAD_BLOCK_MASK);
        assert_eq!(lock().pad_dir, 1);

        // Disconnect pad 0 mid-adjustment.
        assert_eq!(on_gamepad(None, 0, false, 0, 0.0), 0);
        {
            let st = lock();
            assert_eq!(st.pad_dir, 0);
            assert_eq!(st.active_pad_slot, None);
        }
        assert!(!should_close_after_idle(FOCUSED, 1_000 + IDLE_CLOSE_NS - 1, 1_000));
        assert!(should_close_after_idle(FOCUSED, 1_000 + IDLE_CLOSE_NS, 1_000));
        POPUP_OPEN.store(false, Ordering::Relaxed);
    }

    #[test]
    fn config_self_echo_does_not_trigger_toast_or_overwrite() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        PERCENT.store(75, Ordering::Relaxed);
        TOAST_UNTIL.store(0, Ordering::Relaxed);
        POPUP_OPEN.store(false, Ordering::Relaxed);
        {
            let mut st = lock();
            st.sent_configs.clear();
            record_sent_config_at(&mut st, 33, 1_000_000_000);
        }
        // Delayed echo arriving on a later tick after popup already closed is ignored.
        {
            let mut st = lock();
            assert!(consume_sent_config_echo_at(&mut st, 33, 1_200_000_000));
            assert!(!consume_sent_config_echo_at(&mut st, 33, 1_300_000_000));
        }
        // Expired echo is not matched.
        {
            let mut st = lock();
            record_sent_config_at(&mut st, 44, 1_000_000_000);
            assert!(!consume_sent_config_echo_at(
                &mut st,
                44,
                1_000_000_000 + SELF_ECHO_WINDOW_NS + 1
            ));
        }

        // External config update while popup is open updates percent without setting toast.
        POPUP_OPEN.store(true, Ordering::Relaxed);
        set_from_config(60);
        assert_eq!(percent(), 60);
        assert_eq!(TOAST_UNTIL.load(Ordering::Relaxed), 0);
        POPUP_OPEN.store(false, Ordering::Relaxed);
    }

    #[test]
    fn ctrl_alt_chords_pass_through_and_close_clears_shift() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        POPUP_OPEN.store(true, Ordering::Relaxed);
        {
            let mut st = lock();
            st.key_left = false;
            st.key_right = false;
            st.shift = true;
        }
        // Alt+Enter, Ctrl+Left, Ctrl+Esc must not be consumed or close the popup.
        assert!(!on_key(None, VK_RETURN, true, MOD_ALT));
        assert!(!on_key(None, VK_LEFT, true, MOD_CTRL));
        assert!(!on_key(None, VK_ESCAPE, true, MOD_CTRL));
        assert!(POPUP_OPEN.load(Ordering::Relaxed));
        assert!(!lock().key_left);

        // Plain Esc consumes the key, closes the popup, and clears cached shift.
        assert!(on_key(None, VK_ESCAPE, true, 0));
        assert!(!POPUP_OPEN.load(Ordering::Relaxed));
        assert!(!lock().shift);
        assert!(on_key(None, VK_ESCAPE, false, 0)); // release Esc latch

        // Holding Left then releasing while Ctrl is held still clears key_left.
        POPUP_OPEN.store(true, Ordering::Relaxed);
        assert!(on_key(None, VK_LEFT, true, 0));
        assert!(lock().key_left);
        assert!(!on_key(None, VK_LEFT, false, MOD_CTRL));
        assert!(!lock().key_left);
        POPUP_OPEN.store(false, Ordering::Relaxed);
    }

    #[test]
    fn closing_with_pad_ab_swallows_until_release_then_passes_next_press() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        LAST_FLAGS.store(WHEEL | SELECTED | FOCUSED, Ordering::Relaxed);
        {
            let mut st = lock();
            st.swallow_pad = [0; MAX_PAD_SLOTS];
            st.last_pad_buttons = [0; MAX_PAD_SLOTS];
            st.active_pad_slot = None;
            st.pad_dir = 0;
        }
        // Test both B (back) and A (confirm).
        for btn in [PAD_B, PAD_A] {
            POPUP_OPEN.store(true, Ordering::Relaxed);
            // Closing frame blocks all nav buttons.
            assert_eq!(on_gamepad(None, 0, true, btn, 0.0), PAD_BLOCK_MASK);
            assert!(!POPUP_OPEN.load(Ordering::Relaxed));
            // Held button across subsequent polls MUST stay masked (no synthetic rising edge).
            for _ in 0..5 {
                assert_eq!(on_gamepad(None, 0, true, btn, 0.0), btn);
            }
            // Releasing clears the latch.
            assert_eq!(on_gamepad(None, 0, true, 0, 0.0), 0);
            assert_eq!(lock().swallow_pad[0], 0);
            // Next fresh press goes straight through to the title.
            assert_eq!(on_gamepad(None, 0, true, btn, 0.0), 0);
        }
    }

    #[test]
    fn closing_with_key_return_escape_swallows_until_release() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        lock().swallow_keys = 0;
        for vk in [VK_RETURN, VK_ESCAPE] {
            POPUP_OPEN.store(true, Ordering::Relaxed);
            // Press closes popup and consumes key.
            assert!(on_key(None, vk, true, 0));
            assert!(!POPUP_OPEN.load(Ordering::Relaxed));
            // Repeat while held stays consumed.
            assert!(on_key(None, vk, true, 0));
            // Release consumes up edge and clears latch.
            assert!(on_key(None, vk, false, 0));
            assert_eq!(lock().swallow_keys, 0);
            // Next press is no longer consumed.
            assert!(!on_key(None, vk, true, 0));
        }
    }

    #[test]
    fn idle_second_pad_does_not_clear_controlling_pad_direction() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        POPUP_OPEN.store(true, Ordering::Relaxed);
        LAST_FLAGS.store(WHEEL | SELECTED | FOCUSED, Ordering::Relaxed);
        {
            let mut st = lock();
            st.pad_dir = 0;
            st.active_pad_slot = None;
        }
        assert_eq!(on_gamepad(None, 0, true, PAD_DPAD_RIGHT, 0.0), PAD_BLOCK_MASK);
        // Idle slot 1 must not clobber slot 0's held direction or ownership.
        assert_eq!(on_gamepad(None, 1, true, 0, 0.0), PAD_BLOCK_MASK);
        {
            let st = lock();
            assert_eq!(st.pad_dir, 1);
            assert_eq!(st.active_pad_slot, Some(0));
        }
        // Steering on non-owning slot 1 must not return full-pad capture either.
        assert_eq!(on_gamepad(None, 1, true, 0, 0.85), PAD_BLOCK_MASK);
        // Releasing slot 0 frees ownership cleanly.
        assert_eq!(on_gamepad(None, 0, true, 0, 0.0), PAD_BLOCK_MASK);
        assert_eq!(lock().pad_dir, 0);
        assert_eq!(lock().active_pad_slot, None);
        POPUP_OPEN.store(false, Ordering::Relaxed);
    }

    #[test]
    fn empty_pad_slot_polls_do_not_reset_keyboard_repeat() {
        let _g = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        POPUP_OPEN.store(true, Ordering::Relaxed);
        LAST_FLAGS.store(FOCUSED, Ordering::Relaxed);
        {
            let mut st = lock();
            st.repeat = HoldRepeat::default();
            st.key_left = false;
            st.key_right = false;
            st.pad_dir = 0;
            st.active_pad_slot = None;
            st.swallow_keys = 0;
        }

        // Press keyboard Right; no gamepad owns the popup.
        assert!(on_key(None, VK_RIGHT, true, 0));
        let t0 = 1_000_000_000u64;
        assert_eq!(lock().repeat.step(1, t0), 1);

        // Interleave empty-slot polls (0..4) every 8 ms during the 260 ms initial hold delay.
        let mut t = t0;
        for _ in 0..30 {
            t += 8_000_000; // 240 ms total (< REPEAT_INITIAL_NS)
            for slot in 0..4 {
                assert_eq!(on_gamepad(None, slot, false, 0, 0.0), 0);
            }
            let step = {
                let mut st = lock();
                assert!(st.key_right);
                let dir = i8::from(st.key_right) - i8::from(st.key_left);
                st.repeat.step(dir, t)
            };
            assert_eq!(step, 0, "empty slot poll must not reset HoldRepeat before initial delay");
        }

        // Reaching REPEAT_INITIAL_NS fires exactly once; empty polls must not disrupt REPEAT_INTERVAL_NS.
        assert_eq!(lock().repeat.step(1, t0 + REPEAT_INITIAL_NS), 1);
        for slot in 0..4 {
            assert_eq!(on_gamepad(None, slot, false, 0, 0.0), 0);
        }
        assert_eq!(
            lock().repeat.step(1, t0 + REPEAT_INITIAL_NS + REPEAT_INTERVAL_NS - 1),
            0
        );
        assert_eq!(
            lock().repeat.step(1, t0 + REPEAT_INITIAL_NS + REPEAT_INTERVAL_NS),
            1
        );

        assert!(on_key(None, VK_RIGHT, false, 0));
        POPUP_OPEN.store(false, Ordering::Relaxed);
    }
}
