# Omni Radio (v0.4.3)

[![CI](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml)
[![Release](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/release.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

**English** · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · [Русский](README.ru.md)

A universal **ABI 1.6+** native Linux **PengVIn** mod (compatible with `0.3.2` Stable `1.8` and Unstable `1.9+`) that routes any desktop music player supporting **MPRIS (D-Bus) + PipeWire** into the in-game radio wheel. Adapted from PengVIn's built-in **Spotify Radio** (by Dot, GPL-3.0-or-later) and **Radio volume**.

> Ships a dependency-free built-in SHA-1 / SHA-256 implementation and uses PengVIn ABI 1.6 `host.http` (`network = true`) for HTTPS cover art — **no direct `libcrypto` or `libcurl` dependency**, so a single release archive works across mainstream Linux distributions.
>
> Mirror: [`git.gtahub.st/asrielxuwu/Omni-Radio`](https://git.gtahub.st/asrielxuwu/Omni-Radio) (automatically mirrored from GitHub on pushes to `main` and new `v*` release tags).

---

## Quick Install

### Option 1: One-Line Installer (Recommended)

Auto-detects your PengVIn `mods` directory, verifies the SHA-256 checksum, checks required runtime libraries, and preserves existing user configuration and volume data:

```bash
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh
```

Useful flags:

```bash
# Specify a custom PengVIn mods directory
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --mods-dir /path/to/PengVIn/mods

# Install a specific release tag
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --version v0.4.3

# Uninstall (keeps config and volume data under .pengvin/)
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --uninstall
```

### Option 2: Manual Download

1. Download `omni-radio-linux-x64.tar.gz` from [GitHub Releases](https://github.com/AsrielXuwu/Omni-Radio/releases/latest) (or the [gtahub mirror](https://git.gtahub.st/asrielxuwu/Omni-Radio/releases)).
2. Extract it into your PengVIn `mods` directory (typically `~/.local/share/PengVIn/mods/`) so the layout is:
   ```text
   ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
   ~/.local/share/PengVIn/mods/omni-radio/mod.toml
   ~/.local/share/PengVIn/mods/omni-radio/icon.svg
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
   ```
3. Open **PengVIn Launcher → Mods**, enable **`Omni Radio`**, and keep built-in **`Radio volume`** and **`Spotify Radio`** disabled.

### Option 3: Build from Source

Dependencies: `dbus`, `pipewire`, `pkg-config`, a C++20 compiler, and Rust (pinned to `1.100.1` via `rust-toolchain.toml`):

```bash
# Arch / CachyOS
sudo pacman -S --needed base-devel pkgconf dbus pipewire rust

# Ubuntu 24.04+ / Debian 13+
sudo apt install -y build-essential pkg-config libdbus-1-dev libpipewire-0.3-dev

# Test and build
cargo test --locked
cargo build --release --locked

# Install
install -Dm755 target/release/libomni_radio.so ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
install -Dm644 mod.toml icon.svg README.md LICENSE ~/.local/share/PengVIn/mods/omni-radio/
install -Dm644 vendor-v1/pengvin-mod/LICENSE ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
```

---

## Linux Distribution Compatibility

Release binaries are built on `ubuntu-24.04` (PipeWire 1.0, glibc 2.39). Direct shared library dependencies are limited to `libdbus-1.so.3`, `libpipewire-0.3.so.0`, `libstdc++.so.6`, `libgcc_s.so.1`, `libm.so.6`, and `libc.so.6`:

| Distribution | Status | Notes |
| --- | --- | --- |
| Arch / CachyOS / EndeavourOS / Manjaro | ✅ Supported | No `openssl-3` compat package needed (no direct `libcrypto` dep) |
| Ubuntu 24.04 / 26.04 / 26.10 | ✅ Supported | Works out of the box |
| Debian 13+ | ✅ Supported | Works out of the box |
| Fedora 40+ / Bazzite / Nobara | ✅ Supported | Works out of the box |
| SteamOS 3.7+ | ✅ Supported | Works out of the box on compatible glibc |
| Ubuntu 22.04 / Debian 12 | ⚠️ Build from source | glibc older than 2.39 |

---

## Supported Players & Presets

Switch presets live under **`Pause → Settings → PengVIn → Mods → Omni Radio → Player Preset`**. The radio wheel station label updates dynamically (showing `本地(...)` in Chinese mode or `Local(...)` in English mode; **`Station Label Language`** defaults to **`Auto / 自动 (System)`**, following `LC_ALL` → `LC_MESSAGES` → `LANGUAGE` → `LANG`):

| `Player Preset` | In-Game Station Label | Description |
| --- | --- | --- |
| `Folia` | `本地(Folia)` | `chthollyphile/folia-major` (supports all built-in sources: QQ Music, Apple Music, Kugou, Bodian, YouTube Music, Spotify, fnMusic, LX sources) |
| `YAQMC` | `本地(YAQMC)` | `YAQMC/YAQMC` third-party QQ Music client (native MPRIS 2.2) |
| `Quaver Music` | `本地(Quaver Music)` | `Team-Quaver/quaver-music` |
| `Lilt` | `本地(Lilt)` | `Amamiya23/Lilt` |
| `Auto (Exclude Browsers)` | `本地(Auto No Web)` | Automatically captures any MPRIS player while excluding browsers (Chrome/Firefox/Edge, etc.; keeps Electron music apps identified as music players) |
| `Auto (All MPRIS)` *(default)* | `本地(Auto ALL)` | Captures any MPRIS player, including browsers |
| `Custom (player.conf)` | `本地(Custom)` | Reads custom routing rules from `player.conf` |

---

## Custom Player Routing (`player.conf`)

A template is generated on first launch at `<mods>/.pengvin/data/omni-radio/player.conf` (never overwritten if it already exists). After editing, click **`Reload Player Config`** in the mod settings menu to hot-reload and safely re-attach the audio route without restarting:

```ini
mode = exact
label = Custom
mpris_names = folia,folia-major
mpris_identities = folia,folia-major
audio_names = folia,folia-major
audio_binaries = folia,folia-major
match_by_pid_only = true
exclude_browsers = true
priority =
artwork_hosts =
allow_any_https_artwork = false
```

- **Finding player names:** run `playerctl -l` to list MPRIS bus names. When no player matches, check `<mods>/.pengvin/logs/omni-radio.log`, which logs detected MPRIS services and same-PID PipeWire streams once per mismatch.
- **`match_by_pid_only`:** when a player reports a generic PipeWire name (such as `Chromium`, `electron`, or `ALSA plug-in`), set this to `true` to match safely within the same PID tree / Flatpak sandbox boundary.
- **`artwork_hosts`:** `file://` and common HTTPS CDNs (QQ, NetEase, Apple, Kugou, Kuwo, Spotify) are built in. Append extra comma-separated domains as needed, or set `allow_any_https_artwork = true` (`host.http` allows up to 10 HTTPS-only redirects; 4 MiB cap and PNG/JPEG/WEBP validation are always enforced).

---

## Key Features

- **Integrated `Radio volume` wheel UI:** includes the native `VOLUME` row and loudness curve for both vehicles and headphones (no need to enable the separate built-in `Radio volume` mod). While tuned to Omni Radio, the fine percentage is displayed inline right after the native tier label (e.g., `音量（中） (75%)`) and restored when switching away.
- **Entity-scoped volume sync:** tracks native loudness baselines per entity handle (`ped` / each vehicle) and only syncs `Y` tier changes while the radio wheel is open, Omni Radio is selected, and the title is not paused — **entering or switching vehicles no longer resets volume to 100%**.
- **Independent fine DSP volume (0%–100%):** applied strictly inside the mod's DSP path, affecting only Omni Radio without touching native radio stations or the desktop player's own volume slider. Persisted to `<mods>/.pengvin/data/omni-radio/volume.txt` and synced with the **`Omni Radio Volume (%)`** slider.
- **Track metadata & cover art:** supports UTF-8 titles/artists (including CJK), local temporary artwork (`file:///tmp/...` read directly without `libcurl`), Spotify cache lookup, and HTTPS artwork via PengVIn ABI 1.6 `host.http` (`network = true`). Preserves the current cover art when browsing adjacent stations and re-reads wheel coordinates at draw time to minimize lag and flicker.
- **Background playback coordination:** keeps the original `Spotify Radio` play/pause coordination logic (`backend/controller.h` unchanged).

---

## Controls

| Action | Keyboard | Controller | Active When |
| --- | --- | --- | --- |
| Cycle native Low / Medium / High tier | `G` | `Y` | Radio wheel is open |
| Toggle fine-volume popup | **`F8`** *(rebindable)* | **`LS`** *(rebindable)* | Radio wheel is open and Omni Radio is selected (does not consume gameplay inputs outside the wheel) |
| Adjust fine volume | `← / →` (`±1%`), `Shift` (`±5%`) | D-Pad `← / →` or Left Stick | Fine-volume popup is open (holding keeps popup open even if blocking D-Pad closes the wheel underneath; no toast echo while adjusting) |
| Confirm & close popup | `Enter` / `Esc` / toggle key | `A` / `B` / toggle button | Instant close, or auto-closes `3s` after leaving the wheel/station without adjusting (`8s` max cap while holding; instant on Pause / focus loss) |
| Previous / Next track | **`J` / `L`** *(rebindable)* | **`X` / `B`** *(default preset via `Skip Buttons (Pad)`: `X/B`, `LT/RT`, `UP/DN`, `Custom Action Binding`, or `Disabled`; Actions tab Gamepad column defaults to Unbound because `PadChord` is digital-only)* | Radio wheel is open, Omni Radio is selected, powered on, and popup is closed |
| Play / Pause | **`Ctrl+Alt+K`** *(rebindable, keyboard only)* | Ignored | Focused, unpaused, Omni Radio selected and powered on (popup closed) |
| Headphones / Portable radio on foot | **`Ctrl+Shift+H` / `Ctrl+Shift+P`** *(rebindable, keyboard only)* | Ignored | Focused and unpaused (works outside the radio wheel). **Software audio override** matching original `Spotify Radio` / `YTMusic Radio` (does not equip 3D headphones or change the in-title station index). |

---

## Notes & Credits

- **`Reset Mod Defaults`** restores mod-owned settings (`75%` volume, `Auto` language, `Auto (All MPRIS)` preset, `X / B` pad skip). Action keybinds are owned by PengVIn's shared `<mods>/.pengvin/hotkeys.toml` (the ABI has no `reset_binding` API), so reset keybinds in PengVIn's Hotkeys UI or remove the `[actions."omni-radio:*"]` sections from `hotkeys.toml`.
- PengVIn mod menu labels and descriptions are bilingual (`English / 中文`). Because PengVIn's `ConfigApi` / `ActionsApi` register text once at startup and the in-game overlay font (`Inter`) lacks CJK glyphs, the Chinese portion may render as `?` inside the in-game Mods menu while displaying normally in the desktop launcher; the in-title station label (`本地(...)` / `Local(...)`) uses the title's own font and switches live.

- Keep built-in **`Radio volume`** and **`Spotify Radio`** disabled to avoid duplicate gain or stations. Because Omni Radio disables itself on unsupported registry counts whenever another mod adds a radio station, it conflicts with any mod that adds a radio station (e.g., Nubston Radio Manager, Non-Stop-Pop, Yumi Co. Radio, PengFM, Skyline, Kerosene, YTMusic Radio, Custom Radio, and Plaza Radio).
- Default hotkey overlaps: `F8` (rebindable) overlaps with ViceDrive, Uno com Escada, FasterMP, Skyline, Webshooters, Friendzone, Menu Mouse, and SE Speedometer; wheel-scoped shortcuts overlap with `J` (The Contractor, Brake Check), `L` (Lightbar, Hair Control, Brake Check), and `LS` / `G` (Game DeVIce); `Ctrl+Shift+P` overlaps with Brian's Boatworks & Marina (save equipment).
- For Electron-based players (`folia-major`, `YAQMC`, `Quaver Music`), minimizing the player window to the system tray helps reduce CPU/GPU overhead while playing.
- Adapted from PengVIn's built-in **Spotify Radio** (by Dot) and **Radio volume**, with upstream lineage from **Alex Guale Muñoz** and **SardineCat** (`LARP-SpotifyRadio`, per PengVIn's `THIRD-PARTY.md`). Licensed under [GPL-3.0-or-later](LICENSE).
- Bundles `pengvin-mod` under the [MIT License](vendor-v1/pengvin-mod/LICENSE) (included as `LICENSE-pengvin-mod` in release archives).
