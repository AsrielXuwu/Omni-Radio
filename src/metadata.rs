// SPDX-License-Identifier: GPL-3.0-or-later
// Layout-refresh contracts from MetadataPreview.h / MetadataUiPass.h.
use crate::{
    LIFETIME, SERVICES, Services,
    backend::{Info, now, radio_on},
    title::HOOK_GATE,
};
use pengvin_mod::hooks::{Hooks, Regs};
use std::{
    cell::{Cell, RefCell},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
};
const MEDIA: u32 = 0xf73ec61a;
const SONG: u32 = 0x9809dd82;
const ARTIST: u32 = 0x9cd9cb41;
const TEXT: u32 = 0xb5a7cd47;
const RAW: u32 = 0x6844ca32;
#[derive(Default, Clone, Copy)]
pub struct Hints {
    pub station: u32,
    pub prompt: u32,
    pub volume: u32,
    pub style_off: u32,
    pub label_at: u64,
    pub prompt_at: u64,
}
#[derive(Default)]
struct Ui {
    on_foot: bool,
    powered: bool,
    info: Info,
    hints: Hints,
}
static UI: Mutex<Ui> = Mutex::new(Ui {
    on_foot: false,
    powered: false,
    info: Info {
        size: 0,
        abi: 0,
        title: [0; 512],
        artist: [0; 512],
        status: [0; 256],
        captured: 0,
        rendered: 0,
        underruns: 0,
        overruns: 0,
        routed: 0,
        playing: 0,
        artwork_revision: 0,
    },
    hints: Hints {
        station: 0,
        prompt: 0,
        volume: 0,
        style_off: 0,
        label_at: 0,
        prompt_at: 0,
    },
});
thread_local! { static SETTING:Cell<bool>=const {Cell::new(false)}; }
struct WrittenText {
    context: usize,
    slots: usize,
    index: usize,
    widget: usize,
    original: Vec<u8>,
    value: Vec<u8>,
}
thread_local! {
    static WRITTEN: RefCell<[Option<WrittenText>; 4]> = const { RefCell::new([None, None, None, None]) };
}
// Cached lock-free pointers for drawing the native-style Prev/Next prompt directly beneath
// the game's VOLUME (Y) prompt row without shifting it.
static VOL_WIDGET: AtomicUsize = AtomicUsize::new(0);
static VOL_NAME: AtomicU32 = AtomicU32::new(0);
static VOL_ROOT: AtomicUsize = AtomicUsize::new(0);
static VOL_RECT_LOGGED: AtomicBool = AtomicBool::new(false);
thread_local! {
    static VOL_SLOT: Cell<Option<(usize, usize, u32)>> = const { Cell::new(None) };
}

fn clear_vol_prompt_ptr() {
    VOL_WIDGET.store(0, Ordering::Relaxed);
    VOL_NAME.store(0, Ordering::Relaxed);
    VOL_ROOT.store(0, Ordering::Relaxed);
    VOL_RECT_LOGGED.store(false, Ordering::Relaxed);
}

fn strip_ui_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        if ch == '~' {
            in_tag = !in_tag;
        } else if !in_tag {
            out.push(ch);
        }
    }
    out
}

fn strip_percent_suffix(s: &str) -> &str {
    // Strip trailing " (N%)" appended by Omni Radio (0..=100).
    let trimmed = s.trim_end();
    let Some(no_close) = trimmed.strip_suffix("%)") else {
        return s;
    };
    let Some(open) = no_close.rfind(" (") else {
        return s;
    };
    let digits = &no_close[open + 2..];
    if !digits.is_empty() && digits.len() <= 3 && digits.bytes().all(|b| b.is_ascii_digit()) {
        &trimmed[..open]
    } else {
        s
    }
}

fn is_volume_prompt_text(raw: &[u8]) -> bool {
    let Some(stripped) = raw.strip_suffix(&[0]) else {
        return false;
    };
    let Ok(s) = std::str::from_utf8(stripped) else {
        return false;
    };
    let plain = strip_ui_tags(s);
    let plain = strip_percent_suffix(&plain).trim();
    if plain.is_empty() || plain.chars().count() > 40 {
        return false;
    }
    let lower = plain.to_ascii_lowercase();
    let has_zh_label = plain.contains("音量");
    let has_zh_tier = plain.contains('低') || plain.contains('中') || plain.contains('高');
    if has_zh_label && has_zh_tier {
        return true;
    }
    let has_en_label = lower.contains("volume") || lower.contains("volumen");
    let has_en_tier = ["low", "medium", "mid", "high", "loud", "quiet", "normal", "bajo", "medio", "alto"]
        .iter()
        .any(|t| lower.contains(t));
    has_en_label && has_en_tier
}

fn format_volume_with_percent(raw: &[u8], pct: u8) -> Option<Vec<u8>> {
    let stripped = raw.strip_suffix(&[0])?;
    let s = std::str::from_utf8(stripped).ok()?;
    // Keep any trailing ~...~ closing tag intact by inserting " (XX%)" right before it.
    let (body, suffix) = if s.ends_with('~')
        && let Some(prev_tilde) = s[..s.len() - 1].rfind('~')
    {
        (&s[..prev_tilde], &s[prev_tilde..])
    } else {
        (s, "")
    };
    let base = strip_percent_suffix(body);
    let formatted = format!("{base} ({pct}%){suffix}");
    Some(bounded(formatted.as_bytes()))
}

fn read_pos(s: &Services, widget: usize) -> Option<(f32, f32)> {
    let mut b = [0u8; 16];
    s.bytes(widget + 0x118, &mut b)?;
    let x = f32::from_le_bytes(b[8..12].try_into().unwrap());
    let y = f32::from_le_bytes(b[12..16].try_into().unwrap());
    (x.is_finite() && y.is_finite() && x.abs() < 100_000.0 && y.abs() < 100_000.0).then_some((x, y))
}

fn read_rect(s: &Services, widget: usize) -> Option<(f32, f32, f32, f32)> {
    let mut b = [0u8; 16];
    s.bytes(widget + 0x118, &mut b)?;
    let f: [f32; 4] = std::array::from_fn(|i| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()));
    if f.iter().all(|v| v.is_finite() && v.abs() < 100_000.0) && f[0] > 0.0 && f[1] > 0.0 {
        Some((f[2], f[3], f[0], f[1]))
    } else {
        None
    }
}

/// Re-reads the live screen-pixel rect `(x, y, w, h)` of the native VOLUME prompt row
/// for drawing the native-style Prev/Next prompt directly beneath it (Omni station only).
pub fn volume_prompt_rect(s: &Services, width: f32, height: f32) -> Option<(f32, f32, f32, f32)> {
    let widget = VOL_WIDGET.load(Ordering::Relaxed);
    let expected = VOL_NAME.load(Ordering::Relaxed);
    let root = VOL_ROOT.load(Ordering::Relaxed);
    if widget == 0 || root == 0 {
        return None;
    }
    let live_name = name(s, widget);
    let vis = s.u8(widget + 0x155);
    if live_name != Some(expected) || vis != Some(1) {
        if !VOL_RECT_LOGGED.swap(true, Ordering::Relaxed) {
            s.log(&format!(
                "Omni Radio: volume_prompt_rect skipped (name_match={} vis={vis:?})",
                live_name == Some(expected)
            ));
        }
        return None;
    }
    let Some((_, _, rw, rh)) = read_rect(s, root) else {
        if !VOL_RECT_LOGGED.swap(true, Ordering::Relaxed) {
            s.log("Omni Radio: volume_prompt_rect failed (root rect unavailable)");
        }
        return None;
    };
    let Some((_, _, w, h)) = read_rect(s, widget) else {
        if !VOL_RECT_LOGGED.swap(true, Ordering::Relaxed) {
            s.log("Omni Radio: volume_prompt_rect failed (widget rect unavailable)");
        }
        return None;
    };
    // Walk parent chain to compute absolute position in root coordinates (allowing 0x0 containers).
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut cur = widget;
    for _ in 0..32 {
        let Some((cx, cy)) = read_pos(s, cur) else {
            if !VOL_RECT_LOGGED.swap(true, Ordering::Relaxed) {
                s.log("Omni Radio: volume_prompt_rect failed (parent pos unreadable)");
            }
            return None;
        };
        x += cx;
        y += cy;
        if cur == root {
            break;
        }
        let Some(parent) = s.ptr(cur + 0x70) else {
            break;
        };
        if parent == root {
            break;
        }
        cur = parent;
    }
    let out = (
        (x / rw) * width,
        (y / rh) * height,
        (w / rw) * width,
        (h / rh) * height,
    );
    if !VOL_RECT_LOGGED.swap(true, Ordering::Relaxed) {
        s.log(&format!(
            "Omni Radio: volume_prompt_rect=({:.1},{:.1},{:.1},{:.1}) on {:.0}x{:.0}",
            out.0, out.1, out.2, out.3, width, height
        ));
    }
    Some(out)
}
unsafe extern "C" {
    fn sr_portable_prompt(text: *const u8) -> u32;
}
pub fn set_on_foot(on_foot: bool) {
    let mut ui = UI.lock().unwrap_or_else(|e| e.into_inner());
    ui.on_foot = on_foot;
    if !on_foot {
        ui.hints = Hints::default();
    }
}
pub fn hints() -> Hints {
    UI.lock().unwrap_or_else(|e| e.into_inner()).hints
}
pub fn publish(info: Option<Info>, flags: u32) {
    let mut ui = UI.lock().unwrap_or_else(|e| e.into_inner());
    ui.powered = radio_on(flags);
    if let Some(info) = info {
        ui.info = info;
    }
}
pub fn validate(s: &Services) -> bool {
    [
        (
            0x530d5e0,
            &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x8b][..],
        ),
        (
            0x530d3f2,
            &[0x48, 0x89, 0xf1, 0xe8, 0xe6, 0x01, 0x00, 0x00][..],
        ),
        (
            0x530d61d,
            &[
                0x48, 0x8b, 0x86, 0xe8, 0x12, 0x00, 0x00, 0x48, 0x8b, 0x0c, 0xf8,
            ][..],
        ),
        (
            0x22b8850,
            &[
                0x56, 0x48, 0x83, 0xec, 0x30, 0x8b, 0x02, 0x3d, 0x31, 0xca, 0x44, 0x68,
            ][..],
        ),
        (
            0xb84d20,
            &[
                0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0xe8, 0x23, 0x03, 0, 0,
            ][..],
        ),
    ]
    .iter()
    .all(|(r, b)| s.matches(*r, b))
        && s.ptr(s.base + 0x61a2c90 + 0x168) == Some(s.base + 0x22b8850)
}
pub fn stage(s: &Services, hooks: &Hooks) -> bool {
    // Seven bytes are whole, position-independent instructions: push rsi/rdi/rbx; sub rsp,32.
    unsafe {
        hooks.stage_entry(
            s.base + 0x530d5e0,
            &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20],
            Some(layout),
            None,
            0,
            Some(&HOOK_GATE),
        ) && hooks.stage_entry(
            s.base + 0x22b8850,
            &[0x56, 0x48, 0x83, 0xec, 0x30],
            Some(observe_update),
            None,
            0,
            Some(&HOOK_GATE),
        )
    }
}
fn text(s: &Services, widget: usize) -> Option<Vec<u8>> {
    let p = s.u64(widget + 0x190)? as usize;
    if p == 0 {
        return Some(vec![0]);
    }
    let mut out = Vec::new();
    for i in 0..512 {
        let b = s.u8(p + i)?;
        out.push(b);
        if b == 0 {
            return Some(out);
        }
    }
    None
}
fn name(s: &Services, widget: usize) -> Option<u32> {
    if s.ptr(widget)? != s.base + 0x61a2c90 || s.u32(widget + 0x80)? != 0x2c790e9c {
        return None;
    }
    s.u32(widget + 0x134)
}
fn ours(text: &[u8]) -> bool {
    crate::player::is_station_label(text)
}
fn registry(s: &Services, context: usize) -> Option<(usize, usize)> {
    let count = s.u32(context + 0x12e4)? as usize;
    if count == 0 || count > 4096 {
        return None;
    }
    Some((s.ptr(context + 0x12e8)?, count))
}
fn live(s: &Services, context: usize, index: usize, expected: u32) -> Option<usize> {
    let (slots, count) = registry(s, context)?;
    if index >= count {
        return None;
    }
    let widget = s.ptr(slots + index * 8)?;
    (name(s, widget)? == expected && s.u32(widget + 0x130)? as usize == index).then_some(widget)
}
fn bounded(value: &[u8]) -> Vec<u8> {
    let end = value.iter().position(|b| *b == 0).unwrap_or(value.len());
    let mut end = end.min(191);
    while end > 0 && end < value.len() && value[end] & 0xc0 == 0x80 {
        end -= 1
    }
    let mut v = value[..end].to_vec();
    v.push(0);
    v
}
fn owned(s: &Services, context: usize, _label: usize) -> bool {
    // Require authoritative station index agreement so adjacent stations (A->B / E->D)
    // can never briefly inherit Omni's label during carousel scroll transitions.
    crate::title::IS_SELECTED.load(Ordering::Acquire)
        && crate::wheel::selected(s, context) != Some(false)
}
fn bind(
    s: &Services,
    context: usize,
    label: usize,
    index: usize,
    expected: u32,
    value: &[u8],
) -> Option<()> {
    if !owned(s, context, label) {
        return None;
    }
    let widget = live(s, context, index, expected)?;
    let original = text(s, widget)?;
    if original.as_slice() == value {
        return Some(());
    }
    s.call(0x22b8850, &[widget as u64, &TEXT as *const _ as u64])?;
    if live(s, context, index, expected)? != widget || !owned(s, context, label) {
        return None;
    }
    s.call(0xb84d20, &[widget as u64, value.as_ptr() as u64])?;
    if live(s, context, index, expected)? != widget {
        return None;
    }
    if let Some(field) = [MEDIA, SONG, ARTIST]
        .iter()
        .position(|n| *n == expected)
        .or_else(|| (VOL_NAME.load(Ordering::Relaxed) == expected).then_some(3))
    {
        let (slots, _) = registry(s, context)?;
        WRITTEN.with(|written| {
            let mut written = written.borrow_mut();
            let original = match written[field].take() {
                Some(previous)
                    if previous.context == context
                        && previous.slots == slots
                        && previous.index == index
                        && previous.widget == widget
                        && previous.value == original =>
                {
                    previous.original
                }
                _ => original,
            };
            written[field] = Some(WrittenText {
                context,
                slots,
                index,
                widget,
                original,
                value: value.to_vec(),
            });
        });
    }
    s.call(0x22b8850, &[widget as u64, &RAW as *const _ as u64])?;
    Some(())
}
fn clear_written(s: &Services, context: usize, label: usize) {
    clear_vol_prompt_ptr();
    let written = WRITTEN.with(|w| std::mem::take(&mut *w.borrow_mut()));
    let vol_name = VOL_NAME.load(Ordering::Relaxed);
    for (slot_idx, entry) in written.into_iter().enumerate() {
        let Some(entry) = entry else { continue };
        let expected = match slot_idx {
            0 => MEDIA,
            1 => SONG,
            2 => ARTIST,
            _ => vol_name,
        };
        if expected == 0 {
            continue;
        }
        // The title can leave track fields untouched while its radio is off.
        // Remove only our last value in the same live field, never newer native
        // metadata or a replacement widget. Restore native station/volume labels;
        // discard track data rather than restoring an old song belonging to another station.
        if entry.context != context
            || registry(s, context).map(|r| r.0) != Some(entry.slots)
            || live(s, context, entry.index, expected) != Some(entry.widget)
            || text(s, entry.widget).as_deref() != Some(entry.value.as_slice())
            || owned(s, context, label)
            || (expected == SONG && entry.value == b"OFF\0")
        {
            continue;
        }
        let value = if expected == MEDIA || slot_idx == 3 {
            entry.original.as_slice()
        } else {
            b" \0"
        };
        // Match bind()'s full TEXT -> set -> RAW protocol so native alignment & layout stay intact.
        let _ = s.call(0x22b8850, &[entry.widget as u64, &TEXT as *const _ as u64]);
        if live(s, context, entry.index, expected) == Some(entry.widget)
            && text(s, entry.widget).as_deref() == Some(entry.value.as_slice())
            && s.call(0xb84d20, &[entry.widget as u64, value.as_ptr() as u64])
                .is_some()
            && live(s, context, entry.index, expected) == Some(entry.widget)
        {
            let _ = s.call(0x22b8850, &[entry.widget as u64, &RAW as *const _ as u64]);
        }
    }
}
fn refresh(s: &Services, context: usize) -> Option<()> {
    let (slots, count) = registry(s, context)?;
    let (info, powered, on_foot) = {
        let ui = UI.try_lock().ok()?;
        (ui.info.clone(), ui.powered, ui.on_foot)
    };
    let Some(fields) = crate::wheel::fields(s, context, slots, count) else {
        return Some(());
    };
    let mut hint = Hints::default();
    let now = now() / 1_000_000;
    // Throttle the on-foot full widget scan (5 Hz) since native loudness is read directly in title.rs.
    thread_local! { static LAST_SCAN_MS: Cell<u64> = const { Cell::new(0) }; }
    if on_foot && now.saturating_sub(LAST_SCAN_MS.with(Cell::get)) >= 200 {
        LAST_SCAN_MS.with(|c| c.set(now));
        for index in 0..count {
            let Some(widget) = s.ptr(slots + index * 8) else {
                continue;
            };
            if name(s, widget).is_none() {
                continue;
            }
            if let Some(value) = text(s, widget) {
                let p = unsafe { sr_portable_prompt(value.as_ptr()) };
                if p & 255 != 0 {
                    hint.prompt = p & 255;
                    hint.prompt_at = now;
                }
                if p >> 8 != 0 {
                    hint.volume = p >> 8;
                }
            }
        }
    }
    crate::wheel::update(s, context);
    let label = fields[0]?;
    let preview = owned(s, context, label);
    hint.station = if preview { 1 } else { 2 };
    hint.label_at = if hint.station == 1 { now } else { 0 };
    if let Some(song) = fields[1] {
        hint.style_off = u32::from(s.u32(live(s, context, song, SONG)? + 0x12c)? == 0x44fe7615)
    }
    {
        let mut ui = UI.try_lock().ok()?;
        if ui.hints.station == hint.station {
            if hint.volume == 0 {
                hint.volume = ui.hints.volume
            }
            if hint.prompt == 0 {
                hint.prompt = ui.hints.prompt;
                hint.prompt_at = ui.hints.prompt_at
            }
        }
        if ui.on_foot {
            ui.hints = hint;
        }
    }
    if !preview {
        clear_written(s, context, label);
        return Some(());
    }
    // Only overwrite MEDIA when powered off (where the title puts a generic OFF label)
    // or when our own label needs to update after switching Player Preset. When powered on,
    // station_label.rs already supplies the native text object without triggering a relayout.
    let target_media = crate::player::station_display_cbytes();
    let current_media = live(s, context, label, MEDIA).and_then(|w| text(s, w));
    if !powered
        || current_media
            .as_deref()
            .is_some_and(|cur| ours(cur) && cur != target_media)
    {
        bind(s, context, label, label, MEDIA, target_media)?;
    }
    let song = fields[1]?;
    let mut title = if powered {
        bounded(&info.title)
    } else {
        b"OFF\0".to_vec()
    };
    // The silent station template collapses its separate artist row.
    // Keep both values in the visible track row.
    if powered && info.artist[0] != 0 {
        title.pop();
        if !title.is_empty() {
            title.extend_from_slice(b" - ");
        }
        title.extend_from_slice(&bounded(&info.artist));
        title = bounded(&title);
    }
    let title = if title == [0] { b" \0".to_vec() } else { title };
    bind(s, context, label, song, SONG, &title)?;
    if let Some(artist) = fields[2] {
        bind(s, context, label, artist, ARTIST, b" \0")?;
    }
    // Locate the native VOLUME (Y) prompt widget (cached index; only rescanned if invalidated),
    // record its live address for the native-style Prev/Next prompt row, and append " (XX%)"
    // directly after the native tier text (e.g. "音量（中） (75%)") while Omni is selected.
    let cached = VOL_SLOT.with(|c| c.get()).filter(|&(ctx, idx, exp)| {
        ctx == context
            && live(s, context, idx, exp)
                .and_then(|w| text(s, w))
                .is_some_and(|v| is_volume_prompt_text(&v))
    });
    let vol_found = if let Some((_, idx, exp)) = cached {
        live(s, context, idx, exp).map(|w| (idx, exp, w))
    } else {
        let mut found = None;
        for index in 0..count {
            if fields.iter().any(|f| *f == Some(index)) {
                continue;
            }
            let Some(widget) = s.ptr(slots + index * 8) else {
                continue;
            };
            let Some(exp) = name(s, widget) else {
                continue;
            };
            if s.u32(widget + 0x130) != Some(index as u32) {
                continue;
            }
            if let Some(value) = text(s, widget)
                && is_volume_prompt_text(&value)
            {
                found = Some((index, exp, widget));
                break;
            }
        }
        VOL_SLOT.with(|c| c.set(found.map(|(idx, exp, _)| (context, idx, exp))));
        found
    };
    if let Some((vol_idx, vol_exp, vol_w)) = vol_found {
        let prev_w = VOL_WIDGET.swap(vol_w, Ordering::Relaxed);
        VOL_NAME.store(vol_exp, Ordering::Relaxed);
        VOL_ROOT.store(context + 0x18, Ordering::Relaxed);
        if prev_w != vol_w {
            VOL_RECT_LOGGED.store(false, Ordering::Relaxed);
        }
        if let Some(raw) = text(s, vol_w)
            && let Some(updated) = format_volume_with_percent(&raw, crate::volume::percent())
        {
            let _ = bind(s, context, label, vol_idx, vol_exp, &updated);
        }
    } else {
        clear_vol_prompt_ptr();
        static VOL_MISS_LOGGED: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !VOL_MISS_LOGGED.swap(true, Ordering::Relaxed) {
            let mut hints_out = String::new();
            for index in 0..count {
                if fields.iter().any(|f| *f == Some(index)) {
                    continue;
                }
                let Some(w) = s.ptr(slots + index * 8) else { continue };
                if name(s, w).is_none() { continue }
                if let Some(v) = text(s, w)
                    && let Some(raw) = v.strip_suffix(&[0])
                    && let Ok(st) = std::str::from_utf8(raw)
                {
                    let plain = strip_ui_tags(st);
                    if (plain.contains("音量") || plain.to_ascii_lowercase().contains("volume")
                        || plain.contains('（') && (plain.contains('低') || plain.contains('中') || plain.contains('高')))
                        && hints_out.len() < 240
                    {
                        if !hints_out.is_empty() {
                            hints_out.push_str(", ");
                        }
                        hints_out.push_str(&format!("#{index}='{st}'"));
                    }
                }
            }
            if !hints_out.is_empty() {
                s.log(&format!("Omni Radio: volume widget candidates: {hints_out}"));
            }
        }
    }
    Some(())
}
// Incoming action labels can be transient and disappear in the original updater.
// Observe before it runs, using the same widget contracts as the layout pass.
unsafe extern "C" fn observe_update(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(|| {
        let Ok(_lifetime) = LIFETIME.try_read() else {
            return;
        };
        if HOOK_GATE.load(std::sync::atomic::Ordering::Acquire) == 0 || SETTING.with(|v| v.get()) {
            return;
        }
        let Some(s) = SERVICES.get() else { return };
        let widget = unsafe { (*regs).rcx as usize };
        let property = unsafe { (*regs).rdx as usize };
        if !matches!(s.u32(property), Some(TEXT | RAW)) {
            return;
        }
        let Some(n) = name(s, widget) else { return };
        let Some(value) = text(s, widget) else { return };
        let Ok(mut ui) = UI.try_lock() else { return };
        if !ui.on_foot {
            return;
        }
        let now = now() / 1_000_000;
        if n == MEDIA {
            let station = if ours(&value) { 1 } else { 2 };
            if ui.hints.station != station {
                ui.hints = Hints::default();
            }
            ui.hints.station = station;
            ui.hints.label_at = if station == 1 { now } else { 0 };
        } else if n != SONG && n != ARTIST && ui.hints.station == 1 {
            let p = unsafe { sr_portable_prompt(value.as_ptr()) };
            if p & 255 != 0 {
                ui.hints.prompt = p & 255;
                ui.hints.prompt_at = now;
            }
            if p >> 8 != 0 {
                ui.hints.volume = p >> 8;
            }
        }
    });
}
unsafe extern "C" fn layout(_: usize, regs: *mut Regs) {
    let _ = std::panic::catch_unwind(|| {
        let Ok(_lifetime) = LIFETIME.try_read() else {
            return;
        };
        if HOOK_GATE.load(std::sync::atomic::Ordering::Acquire) == 0
            || SETTING.with(|v| v.replace(true))
        {
            return;
        }
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                SETTING.with(|v| v.set(false));
            }
        }
        let _reset = Reset;
        if let Some(s) = SERVICES.get() {
            let _ = refresh(s, unsafe { (*regs).rcx as usize });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_prompt_detection_supports_zh_en_and_rejects_songs() {
        assert!(is_volume_prompt_text("音量（中）\0".as_bytes()));
        assert!(is_volume_prompt_text("音量(低)\0".as_bytes()));
        assert!(is_volume_prompt_text("音量（高） (100%)\0".as_bytes()));
        assert!(is_volume_prompt_text("VOLUME (MEDIUM)\0".as_bytes()));
        assert!(is_volume_prompt_text("~fo|x~音量（中）~fo~\0".as_bytes()));
        assert!(!is_volume_prompt_text("周杰伦 - 晴天\0".as_bytes()));
        assert!(!is_volume_prompt_text("高能量歌曲\0".as_bytes()));
        assert!(!is_volume_prompt_text("音量\0".as_bytes()));
    }

    #[test]
    fn format_volume_with_percent_is_idempotent_and_preserves_tags() {
        assert_eq!(
            format_volume_with_percent("音量（中）\0".as_bytes(), 75).as_deref(),
            Some("音量（中） (75%)\0".as_bytes())
        );
        assert_eq!(
            format_volume_with_percent("音量（中） (75%)\0".as_bytes(), 42).as_deref(),
            Some("音量（中） (42%)\0".as_bytes())
        );
        assert_eq!(
            format_volume_with_percent("~fo|FontName=$font7~音量（高）~fo~\0".as_bytes(), 100)
                .as_deref(),
            Some("~fo|FontName=$font7~音量（高） (100%)~fo~\0".as_bytes())
        );
        assert_eq!(
            format_volume_with_percent("VOLUME (LOW)\0".as_bytes(), 42).as_deref(),
            Some("VOLUME (LOW) (42%)\0".as_bytes())
        );
    }
}
