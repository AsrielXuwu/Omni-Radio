// SPDX-License-Identifier: GPL-3.0-or-later
// Fetches validated HTTPS artwork URLs through PengVIn ABI 1.6 host.http
// (outside the title's network namespace), removing any direct libcurl dependency.
use crate::{
    Services,
    backend::{spotify_radio_submit_artwork, spotify_radio_take_https_artwork},
};
use pengvin_mod::{
    Utf8,
    net::{HTTP_TRUNCATED, HttpAnswer, HttpGet},
};
use std::{ffi::c_void, sync::Mutex};

const MAX_BYTES: usize = 4 * 1024 * 1024;
const TIMEOUT_MS: u32 = 5_000;
const CONNECT_TIMEOUT_MS: u32 = 2_000;

struct HttpState {
    active: Option<(u64, i64)>,
    registering: Option<u64>,
    early_done: Option<(u64, i64, Option<Vec<u8>>)>,
    completed: Option<(u64, Vec<u8>)>,
    last_error: Option<i32>,
    pending_log: Option<String>,
}

static STATE: Mutex<HttpState> = Mutex::new(HttpState {
    active: None,
    registering: None,
    early_done: None,
    completed: None,
    last_error: None,
    pending_log: None,
});

pub fn is_valid_image(bytes: &[u8]) -> bool {
    let png = bytes.len() >= 24 && &bytes[..8] == b"\x89PNG\r\n\x1a\n";
    let jpeg = bytes.len() >= 3 && bytes[..3] == [0xff, 0xd8, 0xff];
    let webp = bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    png || jpeg || webp
}

fn validate_answer(
    st: &mut HttpState,
    answer: Option<&HttpAnswer>,
    body: &[u8],
) -> Option<Vec<u8>> {
    let ans = answer?;
    if ans.error != 0 {
        if st.last_error != Some(ans.error) {
            st.last_error = Some(ans.error);
            st.pending_log = Some(format!(
                "Omni Radio: host.http artwork fetch failed (err={})",
                ans.error
            ));
        }
        return None;
    }
    if ans.status != 200 || ans.flags & HTTP_TRUNCATED != 0 {
        return None;
    }
    if body.is_empty() || body.len() > MAX_BYTES || !is_valid_image(body) {
        return None;
    }
    st.last_error = None;
    Some(body.to_vec())
}

fn process_answer(art_gen: u64, handle: i64, answer: Option<&HttpAnswer>, body: &[u8]) {
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if st.active == Some((art_gen, handle)) {
        st.active = None;
        if let Some(bytes) = validate_answer(&mut st, answer, body) {
            st.completed = Some((art_gen, bytes));
        }
    } else if st.registering == Some(art_gen) {
        // Host worker finished before api.get returned `handle`; retain until registration completes.
        let bytes = validate_answer(&mut st, answer, body);
        st.early_done = Some((art_gen, handle, bytes));
    }
}

fn begin_register(art_gen: u64) {
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    st.registering = Some(art_gen);
    st.early_done = None;
}

fn finish_register(art_gen: u64, handle: i64) {
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    st.registering = None;
    if let Some((eg, eh, maybe_bytes)) = st.early_done.take()
        && eg == art_gen
        && eh == handle
    {
        if let Some(bytes) = maybe_bytes {
            st.completed = Some((art_gen, bytes));
        }
        return;
    }
    if handle > 0 {
        st.active = Some((art_gen, handle));
    }
}

unsafe extern "C" fn on_http_done(user: usize, handle: i64, answer: *const HttpAnswer) {
    let _ = std::panic::catch_unwind(|| {
        let art_gen = user as u64;
        if answer.is_null() {
            process_answer(art_gen, handle, None, &[]);
            return;
        }
        let ans = unsafe { &*answer };
        let body = if ans.body.is_null() || ans.len == 0 {
            &[]
        } else {
            let len = (ans.len as usize).min(MAX_BYTES + 1);
            unsafe { std::slice::from_raw_parts(ans.body, len) }
        };
        process_answer(art_gen, handle, Some(ans), body);
    });
}

fn cancel_handle(s: &Services, handle: i64) {
    let api = s.host.raw().http;
    unsafe { (api.cancel)(api.ctx, handle) };
}

pub fn update(s: &Services, runtime: *mut c_void) {
    if runtime.is_null() {
        return;
    }
    let mut url_buf = [0u8; 8192];
    let mut art_gen = 0u64;
    let taken = unsafe {
        spotify_radio_take_https_artwork(
            runtime,
            &mut art_gen,
            url_buf.as_mut_ptr().cast(),
            url_buf.len(),
        )
    };
    if taken == 1 {
        let len = url_buf.iter().position(|&b| b == 0).unwrap_or(url_buf.len());
        let url = std::str::from_utf8(&url_buf[..len]).unwrap_or("");
        // Take any active handle and drop STATE before calling cancel (cancel waits for on_http_done).
        let prev = {
            let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
            st.completed = None;
            st.active.take()
        };
        if let Some((_, prev_handle)) = prev {
            cancel_handle(s, prev_handle);
        }
        if !url.is_empty() {
            let api = s.host.raw().http;
            let req = HttpGet {
                size: size_of::<HttpGet>() as u32,
                timeout_ms: TIMEOUT_MS,
                connect_timeout_ms: CONNECT_TIMEOUT_MS,
                reserved: 0,
                url: Utf8::new(url),
                headers: Utf8::new(""),
                body_cap: MAX_BYTES as u64,
                done: Some(on_http_done),
                user: art_gen as usize,
            };
            begin_register(art_gen);
            let handle = unsafe { (api.get)(api.ctx, &req) };
            finish_register(art_gen, handle);
            if handle <= 0 {
                let err = handle as i32;
                let msg = {
                    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
                    if st.last_error != Some(err) {
                        st.last_error = Some(err);
                        Some(format!(
                            "Omni Radio: host.http artwork request refused (err={err})"
                        ))
                    } else {
                        None
                    }
                };
                if let Some(msg) = msg {
                    s.log(&msg);
                }
            }
        }
    }

    let (completed, log_msg) = {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        (st.completed.take(), st.pending_log.take())
    };
    if let Some(msg) = log_msg {
        s.log(&msg);
    }
    if let Some((done_gen, bytes)) = completed {
        unsafe {
            spotify_radio_submit_artwork(runtime, done_gen, bytes.as_ptr(), bytes.len());
        }
    }
}

pub fn shutdown(s: &Services) {
    let prev = {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        st.registering = None;
        st.early_done = None;
        st.completed = None;
        st.pending_log = None;
        st.active.take()
    };
    if let Some((_, handle)) = prev {
        cancel_handle(s, handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        st.active = None;
        st.registering = None;
        st.early_done = None;
        st.completed = None;
        st.last_error = None;
        st.pending_log = None;
    }

    #[test]
    fn accepts_valid_png_jpeg_webp_and_rejects_bad_or_stale_answers() {
        reset();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(32, 0x42);
        assert!(is_valid_image(&png));
        assert!(is_valid_image(&[0xff, 0xd8, 0xff, 0xe0]));
        assert!(is_valid_image(b"RIFF\x10\x00\x00\x00WEBP"));
        assert!(!is_valid_image(b"not-an-image"));
        assert!(!is_valid_image(b"\x89PNG\r\n\x1a\n")); // truncated PNG (< 24 bytes)

        let ok = HttpAnswer {
            error: 0,
            status: 200,
            flags: 0,
            reserved: 0,
            body: png.as_ptr(),
            len: png.len() as u64,
        };
        // Stale handle is ignored.
        STATE.lock().unwrap().active = Some((5, 99));
        process_answer(4, 98, Some(&ok), &png);
        assert!(STATE.lock().unwrap().completed.is_none());
        assert_eq!(STATE.lock().unwrap().active, Some((5, 99)));

        // Truncated answer is rejected.
        let trunc = HttpAnswer {
            flags: HTTP_TRUNCATED,
            ..ok
        };
        process_answer(5, 99, Some(&trunc), &png);
        assert!(STATE.lock().unwrap().completed.is_none());
        assert!(STATE.lock().unwrap().active.is_none());

        // Non-200 HTTP status is rejected.
        STATE.lock().unwrap().active = Some((6, 100));
        let not_found = HttpAnswer { status: 404, ..ok };
        process_answer(6, 100, Some(&not_found), &png);
        assert!(STATE.lock().unwrap().completed.is_none());

        // Valid 200 image is captured.
        STATE.lock().unwrap().active = Some((7, 101));
        process_answer(7, 101, Some(&ok), &png);
        assert_eq!(STATE.lock().unwrap().completed, Some((7, png.clone())));

        // Fast completion arriving BEFORE api.get returns handle is retained.
        reset();
        begin_register(8);
        process_answer(8, 202, Some(&ok), &png);
        assert!(STATE.lock().unwrap().completed.is_none());
        finish_register(8, 202);
        assert_eq!(STATE.lock().unwrap().completed, Some((8, png)));
        assert!(STATE.lock().unwrap().active.is_none());
        assert!(STATE.lock().unwrap().registering.is_none());
    }
}
