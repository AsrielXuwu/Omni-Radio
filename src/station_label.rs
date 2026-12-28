// SPDX-License-Identifier: GPL-3.0-or-later
// Use the title's localized text object contract, as in NativeMetadata.h. Only
// our private key is redirected; WKTT and every other label keep their objects.
use crate::{
    SERVICES, Services,
    title::{STATION_KEY, WKTT_KEY},
};
use pengvin_mod::hooks::{Hooks, Regs};
use std::{cell::RefCell, sync::OnceLock};
const LOOKUP: usize = 0x4ffe10;
const SIGNATURE: &[u8] = &[
    0x56, 0x48, 0x83, 0xec, 0x20, 0x89, 0xc8, 0xf7, 0xd0, 0xa9, 0xff, 0xff, 0x3f, 0,
];
thread_local! { static REQUESTS: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) }; }
#[repr(C)]
#[derive(Clone, Copy)]
struct Text {
    vtable: usize,
    text: usize,
}
struct LabelTable {
    _utf16: [[Box<[u16]>; 7]; 2],
    items: [[Text; 7]; 2],
}
static LABELS: OnceLock<LabelTable> = OnceLock::new();
pub fn validate(s: &Services) -> bool {
    s.matches(LOOKUP, SIGNATURE)
}
pub fn stage(s: &Services, hooks: &Hooks) -> bool {
    unsafe {
        hooks.stage_entry(
            s.base + LOOKUP,
            &SIGNATURE[..5],
            Some(before),
            Some(after),
            0,
            None,
        )
    }
}
unsafe extern "C" fn before(_: usize, regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    let ours = regs.rdx as u32 == STATION_KEY;
    REQUESTS.with(|requests| requests.borrow_mut().push(ours));
    if ours {
        regs.rdx = WKTT_KEY as u64;
    }
}
unsafe extern "C" fn after(_: usize, regs: *mut Regs) {
    let ours = REQUESTS.with(|requests| requests.borrow_mut().pop().unwrap_or(false));
    if !ours {
        return;
    }
    let Some(s) = SERVICES.get() else {
        return;
    };
    let regs = unsafe { &mut *regs };
    if let Some(label) = label(s, regs.rax as usize) {
        regs.rax = label as *const Text as u64;
    }
}
fn label(s: &Services, object: usize) -> Option<&'static Text> {
    let table = if let Some(table) = LABELS.get() {
        table
    } else {
        let value = make_labels(s, object)?;
        LABELS.get_or_init(|| value)
    };
    Some(&table.items[crate::player::label_language()][crate::player::preset_index()])
}
fn make_labels(s: &Services, object: usize) -> Option<LabelTable> {
    let vtable = s.ptr(object)?;
    let end = s.base.checked_add(s.image_size)?;
    if !(s.base..end.checked_sub(16)?).contains(&vtable) {
        return None;
    }
    let getter = s.ptr(vtable + 8)?;
    if !(s.base..end).contains(&getter) {
        return None;
    }
    let text = s.ptr(object + 8)?;
    // WKTT's localized values are known for this title build. Match the
    // complete value rather than guessing UTF-16 from the second byte (which
    // misidentifies Chinese UTF-16 as UTF-8).
    const NAMES: &[&str] = &[
        "WKTT",
        "NSLV",
        "WKTT (Sabemos la verdad)",
        "~fo|FontName=$font7~WKTT~fo~",
        "洞若观火",
        "真相大揭秘",
    ];
    let mut utf8 = Vec::new();
    for i in 0..128 {
        let b = s.u8(text + i)?;
        if b == 0 {
            break;
        }
        utf8.push(b);
    }
    let is_utf8 = if NAMES.iter().any(|name| name.as_bytes() == utf8) {
        true
    } else {
        let mut utf16 = Vec::new();
        for i in 0..128 {
            let word = s.u16(text + i * 2)?;
            if word == 0 {
                break;
            }
            utf16.push(word);
        }
        let decoded = String::from_utf16(&utf16).ok()?;
        if !NAMES.contains(&decoded.as_str()) {
            return None;
        }
        false
    };
    let utf16_bufs: [[Box<[u16]>; 7]; 2] = std::array::from_fn(|lang| {
        std::array::from_fn(|i| {
            crate::player::station_display_str_for(lang, i)
                .encode_utf16()
                .chain(Some(0))
                .collect::<Vec<u16>>()
                .into_boxed_slice()
        })
    });
    let items: [[Text; 7]; 2] = std::array::from_fn(|lang| {
        let utf8_table = crate::player::display_names_for_lang(lang);
        std::array::from_fn(|i| Text {
            vtable,
            text: if is_utf8 {
                utf8_table[i].as_ptr() as usize
            } else {
                utf16_bufs[lang][i].as_ptr() as usize
            },
        })
    });
    Some(LabelTable {
        _utf16: utf16_bufs,
        items,
    })
}
