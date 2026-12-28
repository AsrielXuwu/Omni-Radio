// SPDX-License-Identifier: GPL-3.0-or-later
mod artwork;
mod audio;
mod backend;
mod input;
mod metadata;
mod player;
mod radio_volume;
mod receiver;
mod skip;
mod station_label;
mod title;
mod volume;
mod wheel;

use backend::*;
use pengvin_mod::{
    Host, LogLevel, NativeMod,
    actions::{KeyChord, PadChord},
    declare_mod,
    hooks::{Memory, Natives},
    input::{MOD_ALT, MOD_CTRL, MOD_SHIFT, PAD_LEFT_THUMB, Pad, VK_F8, VK_H, VK_J, VK_K, VK_L, VK_P},
    overlay::Overlay,
};
use std::{
    ffi::{CStr, CString},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, OnceLock, RwLock, atomic::Ordering},
    thread::JoinHandle,
};

pub struct Services {
    pub host: Host,
    pub base: usize,
    pub image_size: usize,
    pub timestamp: u32,
    pub memory: Memory,
    pub natives: Natives,
    pub data: CString,
}

impl Services {
    pub fn log(&self, message: &str) {
        self.host.log(LogLevel::Info, message);
    }

    pub fn in_view(&self) -> bool {
        self.host.input().window_focused()
    }
}

static SERVICES: OnceLock<Services> = OnceLock::new();
static CONTROLLER: Mutex<Option<Controller>> = Mutex::new(None);
static INPUT: Mutex<Option<input::Input>> = Mutex::new(None);
pub static LIFETIME: RwLock<()> = RwLock::new(());

struct Controller {
    title: title::Title,
    runtime: usize,
    stopped: bool,
    audio: Option<Box<audio::Audio>>,
    monitor: Option<Monitor>,
    said: [u8; 256],
    headphones_tick: u32,
    applied_player_gen: u64,
}

impl Controller {
    fn say(&mut self, s: &Services, info: &Info) {
        if info.status == self.said {
            return;
        }
        self.said = info.status;
        if let Ok(status) = CStr::from_bytes_until_nul(&self.said)
            && !status.is_empty()
        {
            s.log(&format!("Omni Radio: {}", status.to_string_lossy()));
        }
    }

    fn idle(&self) {
        metadata::set_on_foot(false);
        metadata::publish(None, 0);
        wheel::publish(self.runtime as *mut _, None, 0);
        if self.runtime != 0 {
            unsafe {
                spotify_radio_publish(self.runtime as *mut _, &State::new());
            }
        }
        if let Some(i) = INPUT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            i.drain(now(), false);
        }
    }

    fn disable(&mut self, s: &Services, message: &str) {
        s.log(message);
        self.stopped = true;
        title::HOOK_GATE.store(0, Ordering::Release);
        self.monitor.take();
        artwork::shutdown(s);
        if self.runtime != 0 {
            unsafe { spotify_radio_destroy(self.runtime as *mut _) };
            self.runtime = 0;
        }
        self.audio.take();
        self.title.restore(s);
    }
}

struct Monitor {
    stop: Arc<(Mutex<bool>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

unsafe extern "C" {
    fn spotify_radio_set_pause(runtime: *mut std::ffi::c_void, paused: i32);
}

impl Monitor {
    fn start(s: &'static Services, runtime: usize) -> std::io::Result<Self> {
        let stop = Arc::new((Mutex::new(false), Condvar::new()));
        let worker = stop.clone();
        let thread = std::thread::Builder::new()
            .name("radio-pause".into())
            .spawn(move || {
                let (lock, wake) = &*worker;
                loop {
                    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if *guard {
                        break;
                    }
                    drop(guard);
                    unsafe {
                        spotify_radio_set_pause(
                            runtime as *mut _,
                            i32::from(s.paused() != Some(false)),
                        )
                    };
                    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if *guard {
                        break;
                    }
                    let _ = wake.wait_timeout(guard, std::time::Duration::from_millis(20));
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let (lock, wake) = &*self.stop;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

unsafe extern "C" fn on_toggle_volume_action(_user: usize, _id: u32) {
    let _ = std::panic::catch_unwind(|| {
        volume::toggle_popup(SERVICES.get());
    });
}

unsafe extern "C" fn on_volume_config_changed(_user: usize, _id: u32, value: i64) {
    let _ = std::panic::catch_unwind(|| {
        volume::set_from_config(value);
    });
}

unsafe extern "C" fn on_player_preset_changed(_user: usize, _id: u32, index: u32) {
    let _ = std::panic::catch_unwind(|| {
        let (summary, _gen) = player::set_preset(index);
        if let Some(s) = SERVICES.get() {
            s.log(&format!("Omni Radio: player preset -> {summary}"));
        }
    });
}

unsafe extern "C" fn on_player_reload(_user: usize, _id: u32) {
    let _ = std::panic::catch_unwind(|| {
        let (summary, _gen) = player::reload();
        if let Some(s) = SERVICES.get() {
            s.log(&format!("Omni Radio: player config reloaded -> {summary}"));
        }
    });
}

unsafe extern "C" fn on_prev_track_action(_user: usize, _id: u32) {
    let _ = std::panic::catch_unwind(|| {
        let _ = skip::request(skip::CMD_PREV, volume::last_flags(), volume::popup_open());
    });
}

unsafe extern "C" fn on_next_track_action(_user: usize, _id: u32) {
    let _ = std::panic::catch_unwind(|| {
        let _ = skip::request(skip::CMD_NEXT, volume::last_flags(), volume::popup_open());
    });
}

unsafe extern "C" fn on_skip_pad_mode_changed(_user: usize, _id: u32, index: u32) {
    let _ = std::panic::catch_unwind(|| {
        skip::set_pad_mode(index);
    });
}

unsafe extern "C" fn on_language_changed(_user: usize, _id: u32, index: u32) {
    let _ = std::panic::catch_unwind(|| {
        player::set_label_language(index);
    });
}

fn push_input_command(command: u32) {
    if let Some(i) = INPUT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        i.push_command(command, now());
    }
}

unsafe extern "C" fn on_play_pause_action(_user: usize, _id: u32) {
    let _ = std::panic::catch_unwind(|| {
        push_input_command(3);
    });
}

unsafe extern "C" fn on_headphones_action(_user: usize, _id: u32) {
    let _ = std::panic::catch_unwind(|| {
        push_input_command(6);
    });
}

unsafe extern "C" fn on_portable_radio_action(_user: usize, _id: u32) {
    let _ = std::panic::catch_unwind(|| {
        push_input_command(7);
    });
}

struct OmniRadio {
    host: Host,
}

impl NativeMod for OmniRadio {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        let data_dir = PathBuf::from(host.data_dir());
        let data_cstr = CString::new(host.data_dir())
            .map_err(|_| "invalid data directory path".to_owned())?;
        let s = Services {
            host,
            base: host.title_base(),
            image_size: host.title_image_size() as usize,
            timestamp: host.title_timestamp(),
            memory: host.memory(),
            natives: host.natives(),
            data: data_cstr,
        };
        let Some(title) = title::Title::validate(&s) else {
            return Err(
                "unsupported title layout or missing native; initialization refused".to_owned(),
            );
        };
        let hooks = host.hooks();
        if !title.stage(&s, &hooks) {
            return Err("layout hook staging failed".to_owned());
        }
        // Integrate PengVIn's built-in Radio Volume wheel UI & native inside-channel loudness.
        let _ = radio_volume::init(&host);
        volume::init(&data_dir);
        player::init(&data_dir);
        if SERVICES.set(s).is_err() {
            return Err("Omni Radio already initialized".to_owned());
        }
        *CONTROLLER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Controller {
            title,
            runtime: 0,
            stopped: false,
            audio: None,
            monitor: None,
            said: [0; 256],
            headphones_tick: 0,
            applied_player_gen: 0,
        });
        *INPUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(input::Input::default());
        Ok(Self { host })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let _ = host
            .actions()
            .action("volume-popup", "Volume Popup (Wheel Open)")
            .description("Wheel open + Omni Radio selected. Default: F8 / LS. L/R +/-1%, Shift +/-5%, D-Pad/Left Stick; A/B/Enter/Esc closes immediately or auto-closes after 3s idle.")
            .default_key(KeyChord::key(VK_F8))
            .default_pad(PadChord::new(PAD_LEFT_THUMB))
            .consume(false)
            .on_trigger(on_toggle_volume_action, 0);

        if let Some(cfg_id) = host.config().register_int(
            "volume_percent",
            "Omni Radio Volume (%)",
            "Independent DSP volume percentage for Omni Radio (0-100%). Does not affect native stations or player sliders.",
            i64::from(volume::percent()),
            0,
            100,
            1,
            Some(on_volume_config_changed),
            0,
        ) {
            volume::bind_config_id(cfg_id);
        }
        if let Some(lang_id) = host.config().register_choice(
            "station_label_lang",
            "Station Label Language",
            "Live-switches the in-title radio wheel station label between Local(...) and Chinese (zh-CN). PengVIn Mods menu text stays English due to host ABI/font limits.",
            &player::LANG_LABELS,
            player::LANG_ZH,
            Some(on_language_changed),
            0,
        ) {
            player::set_label_language(host.config().get_choice(lang_id));
        }
        if let Some(preset_id) = host.config().register_choice(
            "player_preset",
            "Player Preset",
            "Select which MPRIS player to route (use Custom with data/omni-radio/player.conf for any other player).",
            &player::PRESET_LABELS,
            0,
            Some(on_player_preset_changed),
            0,
        ) {
            let saved = host.config().get_choice(preset_id);
            if saved != 0 {
                let _ = player::set_preset(saved);
            }
        }
        let _ = host.config().register_button(
            "player_reload",
            "Reload Player Config",
            "Reload player.conf and reconnect MPRIS/PipeWire without restarting the game.",
            on_player_reload,
            0,
        );
        let _ = host
            .actions()
            .action("prev-track", "Previous Track (Wheel Open)")
            .description("Wheel open + Omni Radio selected & powered (popup closed). Default key: J. Pad preset (X/B, LT/RT, D-Pad) is set in Skip Buttons (Pad); pad here applies only to Custom Action Binding.")
            .default_key(KeyChord::key(VK_J))
            .consume(false)
            .on_trigger(on_prev_track_action, 0);
        let _ = host
            .actions()
            .action("next-track", "Next Track (Wheel Open)")
            .description("Wheel open + Omni Radio selected & powered (popup closed). Default key: L. Pad preset (X/B, LT/RT, D-Pad) is set in Skip Buttons (Pad); pad here applies only to Custom Action Binding.")
            .default_key(KeyChord::key(VK_L))
            .consume(false)
            .on_trigger(on_next_track_action, 0);
        if let Some(skip_mode_id) = host.config().register_choice(
            "skip_pad_mode",
            "Skip Buttons (Pad)",
            "Wheel open + Omni Radio selected & powered (non-consuming). X=Prev/B=Next, LT=Prev/RT=Next, Up=Prev/Down=Next, Custom Action Binding (uses pad bound on Prev/Next actions above; LT/RT requires this preset), or Disabled.",
            &skip::PAD_MODE_LABELS,
            0,
            Some(on_skip_pad_mode_changed),
            0,
        ) {
            skip::set_pad_mode(host.config().get_choice(skip_mode_id));
        }
        let _ = host
            .actions()
            .action("play-pause", "Play / Pause (Station Active)")
            .description("Toggle player playback while focused, unpaused, and Omni Radio is selected and powered (popup closed). Default: Ctrl+Alt+K.")
            .default_key(KeyChord::new(VK_K, MOD_CTRL | MOD_ALT))
            .consume(false)
            .on_trigger(on_play_pause_action, 0);
        let _ = host
            .actions()
            .action("headphones", "Headphones Toggle (On Foot)")
            .description("Toggle headphones radio on foot while focused and unpaused (works outside the radio wheel). Default: Ctrl+Shift+H.")
            .default_key(KeyChord::new(VK_H, MOD_CTRL | MOD_SHIFT))
            .consume(false)
            .on_trigger(on_headphones_action, 0);
        let _ = host
            .actions()
            .action("portable-radio", "Portable Radio Toggle (On Foot)")
            .description("Toggle portable radio on foot while focused and unpaused (works outside the radio wheel). Default: Ctrl+Shift+P.")
            .default_key(KeyChord::new(VK_P, MOD_CTRL | MOD_SHIFT))
            .consume(false)
            .on_trigger(on_portable_radio_action, 0);
        Ok(())
    }

    fn tick(&self, _frame: u32, _dt: f64, player: bool) {
        if std::panic::catch_unwind(|| run_tick(player)).is_err() {
            shutdown_inner(&self.host);
        }
    }

    fn overlay(&self, surface: &Overlay) {
        wheel::draw(surface);
    }

    fn on_key(&self, vk: u8, down: bool, _repeats: u16, modifiers: u8) -> bool {
        let Some(s) = SERVICES.get() else {
            return false;
        };
        if !s.in_view() {
            return false;
        }
        volume::on_key(Some(s), vk, down, modifiers)
    }

    fn on_gamepad(&self, _slot: u32, connected: bool, pad: &mut Pad) -> u32 {
        if !connected {
            return 0;
        }
        let Some(s) = SERVICES.get() else {
            return 0;
        };
        if !s.in_view() {
            return 0;
        }
        let popup_open = volume::popup_open();
        let consumed = volume::on_gamepad(Some(s), pad.buttons, pad.left_x);
        skip::on_gamepad(
            pad.buttons,
            pad.left_trigger,
            pad.right_trigger,
            volume::last_flags(),
            popup_open,
        );
        if let Some(i) = INPUT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            if popup_open {
                i.drain(now(), false);
                i.pad(0);
            } else {
                i.pad(pad.buttons);
            }
        }
        consumed
    }

    fn shutdown(&self) {
        shutdown_inner(&self.host);
    }
}

fn run_tick(player: bool) {
    let Some(s) = SERVICES.get() else { return };
    let mut guard = CONTROLLER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(c) = guard.as_mut() else { return };
    if c.stopped {
        return;
    }
    if !player || s.natives.script_thread() == 0 {
        c.idle();
        return;
    }
    match c.title.register(s) {
        Ok(false) => {
            c.idle();
            return;
        }
        Err(error) => {
            c.disable(s, &format!("Omni Radio: {error}"));
            return;
        }
        Ok(true) => {}
    }
    let (commands, power) = {
        let mut input = INPUT.lock().unwrap_or_else(|e| e.into_inner());
        input
            .as_mut()
            .map(|i| {
                (
                    i.drain(now(), s.in_view() && s.paused() == Some(false)),
                    i.power,
                )
            })
            .unwrap_or_default()
    };
    let shortcut = commands
        .iter()
        .rev()
        .find(|v| **v == 6 || **v == 7)
        .map_or(0, |v| v - 5);
    c.headphones_tick = c.headphones_tick.wrapping_add(1);
    let check_headphones = c.headphones_tick.is_multiple_of(30);
    let state = c
        .title
        .sample(s, shortcut, power, check_headphones)
        .unwrap_or_else(State::new);
    volume::tick(s, state.flags);
    if c.runtime == 0 && state.flags & VALID != 0 {
        let Some(audio) = audio::Audio::open(s) else {
            c.disable(s, "Omni Radio: PengVIn audio stream unavailable");
            return;
        };
        let output = audio.output();
        c.audio = Some(audio);
        let mut error = [0i8; 256];
        c.runtime = unsafe {
            spotify_radio_create(s.data.as_ptr(), &output, error.as_mut_ptr(), 256)
        } as usize;
        if c.runtime == 0 {
            c.disable(
                s,
                &format!(
                    "Omni Radio: {}",
                    unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy()
                ),
            );
            return;
        }
        match Monitor::start(s, c.runtime) {
            Ok(m) => c.monitor = Some(m),
            Err(e) => {
                c.disable(s, &format!("Omni Radio: pause monitor failed: {e}"));
                return;
            }
        }
        let (cfg, player_gen) = player::current_native();
        unsafe { spotify_radio_set_player_config(c.runtime as *mut _, &cfg) };
        c.applied_player_gen = player_gen;
    }
    if c.runtime == 0 {
        return;
    }
    if player::generation() != c.applied_player_gen {
        let (cfg, player_gen) = player::current_native();
        unsafe { spotify_radio_set_player_config(c.runtime as *mut _, &cfg) };
        c.applied_player_gen = player_gen;
    }
    unsafe {
        spotify_radio_publish(c.runtime as *mut _, &state);
        skip::set_caps(spotify_radio_capabilities(c.runtime as *mut _) as u8);
        if skip::can_skip(state.flags, volume::popup_open()) {
            let skip_cmd = skip::take_pending();
            if skip_cmd != 0 {
                spotify_radio_command(c.runtime as *mut _, u32::from(skip_cmd));
            }
        } else {
            let _ = skip::take_pending();
        }
        if state.flags & (SELECTED | POWERED | FOCUSED | PAUSED) == SELECTED | POWERED | FOCUSED
            && !volume::popup_open()
        {
            for command in commands {
                if command == 3 {
                    spotify_radio_command(c.runtime as *mut _, command);
                }
            }
        }
        let mut diag_buf = [0u8; 512];
        let diag_len =
            spotify_radio_take_diag(c.runtime as *mut _, diag_buf.as_mut_ptr().cast(), diag_buf.len());
        if diag_len > 0
            && let Ok(msg) = std::str::from_utf8(&diag_buf[..diag_len])
        {
            s.log(&format!("Omni Radio: {msg}"));
        }
        let mut info = Info::default();
        let info = (spotify_radio_info(c.runtime as *mut _, &mut info) == 0).then_some(info);
        artwork::update(s, c.runtime as *mut _);
        wheel::publish(c.runtime as *mut _, info.as_ref(), state.flags);
        if let Some(info) = &info {
            c.say(s, info);
        }
        metadata::publish(info, state.flags);
    }
}

fn shutdown_inner(host: &Host) {
    let _ = std::panic::catch_unwind(|| {
        radio_volume::shutdown(host);
        title::HOOK_GATE.store(0, Ordering::Release);
        let _hooks = LIFETIME.write().unwrap_or_else(|e| e.into_inner());
        let controller = CONTROLLER.lock().unwrap_or_else(|e| e.into_inner()).take();
        title::HOOK_GATE.store(0, Ordering::Release);
        *INPUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        volume::reset_on_shutdown();
        if let Some(mut c) = controller {
            c.monitor.take();
            if let Some(s) = SERVICES.get() {
                artwork::shutdown(s);
            }
            if c.runtime != 0 {
                unsafe { spotify_radio_destroy(c.runtime as *mut _) };
                c.runtime = 0;
            }
            if let Some(s) = SERVICES.get() {
                c.title.restore(s);
            }
        }
    });
}

declare_mod!(OmniRadio);

#[cfg(test)]
mod tests;
