// SPDX-License-Identifier: GPL-3.0-or-later
// Integrated car/headphones radio wheel VOLUME line and native inside-channel loudness
// (ported verbatim from PengVIn's built-in mods/radio-volume).
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use pengvin_mod::hooks::{Memory, Regs};
use pengvin_mod::native_watch::NativeWatchDesc;
use pengvin_mod::{Host, LogLevel};

const CREATE_EMPTY_LOCALIZED_TEXT: u64 = 0xf6a7_0862_450d_627c;

const TLS_SCRIPT_THREAD: usize = 0x1478;
const THREAD_FRAME: usize = 0x48;
const FRAME_PC: usize = 0x0;
const FRAME_PROGRAM: usize = 0x8;
const FRAME_ARGS: usize = 0x10;
const FRAME_LOCALS: usize = 0x18;
const ARG_SOURCE: usize = 0x28;
const SOURCE_KIND: usize = 0x10;
const HEADPHONES: u32 = 0;
const VEHICLE: u32 = 1;

const CODE_AT: usize = 0x12_da07;
const CALL: usize = 0x12_da1d;
const CODE: [u8; 40] = [
    0x37, 0xab, 0x94, 0x03, 0x8b, 0x25, 0x68, 0x40, 0xe0, 0x4f, 0x21, 0xc9, 0xb8, 0x65, 0xb7, 0x8c,
    0x1a, 0x90, 0x24, 0x0a, 0xf4, 0x10, 0x1f, 0xcd, 0xd5, 0x3c, 0x8e, 0x99, 0xc1, 0xb5, 0x18, 0x1b,
    0x19, 0xb7, 0xe3, 0x21, 0x21, 0x94, 0xa7, 0xb6,
];

const LEVEL_SETTER: usize = 0x4e6_3040;
const LEVEL_SETTER_HEAD: [u8; 9] = [0xc5, 0xf9, 0x7e, 0xc8, 0x25, 0xff, 0xff, 0xff, 0x7f];
const INSIDE_CALL: usize = 0x42_b9a1;
const INSIDE_CALL_CODE: [u8; 16] = [
    0x48, 0x8b, 0x07, 0x48, 0x89, 0xf9, 0xc5, 0xf8, 0x28, 0xce, 0xff, 0x90, 0xb0, 0x00, 0x00, 0x00,
];
const INSIDE_RETURN: usize = INSIDE_CALL + INSIDE_CALL_CODE.len();
const EMITTER_VOLUME: usize = 0x39c;

const LOW: f32 = 0.25;
const MEDIUM: f32 = 0.75;
const DB_PER_VOLUME: f32 = 10.0;

fn inside_gain(volume: f32) -> f32 {
    if !volume.is_finite() || volume <= 0.0 {
        return 0.0;
    }
    DB_PER_VOLUME * (volume.clamp(LOW, 1.0) - MEDIUM)
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static MEMORY: OnceLock<Memory> = OnceLock::new();
static HOST: OnceLock<Host> = OnceLock::new();
static WATCH: AtomicU64 = AtomicU64::new(0);
static INJECTED_LOGGED: AtomicBool = AtomicBool::new(false);

fn read<T: Copy + Default>(get: &impl Fn(usize, &mut [u8]) -> bool, at: usize) -> Option<T> {
    let mut value = T::default();
    // SAFETY: `value` is plain data of `size_of::<T>()` bytes.
    let bytes =
        unsafe { std::slice::from_raw_parts_mut((&raw mut value).cast::<u8>(), size_of::<T>()) };
    get(at, bytes).then_some(value)
}

/// The first local of the wheel's function, when `thread` is in its native call and the wheel's
/// source is the headphones or a vehicle; `get` reads the title's memory.
fn local_to_set(get: &impl Fn(usize, &mut [u8]) -> bool, thread: usize) -> Option<usize> {
    let frame = read::<usize>(get, thread.wrapping_add(THREAD_FRAME)).filter(|&f| f != 0)?;
    let program = read::<usize>(get, frame.wrapping_add(FRAME_PROGRAM)).filter(|&p| p != 0)?;
    if read::<usize>(get, frame.wrapping_add(FRAME_PC))? != program.wrapping_add(CALL) {
        return None;
    }
    let mut code = [0u8; CODE.len()];
    if !get(program.wrapping_add(CODE_AT), &mut code) || code != CODE {
        return None;
    }
    let args = read::<usize>(get, frame.wrapping_add(FRAME_ARGS))?;
    let first = read::<usize>(get, args)?;
    let source = read::<usize>(get, first.wrapping_add(ARG_SOURCE)).filter(|&s| s != 0)?;
    let kind = read::<u32>(get, source.wrapping_add(SOURCE_KIND))?;
    if kind != HEADPHONES && kind != VEHICLE {
        return None;
    }
    read::<usize>(get, frame.wrapping_add(FRAME_LOCALS)).filter(|&l| l != 0)
}

unsafe extern "C" fn create_empty_text_pre(
    _user: usize,
    _hash: u64,
    _args: *const u64,
    _argc: u32,
    _results: *mut u64,
) -> bool {
    if let Some(memory) = MEMORY.get() {
        let get = |at: usize, out: &mut [u8]| memory.read(at, out);
        let block = memory.title_tls_block();
        if block != 0
            && let Some(thread) =
                read::<usize>(&get, block.wrapping_add(TLS_SCRIPT_THREAD)).filter(|&t| t != 0)
            && let Some(local) = local_to_set(&get, thread)
        {
            // SAFETY: the local the title's function tests next, a script value of 8 bytes.
            unsafe { memory.write(local, &1u64.to_le_bytes()) };
            if !INJECTED_LOGGED.swap(true, Ordering::Relaxed)
                && let Some(host) = HOST.get()
            {
                host.log(LogLevel::Info, "Omni Radio: wheel VOLUME line injected");
            }
        }
    }
    false
}

unsafe extern "C" fn set_level_before(_: usize, regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    let base = BASE.load(Ordering::Relaxed);
    if regs.ret as usize != base.wrapping_add(INSIDE_RETURN) {
        return;
    }
    let Some(memory) = MEMORY.get() else { return };
    let emitter = regs.rdi as usize;
    let get = |at: usize, out: &mut [u8]| memory.read(at, out);
    if let Some(volume) = read::<f32>(&get, emitter.wrapping_add(EMITTER_VOLUME)) {
        regs.set_xmm_f32(1, regs.xmm_f32(1) + inside_gain(volume));
    }
}

pub fn init(host: &Host) -> bool {
    let base = host.title_base();
    let size = host.title_image_size() as usize;
    let mut setter = [0u8; LEVEL_SETTER_HEAD.len()];
    let mut inside = [0u8; INSIDE_CALL_CODE.len()];
    if base == 0
        || [LEVEL_SETTER, INSIDE_CALL].iter().any(|&at| at + 16 > size)
        || !host.memory().read(base + LEVEL_SETTER, &mut setter)
        || !host.memory().read(base + INSIDE_CALL, &mut inside)
        || setter != LEVEL_SETTER_HEAD
        || inside != INSIDE_CALL_CODE
    {
        host.log(
            LogLevel::Warn,
            "Omni Radio: wheel VOLUME line disabled (title bytes differ)",
        );
        return false;
    }
    BASE.store(base, Ordering::Relaxed);
    INJECTED_LOGGED.store(false, Ordering::Relaxed);
    let _ = MEMORY.set(host.memory());
    let _ = HOST.set(*host);
    let api = host.raw().native_watch;
    let desc = NativeWatchDesc {
        size: NativeWatchDesc::SIZE_V1_6,
        hash: CREATE_EMPTY_LOCALIZED_TEXT,
        pre: Some(create_empty_text_pre),
        post: None,
        user: 0,
    };
    let watch = unsafe { (api.watch)(api.ctx, &desc) };
    if watch == 0 {
        host.log(
            LogLevel::Warn,
            "Omni Radio: native_watch unavailable for wheel VOLUME line",
        );
        return false;
    }
    let staged = unsafe {
        host.hooks().stage_entry(
            base + LEVEL_SETTER,
            &LEVEL_SETTER_HEAD,
            Some(set_level_before),
            None,
            0,
            None,
        )
    };
    if !staged {
        unsafe { (api.unwatch)(api.ctx, watch) };
        host.log(LogLevel::Warn, "Omni Radio: level setter hook failed");
        return false;
    }
    WATCH.store(watch, Ordering::Relaxed);
    host.log(
        LogLevel::Info,
        "Omni Radio: integrated Radio Volume wheel UI active",
    );
    true
}

pub fn shutdown(host: &Host) {
    let watch = WATCH.swap(0, Ordering::Relaxed);
    if watch != 0 {
        let api = host.raw().native_watch;
        unsafe { (api.unwatch)(api.ctx, watch) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn put(mem: &mut BTreeMap<usize, u8>, at: usize, bytes: &[u8]) {
        for (i, b) in bytes.iter().enumerate() {
            mem.insert(at + i, *b);
        }
    }

    fn reader(mem: &BTreeMap<usize, u8>) -> impl Fn(usize, &mut [u8]) -> bool + '_ {
        move |at, out| {
            for (i, slot) in out.iter_mut().enumerate() {
                let Some(&b) = mem.get(&(at + i)) else {
                    return false;
                };
                *slot = b;
            }
            true
        }
    }

    #[test]
    fn inside_gain_matches_original_radio_volume_curve() {
        assert_eq!(inside_gain(0.0), 0.0);
        assert_eq!(inside_gain(f32::NAN), 0.0);
        assert!((inside_gain(0.25) - -5.0).abs() < 1e-5);
        assert!((inside_gain(0.50) - -2.5).abs() < 1e-5);
        assert!((inside_gain(0.75) - 0.0).abs() < 1e-5);
        assert!((inside_gain(1.00) - 2.5).abs() < 1e-5);
    }

    #[test]
    fn local_to_set_dereferences_args_pointer_to_first_arg() {
        let thread = 0x1000usize;
        let frame = 0x2000usize;
        let program = 0x10_0000usize;
        let args = 0x3000usize;
        let first = 0x4000usize;
        let source = 0x5000usize;
        let locals = 0x6000usize;

        let build = |kind: u32| {
            let mut mem = BTreeMap::new();
            put(&mut mem, thread + THREAD_FRAME, &frame.to_le_bytes());
            put(&mut mem, frame + FRAME_PROGRAM, &program.to_le_bytes());
            put(
                &mut mem,
                frame + FRAME_PC,
                &(program + CALL).to_le_bytes(),
            );
            put(&mut mem, program + CODE_AT, &CODE);
            put(&mut mem, frame + FRAME_ARGS, &args.to_le_bytes());
            put(&mut mem, args, &first.to_le_bytes());
            put(&mut mem, first + ARG_SOURCE, &source.to_le_bytes());
            put(&mut mem, source + SOURCE_KIND, &kind.to_le_bytes());
            put(&mut mem, frame + FRAME_LOCALS, &locals.to_le_bytes());
            mem
        };

        assert_eq!(local_to_set(&reader(&build(HEADPHONES)), thread), Some(locals));
        assert_eq!(local_to_set(&reader(&build(VEHICLE)), thread), Some(locals));
        assert_eq!(local_to_set(&reader(&build(2)), thread), None);
    }
}
