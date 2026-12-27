// SPDX-License-Identifier: GPL-3.0-or-later
use crate::Services;
use std::{ffi::c_void, sync::Mutex};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Output {
    context: *mut c_void,
    write: unsafe extern "C" fn(*mut c_void, *const f32, usize) -> usize,
    flush: unsafe extern "C" fn(*mut c_void),
}

pub struct Audio {
    services: &'static Services,
    handle: u32,
    lock: Mutex<()>,
}

impl Audio {
    pub fn open(services: &'static Services) -> Option<Box<Self>> {
        let handle = services.host.audio().stream_open(48000, 2, 1.0)?;
        Some(Box::new(Self {
            services,
            handle,
            lock: Mutex::new(()),
        }))
    }

    pub fn output(&self) -> Output {
        Output {
            context: (self as *const Self).cast_mut().cast(),
            write,
            flush,
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.services.host.audio().stream_close(self.handle);
    }
}

unsafe extern "C" fn write(context: *mut c_void, data: *const f32, len: usize) -> usize {
    if context.is_null() || data.is_null() || len > 16384 || !len.is_multiple_of(2) {
        return 0;
    }
    let audio = unsafe { &*context.cast::<Audio>() };
    let _lock = audio.lock.lock().unwrap_or_else(|e| e.into_inner());
    let api = audio.services.host.audio();
    // Bound latency after device stalls without prematurely wiping normal 1024-frame buffers.
    if api.stream_queued(audio.handle) > 9600 {
        api.stream_flush(audio.handle);
    }
    api.stream_write(audio.handle, unsafe { std::slice::from_raw_parts(data, len) })
}

unsafe extern "C" fn flush(context: *mut c_void) {
    if context.is_null() {
        return;
    }
    let audio = unsafe { &*context.cast::<Audio>() };
    let _lock = audio.lock.lock().unwrap_or_else(|e| e.into_inner());
    audio.services.host.audio().stream_flush(audio.handle);
}
