# Omni Radio (v0.4.4)

[![CI](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml)
[![Release](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/release.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

[English](README.md) · [简体中文](README.zh-CN.md) · **日本語** · [Español](README.es.md) · [Русский](README.ru.md)

**MPRIS (D-Bus) + PipeWire** に対応した任意のデスクトップ音楽プレーヤーをゲーム内ラジオホイールに統合する、Linux ネイティブ **PengVIn** 用 **ABI 1.6+**（`0.3.2` Stable `1.8` / Unstable `1.9+` 対応）汎用ラジオ Mod です。PengVIn 同梱の **Spotify Radio**（Dot 作、GPL-3.0-or-later）と **Radio volume** をベースに統合・拡張しています。

> 外部依存のない SHA-1 / SHA-256 実装を内蔵し、HTTPS アートワークは PengVIn ABI 1.6 `host.http`（`network = true`）経由で取得するため、**`libcrypto` や `libcurl` への直接依存を排除**しています。
>
> ミラー: [`git.gtahub.st/asrielxuwu/Omni-Radio`](https://git.gtahub.st/asrielxuwu/Omni-Radio)（GitHub の `main` ブランチおよび新しい `v*` タグの Release が GitHub Actions で自動同期されます）。

---

## クイックインストール

### 方法 1: ワンライナーインストーラー（推奨）

PengVIn の `mods` ディレクトリを自動検出し、SHA-256 の検証と必要なランタイムライブラリの確認を行い、既存の設定や音量データを保持したままインストールします。

```bash
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh
```

主なオプション:

```bash
# PengVIn の mods ディレクトリを明示指定
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --mods-dir /path/to/PengVIn/mods

# バージョン指定インストール
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --version v0.4.4

# アンインストール（.pengvin/ 内の設定・音量データは保持）
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --uninstall
```

### 方法 2: 手動ダウンロード

1. [GitHub Releases](https://github.com/AsrielXuwu/Omni-Radio/releases/latest)（または [gtahub ミラー](https://git.gtahub.st/asrielxuwu/Omni-Radio/releases)）から `omni-radio-linux-x64.tar.gz` をダウンロードします。
2. PengVIn の `mods` ディレクトリ（通常 `~/.local/share/PengVIn/mods/`）に次の構成で展開します:
   ```text
   ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
   ~/.local/share/PengVIn/mods/omni-radio/mod.toml
   ~/.local/share/PengVIn/mods/omni-radio/icon.svg
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
   ```
3. **PengVIn ランチャー → Mods** で **`Omni Radio`** を有効化し、同梱の **`Radio volume`** と **`Spotify Radio`** は無効のままにしてください。

### 方法 3: ソースからビルド

必要な依存関係: `dbus`, `pipewire`, `pkg-config`, C++20 コンパイラ, Rust（`rust-toolchain.toml` で `1.100.1` に固定）:

```bash
# Arch / CachyOS
sudo pacman -S --needed base-devel pkgconf dbus pipewire rust

# Ubuntu 24.04+ / Debian 13+
sudo apt install -y build-essential pkg-config libdbus-1-dev libpipewire-0.3-dev

# テスト & ビルド
cargo test --locked
cargo build --release --locked

# インストール
install -Dm755 target/release/libomni_radio.so ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
install -Dm644 mod.toml icon.svg README.md LICENSE ~/.local/share/PengVIn/mods/omni-radio/
install -Dm644 vendor-v1/pengvin-mod/LICENSE ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
```

---

## Linux ディストリビューション互換性

リリースバイナリは `ubuntu-24.04`（PipeWire 1.0, glibc 2.39）でビルドされており、直接依存ライブラリは `libdbus-1.so.3`、`libpipewire-0.3.so.0`、`libstdc++.so.6`、`libgcc_s.so.1`、`libm.so.6`、`libc.so.6` のみです。

| ディストリビューション | 状態 | 備考 |
| --- | --- | --- |
| Arch / CachyOS / EndeavourOS / Manjaro | ✅ 対応 | `openssl-3` 互換パッケージ不要（`libcrypto` 直接依存なし） |
| Ubuntu 24.04 / 26.04 / 26.10 | ✅ 対応 | そのまま動作 |
| Debian 13+ | ✅ 対応 | そのまま動作 |
| Fedora 40+ / Bazzite / Nobara | ✅ 対応 | そのまま動作 |
| SteamOS 3.7+ | ✅ 対応 | 対応する glibc 環境で動作 |
| Ubuntu 22.04 / Debian 12 | ⚠️ ソースビルド推奨 | glibc が 2.39 未満 |

---

## 対応プレーヤーとプリセット

**`Pause → Settings → PengVIn → Mods → Omni Radio → Player Preset`** からリアルタイムに切り替え可能で、ラジオホイール上のステーション名も動的に更新されます（`Station Label Language` はデフォルト **`Auto / 自动 (System)`** で `LC_ALL` → `LC_MESSAGES` → `LANGUAGE` → `LANG` に従い `本地(...)` / `Local(...)` を切替）。

| `Player Preset` | ゲーム内局名 | 説明 |
| --- | --- | --- |
| `Folia` | `本地(Folia)` | `chthollyphile/folia-major`（内蔵ソースすべて対応: QQ Music、Apple Music、Kugou、Bodian、YouTube Music、Spotify、fnMusic、LX） |
| `YAQMC` | `本地(YAQMC)` | `YAQMC/YAQMC` サードパーティ製 QQ Music クライアント（ネイティブ MPRIS 2.2） |
| `Quaver Music` | `本地(Quaver Music)` | `Team-Quaver/quaver-music` |
| `Lilt` | `本地(Lilt)` | `Amamiya23/Lilt` |
| `Auto (Exclude Browsers)` | `本地(Auto No Web)` | ブラウザ（Chrome/Firefox/Edge など）を除外して任意の MPRIS プレーヤーを自動検出（音楽アプリとして識別される Electron アプリは対象） |
| `Auto (All MPRIS)` *(デフォルト)* | `本地(Auto ALL)` | ブラウザを含め、任意の MPRIS プレーヤーを自動検出 |
| `Custom (player.conf)` | `本地(Custom)` | `player.conf` のカスタムルールを使用 |

---

## カスタムプレーヤー設定（`player.conf`）

初回起動時に `<mods>/.pengvin/data/omni-radio/player.conf` にテンプレートが自動生成されます（既存ファイルは上書きしません）。編集後は再起動不要で、Mod 設定の **`Reload Player Config`** からホットリロードできます。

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

- **サービス名の確認:** `playerctl -l` で MPRIS サービス名を確認できます。未検出時は `<mods>/.pengvin/logs/omni-radio.log` に検出済み MPRIS 一覧と同一 PID の PipeWire ストリームが 1 回出力されます。
- **`match_by_pid_only`:** プレーヤーが `Chromium` / `electron` / `ALSA plug-in` のような汎用的な PipeWire 名を使う場合、`true` にすると PID ツリー / 同一 Flatpak サンドボックス境界内で安全に紐付けます。
- **`artwork_hosts`:** `file://` と主要な HTTPS CDN（QQ / NetEase / Apple / Kugou / Kuwo / Spotify）は標準対応。追加ドメインはカンマ区切りで指定でき、`allow_any_https_artwork = true` も可能です（`host.http` は HTTPS のみ最大 10 回リダイレクト可。4 MiB 上限・PNG/JPEG/WEBP 検証は維持）。

---

## 主な機能

- **`Radio volume` ホイール UI を統合:** 車両・ヘッドホン双方でネイティブの `VOLUME` 行と音量カーブを内蔵（同梱の `Radio volume` Mod を有効にする必要はありません）。選択時は音量段階の直後にパーセンテージを表示（例: `音量（中） (75%)`）し、他局に切り替えると元に戻ります。
- **エンティティ単位の音量同期:** `ped` / 各車両ごとにネイティブ音量のベースラインを分離し、ラジオホイール表示中・自局選択中・非ポーズ時のみ `Y` 切替を同期します。**乗車・乗り換え時に音量が 100% にリセットされる問題を防ぎます。**
- **独立した細かい DSP 音量（0%–100%）:** Mod 内の DSP ゲインのみに適用され、ゲーム内他局やデスクトッププレーヤー本体の音量スライダーには影響しません。`<mods>/.pengvin/data/omni-radio/volume.txt` に保存され、**`Omni Radio Volume (%)`** スライダーと連動します。
- **曲情報 & アートワーク:** UTF-8（日中韓含む）の曲名・アーティスト名、ローカル一時画像（`file:///tmp/...` を `libcurl` なしで直接読込）、Spotify キャッシュ検索、および PengVIn ABI 1.6 `host.http`（`network = true`）経由の HTTPS アートワークに対応。隣接局を切り替えてもカバーアートを保持し、描画時にホイール座標を再取得してチラつきや遅延を軽減します。
- **バックグラウンド再生:** オリジナルの `Spotify Radio` の再生/一時停止連携ロジック（`backend/controller.h` 無改変）を維持しています。

---

## 操作方法

| 操作 | キーボード | コントローラー | 有効条件 |
| --- | --- | --- | --- |
| ネイティブ 低/中/高 段階切替 | `G` | `Y` | ラジオホイール表示中 |
| 細かい音量ポップアップ表示 / 非表示 | **`F8`** *(変更可)* | **`LS`** *(変更可)* | ラジオホイール表示中かつ自局選択時（通常プレイ操作を奪いません） |
| 音量調整 | `← / →`（`±1%`）、`Shift`（`±5%`） | 十字キー `← / →`（左スティックは未使用） | 音量ポップアップ表示中（ステアリング等の操作に影響せず、調整中のトースト重複なし） |
| 確定して閉じる | `Enter` / `Esc` / トグルキー | `A` / `B` / トグルボタン | 即時終了（押しっぱなしは離すまで抑止）、または音量操作なしで **`3s`** 経過すると自動終了（ポーズ/フォーカス喪失は即時） |
| 前の曲 / 次の曲 | **`J` / `L`** *(変更可)* | **`X` / `B`** *(デフォルトは `Skip Buttons (Pad)` プリセットで管理: `X/B`、`LT/RT`、`UP/DN`、`Custom Action Binding`、無効。`PadChord` 非対応のため Actions のパッド欄は初期値未設定)* | ホイール表示中・自局選択中・電源 ON・ポップアップ非表示時 |
| 再生 / 一時停止 | **`Ctrl+Alt+K`** *(変更可・キーボード専用)* | 無視 | フォーカス中・非ポーズ・自局選択かつ電源 ON 時（ポップアップ非表示） |
| 徒歩時ヘッドホン / ポータブルラジオ | **`Ctrl+Shift+H` / `Ctrl+Shift+P`** *(変更可・キーボード専用)* | 無視 | フォーカス中かつ非ポーズ時（ホイール外でも動作）。オリジナルの `Spotify Radio` / `YTMusic Radio` と同じ**ソフト音声上書き**（3D ヘッドホン装着やゲーム内局切替は行いません） |

---

## 注意事項・クレジット

- **`Reset Mod Defaults`** は Mod 側の設定（音量 `75%`・言語 `Auto`・プリセット `Auto (All MPRIS)`・パッド切替 `X / B`）を初期化します。Action キー割り当ては PengVIn 共有の `<mods>/.pengvin/hotkeys.toml` 管理のため（ABI にリセット API なし）、PengVIn の Hotkeys UI または `hotkeys.toml` の `[actions."omni-radio:*"]` 削除で戻してください。
- PengVIn 設定メニューのラベル・説明はバイリンガル（`English / 中文`）です。ホスト ABI の制約によりメニュー文言の動的切替は不可で、ゲーム内オーバーレイの `Inter` フォントは CJK 非対応のためゲーム内メニューでは中国語部分が `?` になる場合があります（デスクトップランチャーでは正常表示）。ゲーム内ラジオ局名（`本地(...)` / `Local(...)`）はリアルタイム切替に対応します。

- ゲインの二重適用や局の重複を防ぐため、同梱の **`Radio volume`** と **`Spotify Radio`** は無効のままにしてください。他の Mod がラジオ局を追加すると安全のため自動無効化されるため、ラジオ局を追加するすべての Mod（Nubston Radio Manager、Non-Stop-Pop、Yumi Co. Radio、PengFM、Skyline、Kerosene、YTMusic Radio、Custom Radio、Plaza Radio など）と競合します。
- デフォルトのキー重複: `F8`（変更可）は ViceDrive、Uno com Escada、FasterMP、Skyline、Webshooters、Friendzone、Menu Mouse、SE Speedometer と重複し、ホイール表示中は `J`（The Contractor、Brake Check）、`L`（Lightbar、Hair Control、Brake Check）、`LS` / `G`（Game DeVIce）と重複します。`Ctrl+Shift+P` は Brian's Boatworks & Marina（装備保存）と重複します。
- Electron ベースのプレーヤー（`folia-major`、`YAQMC`、`Quaver Music`）は、プレイ中にシステムトレイへ最小化すると CPU/GPU 負荷を抑えられます。
- PengVIn 同梱の **Spotify Radio**（Dot 作）および **Radio volume** をベースに、**Alex Guale Muñoz** と **SardineCat**（`LARP-SpotifyRadio`、PengVIn `THIRD-PARTY.md` より）の上流クレジットを含みます。ライセンスは [GPL-3.0-or-later](LICENSE)、同梱の `pengvin-mod` は [MIT ライセンス](vendor-v1/pengvin-mod/LICENSE)（リリースアーカイブでは `LICENSE-pengvin-mod`）です。
