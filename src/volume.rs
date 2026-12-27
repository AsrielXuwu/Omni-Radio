// SPDX-License-Identifier: GPL-3.0-or-later
// Fine-grained Omni Radio DSP volume (0..=100%), synced with PengVIn's native Mods settings
// slider and rebindable hotkey action, native GET_ENTITY_RADIO_LOUDNESS tiers, GTA VI-style
// fine volume overlay bar, and radio wheel percentage pill.
use crate::{
    Services,
    backend::{FOCUSED, PAUSED, SELECTED, WHEEL, now},
};
use pengvin_mod::overlay::{Overlay, Utf8};
use std::{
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
const STICK_THRESHOLD: f32 = 0.55;

const PREV_ZH_PNG: &[u8] = include_bytes!("../assets/prev_zh.png");
const NEXT_ZH_PNG: &[u8] = include_bytes!("../assets/next_zh.png");
const PREV_ZH_KEY: u64 = 0x4f4d4e49_50524556;
const NEXT_ZH_KEY: u64 = 0x4f4d4e49_4e455854;
const PREV_ZH_ASPECT: f32 = 136.0 / 47.0;
const NEXT_ZH_ASPECT: f32 = 136.0 / 47.0;
static LABELS_LOADED: AtomicBool = AtomicBool::new(false);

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
    repeat: HoldRepeat,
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
    repeat: HoldRepeat { dir: 0, next_at: 0 },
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
    st.repeat = HoldRepeat::default();
}

pub fn bind_config_id(id: u32) {
    CONFIG_ID.store(id, Ordering::Relaxed);
}

pub fn set_from_config(val: i64) {
    let pct = val.clamp(0, 100) as u8;
    PERCENT.store(pct, Ordering::Relaxed);
    let to_save = {
        let st = lock();
        TOAST_UNTIL.store(now() + TOAST_DURATION_NS, Ordering::Relaxed);
        st.path.clone().map(|p| (p, pct))
    };
    if let Some((path, pct)) = to_save {
        persist(&path, pct);
    }
}

fn sync_config_to_host(s: &Services, pct: u8) {
    let id = CONFIG_ID.load(Ordering::Relaxed);
    if id != 0 {
        let _ = s.host.config().set_int(id, i64::from(pct));
    }
}

pub fn reset_on_shutdown() {
    POPUP_OPEN.store(false, Ordering::Relaxed);
    LABELS_LOADED.store(false, Ordering::Relaxed);
    let to_save = {
        let mut st = lock();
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

pub fn toggle_popup(s: Option<&Services>) {
    let was_open = POPUP_OPEN.load(Ordering::Relaxed);
    if !was_open && !can_open_with(LAST_FLAGS.load(Ordering::Relaxed)) {
        return;
    }
    let now_open = !was_open;
    POPUP_OPEN.store(now_open, Ordering::Relaxed);
    let mut to_save = None;
    {
        let mut st = lock();
        st.repeat = HoldRepeat::default();
        st.key_left = false;
        st.key_right = false;
        st.pad_dir = 0;
        if !now_open && st.dirty {
            st.dirty = false;
            to_save = st.path.clone().map(|p| (p, PERCENT.load(Ordering::Relaxed)));
        }
    }
    if let Some((path, pct)) = to_save {
        persist(&path, pct);
        if let Some(s) = s {
            sync_config_to_host(s, pct);
        }
    }
}

pub fn close_popup(s: Option<&Services>) {
    if !POPUP_OPEN.swap(false, Ordering::Relaxed) {
        return;
    }
    let to_save = {
        let mut st = lock();
        st.repeat = HoldRepeat::default();
        st.key_left = false;
        st.key_right = false;
        st.pad_dir = 0;
        if st.dirty {
            st.dirty = false;
            st.path.clone().map(|p| (p, PERCENT.load(Ordering::Relaxed)))
        } else {
            None
        }
    };
    if let Some((path, pct)) = to_save {
        persist(&path, pct);
        if let Some(s) = s {
            sync_config_to_host(s, pct);
        }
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

/// Handles keyboard edges in ABI v1.9. Returns `true` to consume the key from the title.
pub fn on_key(s: Option<&Services>, vk: u8, down: bool, _modifiers: u8) -> bool {
    if vk == VK_SHIFT || vk == VK_LSHIFT || vk == VK_RSHIFT {
        lock().shift = down;
        return false;
    }
    if !POPUP_OPEN.load(Ordering::Relaxed) {
        return false;
    }
    match vk {
        VK_LEFT => {
            lock().key_left = down;
            true
        }
        VK_RIGHT => {
            lock().key_right = down;
            true
        }
        VK_RETURN | VK_ESCAPE => {
            if down {
                close_popup(s);
            }
            true
        }
        _ => false,
    }
}

/// Handles gamepad state in ABI v1.9. Returns consumed button bitmask.
pub fn on_gamepad(s: Option<&Services>, buttons: u32, left_x: f32) -> u32 {
    if !POPUP_OPEN.load(Ordering::Relaxed) {
        return 0;
    }
    let left = buttons & PAD_DPAD_LEFT != 0 || left_x < -STICK_THRESHOLD;
    let right = buttons & PAD_DPAD_RIGHT != 0 || left_x > STICK_THRESHOLD;
    lock().pad_dir = i8::from(right) - i8::from(left);
    if buttons & (PAD_A | PAD_B) != 0 {
        close_popup(s);
    }
    if left_x.abs() > STICK_THRESHOLD {
        u32::MAX
    } else {
        PAD_BLOCK_MASK
    }
}

/// Advances step repeats and closes the popup cleanly only on pause or focus loss
/// (NOT on single-frame radio wheel flickers!).
pub fn tick(s: &Services, flags: u32) {
    LAST_FLAGS.store(flags, Ordering::Relaxed);
    if !POPUP_OPEN.load(Ordering::Relaxed) {
        return;
    }
    if flags & FOCUSED == 0 || flags & PAUSED != 0 {
        close_popup(Some(s));
        return;
    }
    let t = now();
    let changed = {
        let mut st = lock();
        let key_dir = i8::from(st.key_right) - i8::from(st.key_left);
        let dir = if key_dir != 0 { key_dir } else { st.pad_dir };
        let step = st.repeat.step(dir, t);
        if step != 0 {
            let cur = PERCENT.load(Ordering::Relaxed);
            let delta = if st.shift { 5i16 } else { 1i16 } * step as i16;
            let next = (cur as i16 + delta).clamp(0, 100) as u8;
            if next != cur {
                PERCENT.store(next, Ordering::Relaxed);
                st.dirty = true;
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
    s.host.input().block_title(pengvin_mod::input::BLOCK_PAD_NAV);
    for vk in [VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE] {
        s.host.input_ext().block_key(vk);
    }
    let _ = SELECTED | WHEEL;
}

fn format_pill_label(pct: u8) -> String {
    match pct {
        PRESET_LOW => "LOW  42%".to_owned(),
        PRESET_MEDIUM => "MED  75%".to_owned(),
        PRESET_HIGH => "HIGH 100%".to_owned(),
        _ => format!("VOL  {pct}%"),
    }
}

pub fn draw_overlay(o: &Overlay, wheel_tile: Option<(f32, f32, f32, f32)>) {
    let open = POPUP_OPEN.load(Ordering::Relaxed);
    let toast_until = TOAST_UNTIL.load(Ordering::Relaxed);
    let t = now();
    let toast_left = toast_until.saturating_sub(t);
    let show_toast = !open && toast_left > 0;
    if !open && !show_toast && wheel_tile.is_none() {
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
        // 1. Live volume pill directly beneath the selected Folia cover tile on the radio wheel.
        if let Some((tx, ty, tw, th)) = wheel_tile {
            let pill = format_pill_label(pct);
            let pill_scale = 0.78 * ts;
            let mut text_w = 0.0f32;
            let mut text_h = 0.0f32;
            (o.measure)(o.ctx, Utf8::new(&pill), pill_scale, &mut text_w, &mut text_h);
            let pw = (text_w + 26.0 * u).max(tw * 0.85).max(112.0 * u);
            let ph = (text_h + 12.0 * u).max(28.0 * u);
            let px = tx + (tw - pw) * 0.5;
            let py = ty + th + 6.0 * u;
            if py + ph <= o.height {
                if has_v25 {
                    let bg = [card_top, card_top, card_bot, card_bot];
                    (o.rect_gradient)(o.ctx, px, py, pw, ph, bg.as_ptr());
                    let bar = [accent_top, accent_top, accent_bot, accent_bot];
                    (o.rect_gradient)(o.ctx, px, py, 3.5 * u, ph, bar.as_ptr());
                } else {
                    (o.rect)(o.ctx, px, py, pw, ph, 0.07, 0.05, 0.08, 0.90, 4.0 * u);
                }
                (o.outline)(o.ctx, px, py, pw, ph, 1.0, 1.0, 1.0, 0.18, 4.0 * u, 1.0 * u);
                (o.text)(
                    o.ctx,
                    px + pw * 0.5,
                    py + (ph - text_h) * 0.5,
                    Utf8::new(&pill),
                    pill_scale,
                    1.0,
                    1.0,
                    1.0,
                    0.96,
                    1,
                );
            }

            // 1b. Skip-track hint pill directly beneath the volume pill (matching style & scale).
            let py2 = py + ph + 4.0 * u;
            let ph2 = (26.0 * u).max(text_h + 11.0 * u);
            if py2 + ph2 <= o.height {
                if !LABELS_LOADED.load(Ordering::Relaxed) {
                    let (mut iw, mut ih) = (0u32, 0u32);
                    let ok_p = (o.image_load_memory)(
                        o.ctx,
                        PREV_ZH_KEY,
                        PREV_ZH_PNG.as_ptr(),
                        PREV_ZH_PNG.len(),
                        &mut iw,
                        &mut ih,
                    ) != 0;
                    let ok_n = (o.image_load_memory)(
                        o.ctx,
                        NEXT_ZH_KEY,
                        NEXT_ZH_PNG.as_ptr(),
                        NEXT_ZH_PNG.len(),
                        &mut iw,
                        &mut ih,
                    ) != 0;
                    if ok_p && ok_n {
                        LABELS_LOADED.store(true, Ordering::Relaxed);
                    }
                }
                let flags = LAST_FLAGS.load(Ordering::Relaxed);
                let powered = flags & crate::backend::POWERED != 0;
                let caps = crate::skip::caps();
                let can_prev = powered && (caps & (crate::skip::CAP_CONTROL | crate::skip::CAP_PREV) == (crate::skip::CAP_CONTROL | crate::skip::CAP_PREV));
                let can_next = powered && (caps & (crate::skip::CAP_CONTROL | crate::skip::CAP_NEXT) == (crate::skip::CAP_CONTROL | crate::skip::CAP_NEXT));
                let (flash_prev, flash_next) = crate::skip::flash_states(t);
                let (prev_key, next_key) = crate::skip::hint_labels(crate::SERVICES.get().map(|s| s.host), t);

                let hint_scale = 0.72 * ts;
                let mut pw_k = 0.0f32;
                let mut ph_k = 0.0f32;
                (o.measure)(o.ctx, Utf8::new(&prev_key), hint_scale, &mut pw_k, &mut ph_k);
                let mut nw_k = 0.0f32;
                let mut nh_k = 0.0f32;
                (o.measure)(o.ctx, Utf8::new(&next_key), hint_scale, &mut nw_k, &mut nh_k);

                let glyph_h = (ph_k.max(nh_k) * 1.05).max(13.0 * u);
                let prev_gw = glyph_h * PREV_ZH_ASPECT;
                let next_gw = glyph_h * NEXT_ZH_ASPECT;
                let key_gap = 4.0 * u;
                let sep_pad = 10.0 * u;
                let pad_h = 11.0 * u;
                let content_w = pw_k + key_gap + prev_gw + sep_pad * 2.0 + nw_k + key_gap + next_gw;
                let pw2 = (content_w + pad_h * 2.0).max(pw);
                let px2 = tx + (tw - pw2) * 0.5;
                let x_start = px2 + (pw2 - content_w) * 0.5;

                if has_v25 {
                    let bg = [card_top, card_top, card_bot, card_bot];
                    (o.rect_gradient)(o.ctx, px2, py2, pw2, ph2, bg.as_ptr());
                    let bar = [accent_top, accent_top, accent_bot, accent_bot];
                    (o.rect_gradient)(o.ctx, px2, py2, 3.5 * u, ph2, bar.as_ptr());
                } else {
                    (o.rect)(o.ctx, px2, py2, pw2, ph2, 0.07, 0.05, 0.08, 0.90, 4.0 * u);
                }
                (o.outline)(o.ctx, px2, py2, pw2, ph2, 1.0, 1.0, 1.0, 0.18, 4.0 * u, 1.0 * u);

                let prev_col = if flash_prev {
                    accent_top
                } else {
                    [1.0, 1.0, 1.0, if can_prev { 0.95 } else { 0.35 }]
                };
                let next_col = if flash_next {
                    accent_top
                } else {
                    [1.0, 1.0, 1.0, if can_next { 0.95 } else { 0.35 }]
                };
                let glyph_y = py2 + (ph2 - glyph_h) * 0.5;

                (o.text)(
                    o.ctx,
                    x_start,
                    py2 + (ph2 - ph_k) * 0.5,
                    Utf8::new(&prev_key),
                    hint_scale,
                    prev_col[0],
                    prev_col[1],
                    prev_col[2],
                    prev_col[3],
                    0,
                );
                let prev_gx = x_start + pw_k + key_gap;
                if LABELS_LOADED.load(Ordering::Relaxed) {
                    (o.image_draw_memory)(
                        o.ctx,
                        PREV_ZH_KEY,
                        prev_gx,
                        glyph_y,
                        prev_gw,
                        glyph_h,
                        prev_col[0],
                        prev_col[1],
                        prev_col[2],
                        prev_col[3],
                        0,
                    );
                }

                let sep_x = prev_gx + prev_gw + sep_pad;
                (o.line)(
                    o.ctx,
                    sep_x,
                    py2 + 5.0 * u,
                    sep_x,
                    py2 + ph2 - 5.0 * u,
                    1.0,
                    1.0,
                    1.0,
                    0.26,
                    1.0 * u,
                );

                let next_kx = sep_x + sep_pad;
                (o.text)(
                    o.ctx,
                    next_kx,
                    py2 + (ph2 - nh_k) * 0.5,
                    Utf8::new(&next_key),
                    hint_scale,
                    next_col[0],
                    next_col[1],
                    next_col[2],
                    next_col[3],
                    0,
                );
                let next_gx = next_kx + nw_k + key_gap;
                if LABELS_LOADED.load(Ordering::Relaxed) {
                    (o.image_draw_memory)(
                        o.ctx,
                        NEXT_ZH_KEY,
                        next_gx,
                        glyph_y,
                        next_gw,
                        glyph_h,
                        next_col[0],
                        next_col[1],
                        next_col[2],
                        next_col[3],
                        0,
                    );
                }
            }
        }

        // 2. GTA VI / Vice City-style fine-grained percentage popup bar.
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
        static GUARD: Mutex<()> = Mutex::new(());
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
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
}
