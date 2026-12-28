# Omni Radio (v0.4.3)

[![CI](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml)
[![Release](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/release.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

[English](README.md) · **简体中文** · [日本語](README.ja.md) · [Español](README.es.md) · [Русский](README.ru.md)

基于 PengVIn 内置 **Spotify Radio**（作者 Dot，GPL-3.0-or-later）与 **Radio volume** 整合改造的独立 **ABI 1.6+**（兼容 `0.3.2` 稳定版 `1.8` 与 `Unstable` `1.9+`）通用电台模组。通过 **MPRIS (D-Bus) + PipeWire** 将 Linux 上的任意桌面音乐播放器接入游戏内电台轮盘。

> 已内置零依赖 SHA-1 / SHA-256 实现，并通过 PengVIn ABI 1.6 `host.http`（`network = true`）拉取 HTTPS 封面，**不再直接依赖 `libcrypto` 或 `libcurl`**，单一构建包即可兼容主流 Linux 发行版。
>
> 镜像仓库：[`git.gtahub.st/asrielxuwu/Omni-Radio`](https://git.gtahub.st/asrielxuwu/Omni-Radio)（通过 GitHub Actions 自动同步 `main` 分支与新发布的 `v*` Release）。

---

## 快速安装

### 方式一：一键安装（推荐）

自动检测 PengVIn 的 `mods` 目录、校验 SHA-256、检查运行库，并保留已有用户配置与音量数据：

```bash
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh
```

常用参数：

```bash
# 指定自定义 PengVIn mods 目录
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --mods-dir /path/to/PengVIn/mods

# 安装指定版本
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --version v0.4.3

# 卸载（保留 .pengvin/ 下的配置与音量数据）
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --uninstall
```

### 方式二：手动下载

1. 前往 [GitHub Releases](https://github.com/AsrielXuwu/Omni-Radio/releases/latest)（或 [gtahub 镜像](https://git.gtahub.st/asrielxuwu/Omni-Radio/releases)）下载 `omni-radio-linux-x64.tar.gz`。
2. 解压到 PengVIn 的 `mods` 目录（通常为 `~/.local/share/PengVIn/mods/`），确保路径为：
   ```text
   ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
   ~/.local/share/PengVIn/mods/omni-radio/mod.toml
   ~/.local/share/PengVIn/mods/omni-radio/icon.svg
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
   ```
3. 在 **PengVIn 启动器 → Mods** 中启用 **`Omni Radio`**，并保持内置 **`Radio volume`** 和 **`Spotify Radio`** 关闭。

### 方式三：从源码编译

运行/编译依赖：`dbus`、`pipewire`（及 `pkg-config`、C++20 编译器、由 `rust-toolchain.toml` 固定的 Rust `1.100.1`）：

```bash
# Arch / CachyOS
sudo pacman -S --needed base-devel pkgconf dbus pipewire rust

# Ubuntu 24.04+ / Debian 13+
sudo apt install -y build-essential pkg-config libdbus-1-dev libpipewire-0.3-dev

# 编译并测试
cargo test --locked
cargo build --release --locked

# 安装
install -Dm755 target/release/libomni_radio.so ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
install -Dm644 mod.toml icon.svg README.md LICENSE ~/.local/share/PengVIn/mods/omni-radio/
install -Dm644 vendor-v1/pengvin-mod/LICENSE ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
```

---

## Linux 发行版兼容性

发布包在 `ubuntu-24.04`（PipeWire 1.0，glibc 2.39）构建，直接动态依赖仅包含 `libdbus-1.so.3`、`libpipewire-0.3.so.0`、`libstdc++.so.6`、`libgcc_s.so.1`、`libm.so.6`、`libc.so.6`：

| 发行版 | 状态 | 说明 |
| --- | --- | --- |
| Arch / CachyOS / EndeavourOS / Manjaro | ✅ 支持 | 无需 `openssl-3` 兼容包（已移除 `libcrypto` 直接依赖） |
| Ubuntu 24.04 / 26.04 / 26.10 | ✅ 支持 | 原生支持 |
| Debian 13+ | ✅ 支持 | 原生支持 |
| Fedora 40+ / Bazzite / Nobara | ✅ 支持 | 原生支持 |
| SteamOS 3.7+ | ✅ 支持 | glibc 满足即可开箱即用 |
| Ubuntu 22.04 / Debian 12 | ⚠️ 建议源码编译 | glibc 低于 2.39 |

---

## 支持播放器与预设

在 **`暂停 → 设置 → PengVIn → Mods → Omni Radio → Player Preset`** 中直接切换，游戏内电台轮盘名称会动态更新（中文模式为 `本地(...)`，英文模式为 `Local(...)`；**`Station Label Language`** 默认 **`Auto / 自动 (System)`**，自动按 `LC_ALL` → `LC_MESSAGES` → `LANGUAGE` → `LANG` 判断）：

| `Player Preset` 选项 | 游戏内电台名称 | 说明 |
| --- | --- | --- |
| `Folia` | `本地(Folia)` | `chthollyphile/folia-major`（支持全部内置音源：QQ 音乐、Apple Music、酷狗、波点、YouTube Music、Spotify、飞牛音乐、LX 音源） |
| `YAQMC` | `本地(YAQMC)` | `YAQMC/YAQMC` 第三方 QQ 音乐客户端（原生 MPRIS 2.2） |
| `Quaver Music` | `本地(Quaver Music)` | `Team-Quaver/quaver-music` |
| `Lilt` | `本地(Lilt)` | `Amamiya23/Lilt` |
| `Auto (Exclude Browsers)` | `本地(Auto No Web)` | 自动捕获任意 MPRIS 播放器；排除 Chrome/Firefox/Edge 等浏览器（保留 `Identity` 为音乐应用的 Electron 播放器） |
| `Auto (All MPRIS)` *(默认)* | `本地(Auto ALL)` | 不排除浏览器，捕获任意 MPRIS 播放器 |
| `Custom (player.conf)` | `本地(Custom)` | 读取自定义配置文件，支持任意支持 MPRIS 的播放器 |

---

## 自定义播放器配置（`player.conf`）

首次启动会自动生成模板：`<mods>/.pengvin/data/omni-radio/player.conf`（已存在则不会覆盖）。编辑保存后无需重启游戏，点击模组菜单里的 **`Reload Player Config`** 即可热重载并安全重新挂载音频路由。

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

- **查包名技巧**：运行 `playerctl -l` 查看 MPRIS 服务名；或未匹配时直接查看 `<mods>/.pengvin/logs/omni-radio.log`，模组会自动打印一次当前检测到的 MPRIS 列表与同 PID 的 PipeWire 流信息。
- **`match_by_pid_only`**：当目标播放器在 PipeWire 上报通用名（如 `Chromium` / `electron` / `ALSA plug-in`）时，设为 `true` 即可在严格 PID 进程树 / 同 Flatpak 沙盒边界内安全接管。
- **`artwork_hosts`**：默认已内置 `file://` 及 QQ、网易云、Apple、酷狗、酷我、Spotify 常见 HTTPS 域名；如需其他域名可逗号分隔追加，或设 `allow_any_https_artwork = true`（`host.http` 仅允许最多 10 次纯 HTTPS 重定向；4 MiB 上限与 PNG/JPEG/WEBP 格式校验始终生效）。

---

## 核心特性

- **单模组完整集成 `Radio volume`**：内置车机与耳机电台轮盘原生 `VOLUME` 行及响度曲线（无需另开内置 `Radio volume` 模组），选中本电台时直接在原生档位文字后显示百分比（如 **`音量（中） (75%)`**），切走后自动还原。
- **实体隔离的音量同步**：按实体句柄（`ped` / 各载具）隔离原生响度基线，且仅在打开电台轮盘、选中本电台且未暂停时同步 `Y` 档位变化——**刚进入载具或换车不再误跳到 100%**。
- **独立精细音量（0%–100%）**：纯模组内 DSP 增益，仅影响 Omni Radio，不改动游戏原生电台或播放器自身滑块；数据自动保存到 `<mods>/.pengvin/data/omni-radio/volume.txt`，并与 **`Omni Radio Volume (%)`** 设置滑块同步。
- **歌名与封面**：支持中文 UTF-8 标题与歌手、直读本地临时封面（`file:///tmp/...`，无需 `libcurl`）、Spotify 缓存读取，以及通过 PengVIn ABI 1.6 `host.http`（`network = true`）在网络隔离之外拉取 HTTPS 封面；左右切换其他电台时保留当前歌曲封面，合成绘制时实时重读轮盘坐标以减少滞后与闪烁。
- **后台播放**：保留原版 `Spotify Radio` 的后台播放/暂停协调逻辑（`backend/controller.h` 未改动）。

---

## 按键说明

| 操作 | 键盘 | 手柄 | 生效条件 |
| --- | --- | --- | --- |
| 切换原生低/中/高档位 | `G` | `Y` | 打开电台轮盘时 |
| 呼出 / 关闭精细音量面板 | **`F8`** *(可自定义)* | **`LS`（左摇杆按压）** *(可自定义)* | 打开电台轮盘且选中本电台时开启（不占用平时游玩按键） |
| 精细调节音量 | `← / →`（`±1%`），`Shift`（`±5%`） | 十字键 `← / →` 或左摇杆左右 | 精细音量面板打开时（按住方向键期间即使底层轮盘关闭也不会踢出弹窗，调整中不闪现提示条） |
| 确认并关闭面板 | `Enter` / `Esc` / 再按快捷键 | `A` / `B` / 再按快捷键 | 立即关闭；离开轮盘/切台且无操作 **`3s`** 后自动关闭（按住最多 `8s` 硬上限；暂停/失焦立即关闭） |
| 上一首 / 下一首 | **`J` / `L`** *(可自定义)* | **`X` / `B`** *(默认由 `Skip Buttons (Pad)` 预设控制：`X/B`、`LT/RT`、`UP/DN`、`Custom Action Binding` 或关闭；Actions 手柄栏默认未绑定，因 `PadChord` 仅支持数字按键)* | 打开电台轮盘且选中本电台、开启且未打开音量面板时 |
| 播放 / 暂停 | **`Ctrl+Alt+K`** *(可自定义，仅键盘)* | 忽略 | 窗口聚焦、未暂停且选中并开启本电台时（未开音量面板） |
| 步行耳机 / 便携收音机 | **`Ctrl+Shift+H` / `Ctrl+Shift+P`** *(可自定义，仅键盘)* | 忽略 | 窗口聚焦且未暂停时（非轮盘内可用）。与原版 `Spotify Radio` / `YTMusic Radio` 一致的**软件音频覆盖**（不会佩戴 3D 耳机模型或切换游戏电台索引） |

---

## 使用提示 & 致谢

- **`Reset Mod Defaults / 恢复默认设置`** 会将本模组自有设置恢复默认（音量 `75%`、语言 `Auto`、预设 `Auto (All MPRIS)`、手柄切歌预设 `X / B`）。快捷键绑定由 PengVIn 宿主共享文件 `<mods>/.pengvin/hotkeys.toml` 管理（ABI 未提供 `reset_binding` 接口），重置快捷键请在 PengVIn Hotkeys 界面操作或删除 `hotkeys.toml` 中的 `[actions."omni-radio:*"]` 段落。
- PengVIn 模组菜单中的选项与说明已改为中英双语（`English / 中文`）。受限于宿主 `ConfigApi` / `ActionsApi` 仅在启动时注册一次且游戏内叠加层字体（`Inter`）不含 CJK 字形，游戏内菜单中中文部分可能显示为 `?`，桌面启动器中可正常显示双语；游戏原生电台名称（`本地(...)` / `Local(...)`）使用游戏自带字体，支持实时切换。

- 请保持内置 **`Radio volume`** 和 **`Spotify Radio`** 关闭，避免原生电台双重增益或重复电台。由于本模组在电台注册表数量变化时会主动禁用，它与**任何添加电台的模组**存在冲突（如 Nubston Radio Manager、Non-Stop-Pop、Yumi Co. Radio、PengFM、Skyline、Kerosene、YTMusic Radio、Custom Radio、Plaza Radio）。
- 默认键位重叠：`F8`（可改绑）与 ViceDrive、Uno com Escada、FasterMP、Skyline、Webshooters、Friendzone、Menu Mouse、SE Speedometer 重叠；仅轮盘内生效的按键与 `J`（The Contractor、Brake Check）、`L`（Lightbar、Hair Control、Brake Check）、`LS` / `G`（Game DeVIce）重叠；`Ctrl+Shift+P` 与 Brian's Boatworks & Marina（保存装备）重叠。
- 游玩 Electron 类播放器（如 `folia-major`、`YAQMC`、`Quaver Music`）时，建议最小化到系统托盘以降低 UI 与 GPU 占用。
- 基于 PengVIn 内置 **Spotify Radio**（作者 Dot）与 **Radio volume** 改造，上游来源包括 **Alex Guale Muñoz** 与 **SardineCat**（`LARP-SpotifyRadio`，参见 PengVIn 的 `THIRD-PARTY.md`），遵循 [GPL-3.0-or-later](LICENSE) 许可证。
- 随包附带 `pengvin-mod` 的 [MIT 许可证](vendor-v1/pengvin-mod/LICENSE)（发布包内为 `LICENSE-pengvin-mod`）。
