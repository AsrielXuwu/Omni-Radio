use super::*;
use pengvin_mod::hooks::{MemoryApi, NativesApi};
use pengvin_mod::{HostApi, Utf8};
use std::{cell::RefCell, collections::BTreeMap};
thread_local! {static MEMORY:RefCell<BTreeMap<usize,u8>>=RefCell::default();}
static TEST_LOCK: Mutex<()> = Mutex::new(());
const BASE: usize = 0x140000000;
unsafe extern "C" fn read(address: usize, out: *mut u8, len: usize) -> bool {
    MEMORY.with(|m| {
        let m = m.borrow();
        for i in 0..len {
            let Some(v) = m.get(&(address + i)) else {
                return false;
            };
            unsafe { *out.add(i) = *v };
        }
        true
    })
}
extern "C" fn exists(_: u64) -> bool {
    true
}
extern "C" fn on_script_thread() -> bool {
    true
}
extern "C" fn script_thread() -> usize {
    0
}
extern "C" fn readable(_: usize, _: usize) -> bool {
    false
}
unsafe extern "C" fn scan(_: usize, _: usize, _: Utf8) -> usize {
    0
}
extern "C" fn tid() -> u32 {
    0
}
pub(super) fn put(at: usize, bytes: &[u8]) {
    MEMORY.with(|m| {
        let mut m = m.borrow_mut();
        for (i, v) in bytes.iter().enumerate() {
            m.insert(at + i, *v);
        }
    });
}
fn layout() {
    put(
        BASE + 0x4ffe10,
        &[
            0x56, 0x48, 0x83, 0xec, 0x20, 0x89, 0xc8, 0xf7, 0xd0, 0xa9, 0xff, 0xff, 0x3f, 0,
        ],
    );
    for (r, b) in title::SIGNATURES {
        put(BASE + r, b)
    }
    for (r, b) in [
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
    ] {
        put(BASE + r, b)
    }
    put(
        BASE + 0x61a2c90 + 0x168,
        &((BASE + 0x22b8850) as u64).to_le_bytes(),
    );
}

thread_local! { static FAIL_WRITE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
const MANAGER: usize = BASE + 0x20000;
thread_local! { static EXPECTED_ORDER: std::cell::Cell<u32> = const { std::cell::Cell::new(24000) }; }
thread_local! { static REORDER_ON_LOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
const NEW_STATION: usize = BASE + 0x30000;
unsafe extern "C" fn registry_write(at: usize, data: *const u8, len: usize) -> bool {
    if FAIL_WRITE.with(|failure| {
        if failure.get() == at {
            failure.set(0);
            true
        } else {
            false
        }
    }) {
        return false;
    }
    put(at, unsafe { std::slice::from_raw_parts(data, len) });
    true
}
unsafe extern "C" fn registry_resolve_v1(name: Utf8) -> u64 {
    match unsafe { std::slice::from_raw_parts(name.data, name.len) } {
        b"AUDIO::GET_NUM_UNLOCKED_RADIO_STATIONS" => 1,
        b"AUDIO::GET_PLAYER_RADIO_STATION_INDEX" => 2,
        _ => 3,
    }
}
unsafe extern "C" fn registry_invoke_v1(
    hash: u64,
    _: *const u64,
    _: usize,
    out: *mut u64,
    out_len: usize,
) -> bool {
    if out_len > 0 && !out.is_null() {
        unsafe { *out = if hash == 1 { 22 } else { 20 } };
    }
    true
}
unsafe extern "C" fn registry_call(
    at: usize,
    args: *const u64,
    len: usize,
    out: *mut u64,
    _: *mut u32,
) -> bool {
    let args = unsafe { std::slice::from_raw_parts(args, len) };
    unsafe {
        *out = 0;
    }
    match at - BASE {
        0x4b40 => {
            if REORDER_ON_LOCK.with(|v| v.replace(false)) {
                unlock(&registry_services(), 23, 0);
            }
        }
        0x4d9dab0 => {}
        0x4f97130 => {
            assert_eq!(args, &[0x660]);
            unsafe {
                *out = NEW_STATION as u64;
            }
        }
        0x1984410 => {
            assert_eq!(args[0], NEW_STATION as u64);
            let descriptor = unsafe { std::slice::from_raw_parts(args[1] as *const u8, 80) };
            assert_eq!(
                u32::from_le_bytes(descriptor[8..12].try_into().unwrap()),
                title::STATION_KEY
            );
            assert_eq!(
                u32::from_le_bytes(descriptor[1..5].try_into().unwrap()) & 0x3c,
                0
            );
            assert_eq!(
                u32::from_le_bytes(descriptor[12..16].try_into().unwrap()),
                EXPECTED_ORDER.with(|v| v.get())
            );
            assert_eq!(&descriptor[0x3c..0x40], &[0; 4]);
        }
        0x242ecb0 => assert_eq!(args, &[NEW_STATION as u64]),
        _ => panic!("unexpected title call {at:x}"),
    }
    true
}
pub(super) fn registry_services() -> Services {
    static HOST_PTR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let mut ptr = HOST_PTR.load(Ordering::Acquire);
    if ptr == 0 {
        let mut api = Box::new(std::mem::MaybeUninit::<HostApi>::zeroed());
        let p = api.as_mut_ptr();
        unsafe {
            std::ptr::addr_of_mut!((*p).size).write(size_of::<HostApi>() as u32);
            std::ptr::addr_of_mut!((*p).abi_version).write(pengvin_mod::ABI_VERSION);
            std::ptr::addr_of_mut!((*p).title_base).write(BASE);
            std::ptr::addr_of_mut!((*p).title_image_size).write(0x0b06d000);
            std::ptr::addr_of_mut!((*p).title_timestamp).write(1794606036);
            unsafe extern "C" fn noop_log(_: usize, _: u8, _: Utf8) {}
            std::ptr::addr_of_mut!((*p).log).write(noop_log);
            std::ptr::addr_of_mut!((*p).memory).write(MemoryApi {
                read,
                write: registry_write,
                is_readable: readable,
                find_pattern: scan,
                call_win64: registry_call,
                title_tls_block: script_thread,
                win32_tid: tid,
            });
            std::ptr::addr_of_mut!((*p).natives).write(NativesApi {
                resolve: registry_resolve_v1,
                exists,
                invoke: registry_invoke_v1,
                on_script_thread,
                script_thread,
            });
        }
        let leaked = Box::into_raw(api) as usize;
        match HOST_PTR.compare_exchange(0, leaked, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => ptr = leaked,
            Err(existing) => {
                unsafe { drop(Box::from_raw(leaked as *mut std::mem::MaybeUninit<HostApi>)) };
                ptr = existing;
            }
        }
    }
    let host = unsafe { Host::from_raw(ptr as *const HostApi).unwrap() };
    Services {
        host,
        base: BASE,
        image_size: 0x0b06d000,
        timestamp: 1794606036,
        memory: host.memory(),
        natives: host.natives(),
        data: CString::new("unused").unwrap(),
    }
}
fn registry_fixture() -> Vec<u8> {
    layout();
    put(BASE + 0xab5cdf8, &(MANAGER as u64).to_le_bytes());
    put(MANAGER + 0x840, &141u32.to_le_bytes());
    put(MANAGER + 0x964, &22u32.to_le_bytes());
    let mut table = Vec::new();
    for i in 0..141 {
        let station = BASE + 0x40000 + i * 0x1000;
        let data = station + 0x800;
        table.extend_from_slice(&(station as u64).to_le_bytes());
        put(station + 0x360, &(data as u64).to_le_bytes());
        let mut descriptor = [0u8; 80];
        descriptor[0] = 0x10;
        descriptor[1] = if i < 22 { 0 } else { 0x10 };
        let key = match i {
            20 => title::WKTT_KEY,
            140 => 0xc774fde1,
            _ => i as u32 + 1,
        };
        descriptor[8..12].copy_from_slice(&key.to_le_bytes());
        descriptor[12..16].copy_from_slice(&((i as u32 + 2) * 1000).to_le_bytes());
        put(data, &descriptor);
    }
    table.extend_from_slice(&0u64.to_le_bytes());
    put(MANAGER + 0x40, &table);
    table
}
#[test]
fn station_adds_broadcast_preserves_wktt_and_restores_registry() {
    let _guard = TEST_LOCK.lock().unwrap();
    let original = registry_fixture();
    let s = registry_services();
    let mut title = title::Title::validate(&s).unwrap();
    assert_eq!(title.register(&s), Ok(true));
    assert_eq!(s.u32(MANAGER + 0x840), Some(142));
    assert_eq!(s.u32(MANAGER + 0x964), Some(23));
    let mut actual = vec![0; original.len()];
    s.bytes(MANAGER + 0x40, &mut actual).unwrap();
    assert_eq!(&actual[..22 * 8], &original[..22 * 8]);
    assert_eq!(&actual[23 * 8..], &original[22 * 8..141 * 8]);
    assert_eq!(s.ptr(MANAGER + 0x40 + 22 * 8), Some(NEW_STATION));
    assert_eq!(title.register(&s), Ok(true)); // no duplicate station
    title.restore(&s);
    s.bytes(MANAGER + 0x40, &mut actual).unwrap();
    assert_eq!(actual, original);
    assert_eq!(s.u32(MANAGER + 0x840), Some(141));
    assert_eq!(s.u32(MANAGER + 0x964), Some(22));
}

fn table(s: &Services, manager: usize) -> Vec<u8> {
    let mut bytes = vec![0; 142 * 8];
    s.bytes(manager + 0x40, &mut bytes).unwrap();
    bytes
}
fn unlock(s: &Services, slot: usize, destination: usize) {
    let mut bytes = table(s, MANAGER);
    let station: [u8; 8] = bytes[slot * 8..(slot + 1) * 8].try_into().unwrap();
    bytes.copy_within(destination * 8..slot * 8, (destination + 1) * 8);
    bytes[destination * 8..(destination + 1) * 8].copy_from_slice(&station);
    put(MANAGER + 0x40, &bytes);
    put(
        MANAGER + 0x964,
        &(s.u32(MANAGER + 0x964).unwrap() + 1).to_le_bytes(),
    );
}

#[test]
fn recent_key_edge_enforces_exact_chord_and_window() {
    let _guard = TEST_LOCK.lock().unwrap();
    *RECENT_KEY_EDGES.lock().unwrap() = [(0, 0, 0); 8];
    let chord = KeyChord::new(VK_H, MOD_CTRL | MOD_SHIFT);
    let wrong_mod = KeyChord::new(VK_H, MOD_CTRL);
    let base_ns = 1_000_000_000u64;

    record_key_edge(VK_H, MOD_CTRL | MOD_SHIFT, base_ns);
    assert!(has_recent_key_edge(chord, base_ns + 50_000_000));
    assert!(!has_recent_key_edge(wrong_mod, base_ns + 50_000_000));
    assert!(!has_recent_key_edge(chord, base_ns + KEY_EDGE_WINDOW_NS + 1));
    assert!(!has_recent_key_edge(KeyChord::new(VK_K, MOD_CTRL | MOD_ALT), base_ns));
}
