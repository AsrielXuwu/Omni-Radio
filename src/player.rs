// SPDX-License-Identifier: GPL-3.0-or-later
// Player presets and custom player.conf parser for MPRIS + PipeWire + artwork routing.
use std::{
    ffi::c_char,
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
};

pub const SR_PLAYER_MODE_EXACT: u32 = 0;
pub const SR_PLAYER_MODE_AUTO: u32 = 1;
pub const SR_PLAYER_FLAG_MATCH_BY_PID: u32 = 1;
pub const SR_PLAYER_FLAG_EXCLUDE_BROWSERS: u32 = 2;
pub const SR_PLAYER_FLAG_ALLOW_ANY_HTTPS: u32 = 4;

pub const DEFAULT_PRESET_INDEX: u32 = 5;

pub const PRESET_LABELS: [&str; 7] = [
    "Folia",
    "YAQMC",
    "Quaver Music",
    "Lilt",
    "Auto (Exclude Browsers)",
    "Auto (All MPRIS)",
    "Custom (player.conf)",
];

pub const LANG_LABELS: [&str; 3] = [
    "Auto / 自动 (System)",
    "English",
    "Chinese (zh-CN) / 简体中文",
];
pub const LANG_AUTO: u32 = 0;
pub const LANG_EN: u32 = 1;
pub const LANG_ZH: u32 = 2;

pub const DISPLAY_NAMES_EN_NUL: [&[u8]; 7] = [
    b"Local(Folia)\0",
    b"Local(YAQMC)\0",
    b"Local(Quaver Music)\0",
    b"Local(Lilt)\0",
    b"Local(Auto No Web)\0",
    b"Local(Auto ALL)\0",
    b"Local(Custom)\0",
];

pub const DISPLAY_NAMES_ZH_NUL: [&[u8]; 7] = [
    "本地(Folia)\0".as_bytes(),
    "本地(YAQMC)\0".as_bytes(),
    "本地(Quaver Music)\0".as_bytes(),
    "本地(Lilt)\0".as_bytes(),
    "本地(Auto No Web)\0".as_bytes(),
    "本地(Auto ALL)\0".as_bytes(),
    "本地(Custom)\0".as_bytes(),
];

static LABEL_LANG: AtomicU32 = AtomicU32::new(LANG_AUTO);
static SYSTEM_IS_ZH: AtomicU32 = AtomicU32::new(u32::MAX);

fn is_zh_locale_value(value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    !v.is_empty() && v != "c" && v != "posix" && (v == "zh" || v.starts_with("zh_") || v.starts_with("zh-"))
}

fn detect_system_is_zh() -> bool {
    for key in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        if let Ok(val) = std::env::var(key) {
            let first = val.split(':').next().unwrap_or("").trim();
            if !first.is_empty() {
                return is_zh_locale_value(first);
            }
        }
    }
    false
}

fn resolved_system_is_zh() -> bool {
    let cached = SYSTEM_IS_ZH.load(Ordering::Relaxed);
    if cached != u32::MAX {
        return cached != 0;
    }
    let zh = detect_system_is_zh();
    SYSTEM_IS_ZH.store(u32::from(zh), Ordering::Relaxed);
    zh
}

pub fn set_label_language(index: u32) {
    let clamped = index.min(LANG_ZH);
    LABEL_LANG.store(clamped, Ordering::Relaxed);
}

pub fn label_language() -> usize {
    match LABEL_LANG.load(Ordering::Relaxed) {
        LANG_EN => 0,
        LANG_ZH => 1,
        _ => usize::from(resolved_system_is_zh()),
    }
}

pub fn preset_index() -> usize {
    (PRESET_INDEX.load(Ordering::Relaxed) as usize).min(DISPLAY_NAMES_ZH_NUL.len() - 1)
}

pub fn display_names_for_lang(lang: usize) -> &'static [&'static [u8]; 7] {
    if lang == 0 {
        &DISPLAY_NAMES_EN_NUL
    } else {
        &DISPLAY_NAMES_ZH_NUL
    }
}

pub fn station_display_cbytes() -> &'static [u8] {
    display_names_for_lang(label_language())[preset_index()]
}

pub fn station_display_str_for(lang: usize, index: usize) -> &'static str {
    let table = display_names_for_lang(lang);
    let bytes = table[index.min(table.len() - 1)];
    std::str::from_utf8(&bytes[..bytes.len() - 1]).unwrap_or("Local(Folia)")
}

pub fn is_station_label(text: &[u8]) -> bool {
    let Some(t) = text.strip_suffix(&[0]) else {
        return false;
    };
    if t.eq_ignore_ascii_case(b"Folia") || t.eq_ignore_ascii_case(b"Folia Radio") {
        return true;
    }
    DISPLAY_NAMES_ZH_NUL
        .iter()
        .chain(DISPLAY_NAMES_EN_NUL.iter())
        .any(|d| &d[..d.len() - 1] == t)
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativePlayerConfig {
    pub size: u32,
    pub abi: u32,
    pub mode: u32,
    pub flags: u32,
    pub mpris_names: [c_char; 512],
    pub mpris_identities: [c_char; 512],
    pub audio_names: [c_char; 512],
    pub audio_binaries: [c_char; 512],
    pub priority: [c_char; 512],
    pub artwork_hosts: [c_char; 512],
    pub label: [c_char; 64],
}

impl Default for NativePlayerConfig {
    fn default() -> Self {
        Self {
            size: size_of::<Self>() as u32,
            abi: crate::backend::ABI_VERSION,
            mode: SR_PLAYER_MODE_EXACT,
            flags: SR_PLAYER_FLAG_EXCLUDE_BROWSERS,
            mpris_names: [0; 512],
            mpris_identities: [0; 512],
            audio_names: [0; 512],
            audio_binaries: [0; 512],
            priority: [0; 512],
            artwork_hosts: [0; 512],
            label: [0; 64],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerConfig {
    pub mode: u32,
    pub match_by_pid_only: bool,
    pub exclude_browsers: bool,
    pub allow_any_https_artwork: bool,
    pub mpris_names: String,
    pub mpris_identities: String,
    pub audio_names: String,
    pub audio_binaries: String,
    pub priority: String,
    pub artwork_hosts: String,
    pub label: String,
}

impl PlayerConfig {
    pub fn preset(index: u32) -> Self {
        match index {
            1 => Self {
                mode: SR_PLAYER_MODE_EXACT,
                match_by_pid_only: true,
                exclude_browsers: true,
                allow_any_https_artwork: false,
                mpris_names: "yaqmc".into(),
                mpris_identities: "yaqmc".into(),
                audio_names: "yaqmc".into(),
                audio_binaries: "yaqmc".into(),
                priority: String::new(),
                artwork_hosts: String::new(),
                label: "YAQMC".into(),
            },
            2 => Self {
                mode: SR_PLAYER_MODE_EXACT,
                match_by_pid_only: true,
                exclude_browsers: true,
                allow_any_https_artwork: false,
                mpris_names: "quaver,quaver-music".into(),
                mpris_identities: "quaver,quaver music,quaver-music".into(),
                audio_names: "quaver,quaver-music".into(),
                audio_binaries: "quaver,quaver-music".into(),
                priority: String::new(),
                artwork_hosts: String::new(),
                label: "Quaver".into(),
            },
            3 => Self {
                mode: SR_PLAYER_MODE_EXACT,
                match_by_pid_only: true,
                exclude_browsers: true,
                allow_any_https_artwork: false,
                mpris_names: "lilt".into(),
                mpris_identities: "lilt".into(),
                audio_names: "lilt".into(),
                audio_binaries: "lilt".into(),
                priority: String::new(),
                artwork_hosts: String::new(),
                label: "Lilt".into(),
            },
            4 => Self {
                mode: SR_PLAYER_MODE_AUTO,
                match_by_pid_only: true,
                exclude_browsers: true,
                allow_any_https_artwork: false,
                mpris_names: String::new(),
                mpris_identities: String::new(),
                audio_names: String::new(),
                audio_binaries: String::new(),
                priority: String::new(),
                artwork_hosts: String::new(),
                label: "Player".into(),
            },
            5 => Self {
                mode: SR_PLAYER_MODE_AUTO,
                match_by_pid_only: true,
                exclude_browsers: false,
                allow_any_https_artwork: false,
                mpris_names: String::new(),
                mpris_identities: String::new(),
                audio_names: String::new(),
                audio_binaries: String::new(),
                priority: String::new(),
                artwork_hosts: String::new(),
                label: "MPRIS".into(),
            },
            _ => Self {
                mode: SR_PLAYER_MODE_EXACT,
                match_by_pid_only: false,
                exclude_browsers: true,
                allow_any_https_artwork: false,
                mpris_names: "folia,folia-major".into(),
                mpris_identities: "folia,folia-major".into(),
                audio_names: "folia,folia-major".into(),
                audio_binaries: "folia,folia-major".into(),
                priority: String::new(),
                artwork_hosts: String::new(),
                label: "Folia".into(),
            },
        }
    }

    pub fn to_native(&self) -> NativePlayerConfig {
        let mut flags = 0u32;
        if self.match_by_pid_only {
            flags |= SR_PLAYER_FLAG_MATCH_BY_PID;
        }
        if self.exclude_browsers {
            flags |= SR_PLAYER_FLAG_EXCLUDE_BROWSERS;
        }
        if self.allow_any_https_artwork {
            flags |= SR_PLAYER_FLAG_ALLOW_ANY_HTTPS;
        }
        let mut out = NativePlayerConfig {
            size: size_of::<NativePlayerConfig>() as u32,
            abi: crate::backend::ABI_VERSION,
            mode: self.mode,
            flags,
            ..NativePlayerConfig::default()
        };
        copy_utf8(&mut out.mpris_names, &self.mpris_names);
        copy_utf8(&mut out.mpris_identities, &self.mpris_identities);
        copy_utf8(&mut out.audio_names, &self.audio_names);
        copy_utf8(&mut out.audio_binaries, &self.audio_binaries);
        copy_utf8(&mut out.priority, &self.priority);
        copy_utf8(&mut out.artwork_hosts, &self.artwork_hosts);
        copy_utf8(&mut out.label, &self.label);
        out
    }
}

fn copy_utf8<const N: usize>(dst: &mut [c_char; N], src: &str) {
    dst.fill(0);
    let max = N.saturating_sub(1);
    let mut len = src.len().min(max);
    while len > 0 && !src.is_char_boundary(len) {
        len -= 1;
    }
    for (slot, byte) in dst.iter_mut().zip(src.as_bytes()[..len].iter()) {
        *slot = *byte as c_char;
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn strip_quotes(s: &str) -> &str {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

pub fn parse_conf(text: &str) -> PlayerConfig {
    let mut cfg = PlayerConfig::preset(0);
    cfg.label = "Custom".into();
    cfg.match_by_pid_only = true;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = strip_quotes(v);
        match key.as_str() {
            "mode" => match val.to_ascii_lowercase().as_str() {
                "auto" => cfg.mode = SR_PLAYER_MODE_AUTO,
                "exact" | "custom" => cfg.mode = SR_PLAYER_MODE_EXACT,
                _ => {}
            },
            "mpris_names" => cfg.mpris_names = val.to_owned(),
            "mpris_identities" => cfg.mpris_identities = val.to_owned(),
            "audio_names" => cfg.audio_names = val.to_owned(),
            "audio_binaries" => cfg.audio_binaries = val.to_owned(),
            "priority" => cfg.priority = val.to_owned(),
            "artwork_hosts" => cfg.artwork_hosts = val.to_owned(),
            "label" => {
                if !val.is_empty() {
                    cfg.label = val.to_owned();
                }
            }
            "match_by_pid_only" => {
                if let Some(b) = parse_bool(val) {
                    cfg.match_by_pid_only = b;
                }
            }
            "exclude_browsers" => {
                if let Some(b) = parse_bool(val) {
                    cfg.exclude_browsers = b;
                }
            }
            "allow_any_https_artwork" => {
                if let Some(b) = parse_bool(val) {
                    cfg.allow_any_https_artwork = b;
                }
            }
            _ => {}
        }
    }
    cfg
}

const TEMPLATE_CONF: &str = "\
# Custom player routing for Omni Radio (selected via Player Preset = Custom (player.conf)).
# After editing, click \"Reload Player Config\" in PengVIn -> Mods -> Omni Radio (no restart needed).
# Tip: run `playerctl -l` for MPRIS bus names, or check omni-radio.log for detected players/streams.

# Mode: exact (match lists below) or auto (any MPRIS player)
mode = exact

# Display name used in status/log messages
label = Custom

# Comma-separated, case-insensitive MPRIS bus names (without org.mpris.MediaPlayer2.)
# Examples: folia,folia-major | yaqmc | quaver,quaver-music | lilt | spotify | mpv | vlc
mpris_names = folia,folia-major

# Comma-separated, case-insensitive org.mpris.MediaPlayer2.Identity values
# (needed for Electron/Chromium apps that expose chromium.instance<PID>)
mpris_identities = folia,folia-major

# PipeWire Stream/Output/Audio app.name and application.process.binary filters
audio_names = folia,folia-major
audio_binaries = folia,folia-major

# When true, any PipeWire output stream inside the matched MPRIS player's PID tree
# (or same Flatpak sandbox) is accepted even if app.name is generic (e.g. Chromium / electron).
match_by_pid_only = true

# In auto mode, ignore browsers (Chrome/Firefox/Edge/etc.) unless Identity is a music app
exclude_browsers = true

# Optional tie-breaker order when multiple matching players are running (comma-separated)
priority =

# Optional extra HTTPS artwork domains (comma-separated; QQ/NetEase/Apple/file:// are built in)
artwork_hosts =

# Set to true to allow artwork from any HTTPS host (still size/timeout/format-checked)
allow_any_https_artwork = false
";

struct State {
    conf_path: Option<PathBuf>,
    config: PlayerConfig,
}

static STATE: Mutex<State> = Mutex::new(State {
    conf_path: None,
    config: PlayerConfig {
        mode: SR_PLAYER_MODE_EXACT,
        match_by_pid_only: false,
        exclude_browsers: true,
        allow_any_https_artwork: false,
        mpris_names: String::new(),
        mpris_identities: String::new(),
        audio_names: String::new(),
        audio_binaries: String::new(),
        priority: String::new(),
        artwork_hosts: String::new(),
        label: String::new(),
    },
});
static PRESET_INDEX: AtomicU32 = AtomicU32::new(DEFAULT_PRESET_INDEX);
static GENERATION: AtomicU64 = AtomicU64::new(1);

pub fn conf_path(data_dir: &Path) -> PathBuf {
    data_dir.join("player.conf")
}

pub fn init(data_dir: &Path) {
    let path = conf_path(data_dir);
    if !path.exists() {
        let _ = fs::create_dir_all(data_dir);
        let _ = fs::write(&path, TEMPLATE_CONF);
    }
    let idx = PRESET_INDEX.load(Ordering::Relaxed);
    let config = resolve(idx, Some(&path));
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    st.conf_path = Some(path);
    st.config = config;
    GENERATION.fetch_add(1, Ordering::Release);
}

fn resolve(index: u32, path: Option<&Path>) -> PlayerConfig {
    if index == 6 {
        if let Some(p) = path
            && let Ok(text) = fs::read_to_string(p)
        {
            return parse_conf(&text);
        }
        let mut fallback = PlayerConfig::preset(0);
        fallback.label = "Custom".into();
        fallback.match_by_pid_only = true;
        return fallback;
    }
    PlayerConfig::preset(index)
}

pub fn set_preset(index: u32) -> (String, u64) {
    let clamped = index.min((PRESET_LABELS.len() - 1) as u32);
    PRESET_INDEX.store(clamped, Ordering::Relaxed);
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let next = resolve(clamped, st.conf_path.as_deref());
    let summary = format!(
        "{} (mode={}, match_by_pid={}, exclude_browsers={})",
        next.label,
        if next.mode == SR_PLAYER_MODE_AUTO {
            "auto"
        } else {
            "exact"
        },
        next.match_by_pid_only,
        next.exclude_browsers,
    );
    st.config = next;
    let next_gen = GENERATION.fetch_add(1, Ordering::Release) + 1;
    (summary, next_gen)
}

pub fn reload() -> (String, u64) {
    set_preset(PRESET_INDEX.load(Ordering::Relaxed))
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

pub fn current_native() -> (NativePlayerConfig, u64) {
    let st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let next_gen = GENERATION.load(Ordering::Acquire);
    (st.config.to_native(), next_gen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_defaults_include_folia_yaqmc_quaver_lilt_and_both_autos() {
        let folia = PlayerConfig::preset(0);
        assert_eq!(folia.label, "Folia");
        assert!(!folia.match_by_pid_only);
        assert_eq!(folia.mode, SR_PLAYER_MODE_EXACT);

        assert_eq!(PlayerConfig::preset(1).mpris_names, "yaqmc");
        assert!(PlayerConfig::preset(2).mpris_identities.contains("quaver"));
        assert_eq!(PlayerConfig::preset(3).mpris_names, "lilt");

        let auto_no_browser = PlayerConfig::preset(4);
        assert_eq!(auto_no_browser.mode, SR_PLAYER_MODE_AUTO);
        assert!(auto_no_browser.exclude_browsers);
        assert!(auto_no_browser.match_by_pid_only);

        let auto_all = PlayerConfig::preset(5);
        assert_eq!(auto_all.mode, SR_PLAYER_MODE_AUTO);
        assert!(!auto_all.exclude_browsers);
        assert!(auto_all.match_by_pid_only);

        assert_eq!(station_display_str_for(1, 0), "本地(Folia)");
        assert_eq!(station_display_str_for(1, 1), "本地(YAQMC)");
        assert_eq!(station_display_str_for(1, 2), "本地(Quaver Music)");
        assert_eq!(station_display_str_for(1, 3), "本地(Lilt)");
        assert_eq!(station_display_str_for(1, 4), "本地(Auto No Web)");
        assert_eq!(station_display_str_for(1, 5), "本地(Auto ALL)");
        assert_eq!(station_display_str_for(1, 6), "本地(Custom)");
        assert_eq!(station_display_str_for(0, 0), "Local(Folia)");
        assert_eq!(station_display_str_for(0, 1), "Local(YAQMC)");
        assert_eq!(station_display_str_for(0, 2), "Local(Quaver Music)");
        assert_eq!(station_display_str_for(0, 3), "Local(Lilt)");
        assert_eq!(station_display_str_for(0, 4), "Local(Auto No Web)");
        assert_eq!(station_display_str_for(0, 5), "Local(Auto ALL)");
        assert_eq!(station_display_str_for(0, 6), "Local(Custom)");
        assert!(is_zh_locale_value("zh_CN.UTF-8"));
        assert!(is_zh_locale_value("zh-Hans"));
        assert!(is_zh_locale_value("zh"));
        assert!(!is_zh_locale_value("en_US.UTF-8"));
        assert!(!is_zh_locale_value("ja_JP.UTF-8"));
        assert!(!is_zh_locale_value("C"));
        assert!(is_station_label(b"Folia\0"));
        assert!(is_station_label("本地(Auto No Web)\0".as_bytes()));
        assert!(is_station_label("本地(Auto ALL)\0".as_bytes()));
        assert!(is_station_label(b"Local(Auto No Web)\0"));
        assert!(is_station_label(b"Local(Lilt)\0"));
        assert!(!is_station_label(b"WKTT\0"));
    }

    #[test]
    fn parse_conf_handles_comments_quotes_and_custom_fields() {
        let cfg = parse_conf(
            "
            # comment
            mode = auto
            label = MyPlayer
            mpris_names = \"mpv, vlc\"
            mpris_identities = 'mpv'
            audio_names = mpv
            audio_binaries = mpv
            match_by_pid_only = true
            exclude_browsers = false
            priority = mpv,vlc
            artwork_hosts = cdn.example.com, art.test.org
            allow_any_https_artwork = yes
            ",
        );
        assert_eq!(cfg.mode, SR_PLAYER_MODE_AUTO);
        assert_eq!(cfg.label, "MyPlayer");
        assert_eq!(cfg.mpris_names, "mpv, vlc");
        assert_eq!(cfg.mpris_identities, "mpv");
        assert!(cfg.match_by_pid_only);
        assert!(!cfg.exclude_browsers);
        assert!(cfg.allow_any_https_artwork);
        assert_eq!(cfg.priority, "mpv,vlc");
        assert_eq!(cfg.artwork_hosts, "cdn.example.com, art.test.org");
    }

    #[test]
    fn parse_conf_template_is_valid() {
        let cfg = parse_conf(TEMPLATE_CONF);
        assert_eq!(cfg.mode, SR_PLAYER_MODE_EXACT);
        assert_eq!(cfg.mpris_names, "folia,folia-major");
        assert!(cfg.match_by_pid_only);
        assert!(cfg.exclude_browsers);
        assert!(!cfg.allow_any_https_artwork);
    }

    #[test]
    fn native_conversion_truncates_utf8_cleanly() {
        let mut cfg = PlayerConfig::preset(0);
        cfg.label = "测试播放器".repeat(20);
        let native = cfg.to_native();
        assert_eq!(native.label[63], 0);
        let bytes: Vec<u8> = native
            .label
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        assert!(std::str::from_utf8(&bytes).is_ok());
    }
}
