// SPDX-License-Identifier: GPL-3.0-or-later
// The title owns layout and text. The host paints artwork into the empty radio
// sprite's measured rectangle, clipped to the title's scrolling viewport.
use crate::{
    LIFETIME, Services,
    backend::{Info, PAUSED, WHEEL, now, radio_on, spotify_radio_artwork},
    title::HOOK_GATE,
};
use pengvin_mod::overlay::Overlay;
use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{Mutex, atomic::Ordering},
};
const SCREEN: u32 = 0x2c790e9c;
const TEXT: usize = 0x61a2c90;
const IMAGE: usize = 0x619dba0;
const LIST: usize = 0x631b060;
const NAMES: [u32; 3] = [0xf73ec61a, 0x9809dd82, 0x9cd9cb41];
const LOGO: &[u8] = include_bytes!("../icon.png");
const LOGO_KEY: u64 = 0x464f4c494c4f474f;
const COVER_KEY: u64 = 0x464f4c49434f5645;
#[derive(Clone, Copy, Default)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Rect {
    fn read(s: &Services, widget: usize) -> Option<Self> {
        let mut bytes = [0; 16];
        s.bytes(widget + 0x118, &mut bytes)?;
        let f: [f32; 4] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        f.iter()
            .all(|v| v.is_finite() && v.abs() < 100000.)
            .then_some(Self {
                x: f[2],
                y: f[3],
                w: f[0],
                h: f[1],
            })
    }
    fn normalized(self, root: Self) -> Option<Self> {
        (root.w > 0. && root.h > 0. && self.w > 0. && self.h > 0.).then_some(Self {
            x: self.x / root.w,
            y: self.y / root.h,
            w: self.w / root.w,
            h: self.h / root.h,
        })
    }
}
struct Registry {
    context: usize,
    slots: usize,
    count: usize,
    fields: [Option<usize>; 3],
    list: usize,
    images: Vec<usize>,
}
thread_local! { static REGISTRY:RefCell<Option<Registry>>=const {RefCell::new(None)}; }
fn widget(s: &Services, r: &Registry, index: usize, class: usize, name: u32) -> Option<usize> {
    if index >= r.count {
        return None;
    }
    let w = s.ptr(r.slots + index * 8)?;
    (s.ptr(w)? == s.base + class
        && s.u32(w + 0x80)? == SCREEN
        && s.u32(w + 0x130)? == index as u32
        && s.u32(w + 0x134)? == name)
        .then_some(w)
}
pub fn fields(
    s: &Services,
    context: usize,
    slots: usize,
    count: usize,
) -> Option<[Option<usize>; 3]> {
    // Ignore other screens before scanning. The active radio registry grows as
    // the vehicle carousel is created (over 2,200 entries on this title build).
    if s.u32(s.ptr(slots)? + 0x80)? != SCREEN {
        return None;
    }
    REGISTRY.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(r) = cache.as_ref()
            && (r.context, r.slots, r.count) == (context, slots, count)
            && NAMES.iter().enumerate().all(|(i, n)| {
                r.fields[i].is_some_and(|index| widget(s, r, index, TEXT, *n).is_some())
            })
        {
            return Some(r.fields);
        }
        let mut r = Registry {
            context,
            slots,
            count,
            fields: [None; 3],
            list: 0,
            images: Vec::new(),
        };
        for i in 0..count {
            let Some(w) = s.ptr(slots + i * 8) else {
                continue;
            };
            if s.u32(w + 0x80) != Some(SCREEN) || s.u32(w + 0x130) != Some(i as u32) {
                continue;
            }
            let class = s.ptr(w)?;
            let name = s.u32(w + 0x134)?;
            if class == s.base + TEXT {
                if let Some(f) = NAMES.iter().position(|n| *n == name)
                    && r.fields[f].replace(i).is_some()
                {
                    return None;
                }
            } else if class == s.base + LIST && name == 0x01d5b133 {
                r.list = i;
            } else if class == s.base + IMAGE && name == 0xfdfa48e7 {
                r.images.push(i);
            }
        }
        r.fields[0]?;
        let fields = r.fields;
        *cache = Some(r);
        Some(fields)
    })
}
#[derive(Clone, Copy, Default)]
struct TilePointers {
    list: usize,
    viewport: usize,
    content: usize,
    image: usize,
    root: usize,
}
#[derive(Clone, Copy, Default)]
struct Tile {
    selected: bool,
    visible: bool,
    at: u64,
    ptrs: TilePointers,
}
fn visible(s: &Services, mut w: usize, root: usize) -> bool {
    // The native UI forwards +0x155 to its render object's visibility setter
    // (0x591980 / 0x5915b0). Layout and app activation alone do not imply
    // visibility: the radio carousel remains allocated behind the weapon menu.
    for _ in 0..64 {
        if s.u8(w + 0x155) != Some(1) {
            return false;
        }
        if w == root {
            return true;
        }
        let Some(parent) = s.ptr(w + 0x70) else {
            return false;
        };
        w = parent;
    }
    false
}
fn pick_empty_tile(s: &Services, r: &Registry, list: usize, clip: Rect, scroll: Rect) -> Option<(usize, usize, Rect, usize)> {
    let clip_center = clip.x + clip.w * 0.5;
    let root_addr = r.context + 0x18;
    let mut best: Option<(usize, usize, Rect, bool, f32)> = None;
    let mut count = 0usize;
    for index in &r.images {
        let Some(w) = widget(s, r, *index, IMAGE, 0xfdfa48e7) else {
            continue;
        };
        // This private station is the only broadcast icon with no texture
        // binding. When wraparound creates a duplicate cell near list edges,
        // pick the copy closest to the viewport center (preferring visible).
        if s.u64(w + 0x178)? != 0 {
            continue;
        }
        let content = s.ptr(w + 0x70)?;
        let cell = s.ptr(content + 0x70)?;
        if s.ptr(cell + 0x70) != Some(list) {
            continue;
        }
        let mut rect = Rect::read(s, content)?;
        rect.x += scroll.x - clip.x;
        rect.y += scroll.y - clip.y;
        let vis = visible(s, w, root_addr);
        let dist = (rect.x + rect.w * 0.5 - clip_center).abs();
        count += 1;
        let replace = match best {
            None => true,
            Some((_, _, _, best_vis, best_dist)) => (vis && !best_vis) || (vis == best_vis && dist < best_dist),
        };
        if replace {
            best = Some((w, content, rect, vis, dist));
        }
    }
    best.map(|(w, content, rect, _, _)| (w, content, rect, count))
}
fn tile(s: &Services, r: &Registry) -> Option<Tile> {
    let list = widget(s, r, r.list, LIST, 0x01d5b133)?;
    // The live unlocked stations plus two wraparound cells.
    if s.u32(list + 0x1c4)? != crate::title::unlocked_count(s)? + 2 {
        return None;
    }
    let viewport = s.ptr(list + 0x70)?;
    if s.ptr(viewport)? != s.base + 0x6311690 {
        return None;
    }
    let clip = Rect::read(s, viewport)?;
    let scroll = Rect::read(s, list)?;
    let (image, content, rect, empty_count) = pick_empty_tile(s, r, list, clip, scroll)?;
    let root_addr = r.context + 0x18;
    let selected = (rect.x + rect.w * 0.5 - (clip.x + clip.w * 0.5)).abs() < 2.;
    let vis = visible(s, image, root_addr);
    // One-shot diagnostic if our tile unexpectedly turns hidden inside the carousel.
    static LAST_HIDDEN_LOG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !vis && rect.x + rect.w > clip.x && rect.x < clip.x + clip.w {
        if !LAST_HIDDEN_LOG.swap(true, Ordering::Relaxed) {
            s.log(&format!(
                "Omni Radio: cover tile hidden inside viewport (empty_count={empty_count} rect={:.1}..{:.1} clip={:.1}..{:.1})",
                rect.x,
                rect.x + rect.w,
                clip.x,
                clip.x + clip.w
            ));
        }
    } else if vis {
        LAST_HIDDEN_LOG.store(false, Ordering::Relaxed);
    }
    Some(Tile {
        selected,
        visible: vis,
        at: now(),
        ptrs: TilePointers {
            list,
            viewport,
            content,
            image,
            root: root_addr,
        },
    })
}
/// Re-reads the live carousel coordinates on the overlay compositing thread,
/// eliminating 1–2 frame lag and overlap against adjacent native station icons.
fn live_tile(s: &Services, ptrs: TilePointers) -> Option<(Rect, Rect, bool)> {
    if ptrs.list == 0 || ptrs.viewport == 0 || ptrs.content == 0 || ptrs.image == 0 || ptrs.root == 0 {
        return None;
    }
    if s.ptr(ptrs.list)? != s.base + LIST
        || s.u32(ptrs.list + 0x80)? != SCREEN
        || s.u32(ptrs.list + 0x134)? != 0x01d5b133
        || s.ptr(ptrs.viewport)? != s.base + 0x6311690
        || s.ptr(ptrs.image)? != s.base + IMAGE
        || s.u32(ptrs.image + 0x80)? != SCREEN
        || s.u32(ptrs.image + 0x134)? != 0xfdfa48e7
        || s.u64(ptrs.image + 0x178)? != 0
        || !visible(s, ptrs.image, ptrs.root)
    {
        return None;
    }
    let clip = Rect::read(s, ptrs.viewport)?;
    let scroll = Rect::read(s, ptrs.list)?;
    let root = Rect::read(s, ptrs.root)?;
    let mut rect = Rect::read(s, ptrs.content)?;
    rect.x += scroll.x - clip.x;
    rect.y += scroll.y - clip.y;
    let selected = (rect.x + rect.w * 0.5 - (clip.x + clip.w * 0.5)).abs() < 2.;
    Some((rect.normalized(root)?, clip.normalized(root)?, selected))
}
pub fn selected(s: &Services, context: usize) -> Option<bool> {
    REGISTRY.with(|r| {
        let r = r.borrow();
        let r = r.as_ref()?;
        (r.context == context).then_some(())?;
        Some(tile(s, r)?.selected)
    })
}
pub fn update(s: &Services, context: usize) -> Option<bool> {
    let next = REGISTRY.with(|r| {
        let r = r.borrow();
        let r = r.as_ref()?;
        (r.context == context).then_some(())?;
        tile(s, r)
    });
    if let Ok(mut art) = ART.try_lock() {
        if let Some(t) = next {
            art.tile = t;
        } else if art.flags & WHEEL == 0 {
            art.tile = Tile::default();
        }
    }
    next.map(|t| t.selected)
}
struct Art {
    revision: u64,
    bytes: Vec<u8>,
    uploaded: Option<u64>,
    cover: bool,
    logo: bool,
    flags: u32,
    tile: Tile,
}
impl Art {
    fn image_key(&self) -> u64 {
        if self.cover { COVER_KEY } else { LOGO_KEY }
    }
}
static ART: Mutex<Art> = Mutex::new(Art {
    revision: 0,
    bytes: Vec::new(),
    uploaded: None,
    cover: false,
    logo: false,
    flags: 0,
    tile: Tile {
        selected: false,
        visible: false,
        at: 0,
        ptrs: TilePointers {
            list: 0,
            viewport: 0,
            content: 0,
            image: 0,
            root: 0,
        },
    },
});
pub fn publish(runtime: *mut c_void, info: Option<&Info>, flags: u32) {
    let Ok(mut art) = ART.try_lock() else { return };
    art.flags = flags;
    if flags & WHEEL == 0 {
        art.tile.visible = false;
    }
    // Retain the cover cache across station switches and power-off.
    if !radio_on(flags) {
        return;
    }
    let Some(info) = info else { return };
    if art.revision == info.artwork_revision {
        return;
    }
    art.revision = info.artwork_revision;
    art.bytes.clear();
    if info.title[0] == 0 && info.artist[0] == 0 {
        return;
    }
    let n = unsafe { spotify_radio_artwork(runtime, art.revision, std::ptr::null_mut(), 0) };
    if n == 0 || n > 4 * 1024 * 1024 {
        return;
    }
    let mut bytes = vec![0; n];
    if unsafe { spotify_radio_artwork(runtime, art.revision, bytes.as_mut_ptr(), n) } == n {
        art.bytes = bytes;
    }
}
pub extern "C" fn draw(o: &Overlay) {
    let _ = std::panic::catch_unwind(|| {
        let Ok(_life) = LIFETIME.try_read() else {
            return;
        };
        if HOOK_GATE.load(Ordering::Acquire) == 0 {
            return;
        }
        let mut vol_prompt_rect: Option<(f32, f32, f32, f32)> = None;
        // Snapshot under a brief lock so layout updates on the script thread never contend
        // with image decoding or draw calls (eliminates carousel flicker).
        let snap = {
            let Ok(art) = ART.try_lock() else {
                crate::volume::draw_overlay(o, None);
                return;
            };
            if art.flags & (WHEEL | PAUSED) == WHEEL
                && art.tile.visible
                && art.tile.at != 0
                && now().saturating_sub(art.tile.at) <= 150_000_000
            {
                let need_cover = art.uploaded != Some(art.revision);
                let bytes = need_cover.then(|| art.bytes.clone());
                Some((
                    art.tile,
                    art.logo,
                    art.cover,
                    art.revision,
                    art.image_key(),
                    need_cover,
                    bytes,
                ))
            } else {
                None
            }
        };
        if let Some((tile, mut logo, mut cover, revision, mut key, need_cover, bytes)) = snap {
            let Some((r, c, live_selected)) =
                crate::SERVICES.get().and_then(|s| live_tile(s, tile.ptrs))
            else {
                crate::volume::draw_overlay(o, None);
                return;
            };
            let mut w = 0;
            let mut h = 0;
            let mut uploaded = false;
            unsafe {
                if !logo {
                    logo = (o.image_load_memory)(
                        o.ctx,
                        LOGO_KEY,
                        LOGO.as_ptr(),
                        LOGO.len(),
                        &mut w,
                        &mut h,
                    ) != 0;
                }
                if need_cover {
                    (o.image_release_memory)(o.ctx, COVER_KEY);
                    cover = bytes.as_deref().is_some_and(|b| {
                        !b.is_empty()
                            && (o.image_load_memory)(
                                o.ctx,
                                COVER_KEY,
                                b.as_ptr(),
                                b.len(),
                                &mut w,
                                &mut h,
                            ) != 0
                    });
                    key = if cover { COVER_KEY } else { LOGO_KEY };
                    uploaded = true;
                }
                if live_selected && crate::title::IS_SELECTED.load(Ordering::Acquire) {
                    vol_prompt_rect = crate::SERVICES
                        .get()
                        .and_then(|s| crate::metadata::volume_prompt_rect(s, o.width, o.height));
                }
                // Expand clip slightly symmetrically if needed so the 5th tile (-2 on the left)
                // isn't prematurely clipped by viewport left padding; -3 stays off-screen.
                let clip_pad = (r.w * 0.15).max(0.0);
                let cx = (c.x - clip_pad).max(0.0);
                let cw = (c.w + clip_pad * 2.0).min(1.0 - cx);
                (o.push_clip)(
                    o.ctx,
                    cx * o.width,
                    c.y * o.height,
                    cw * o.width,
                    c.h * o.height,
                );
                (o.image_draw_memory)(
                    o.ctx,
                    key,
                    r.x * o.width,
                    r.y * o.height,
                    r.w * o.width,
                    r.h * o.height,
                    1.,
                    1.,
                    1.,
                    1.,
                    0,
                );
                (o.pop_clip)(o.ctx);
            }
            if uploaded || logo {
                if let Ok(mut art) = ART.try_lock() {
                    art.logo |= logo;
                    if uploaded && art.revision == revision {
                        art.cover = cover;
                        art.uploaded = Some(revision);
                    }
                }
            }
        }
        crate::volume::draw_overlay(o, vol_prompt_rect);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_key_retains_cover_when_switched_to_another_station() {
        let mut art = Art {
            revision: 1,
            bytes: Vec::new(),
            uploaded: Some(1),
            cover: true,
            logo: true,
            flags: 0, // NOT selected, NOT powered
            tile: Tile::default(),
        };
        assert_eq!(art.image_key(), COVER_KEY);
        art.cover = false;
        assert_eq!(art.image_key(), LOGO_KEY);
    }
}
