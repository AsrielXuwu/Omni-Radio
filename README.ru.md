# Omni Radio (v0.4.4)

[![CI](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml)
[![Release](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/release.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · **Русский**

Универсальный нативный Linux-мод для **PengVIn** (**ABI 1.6+**, совместим с `0.3.2` Stable `1.8` и Unstable `1.9+`), который выводит любой настольный музыкальный плеер с поддержкой **MPRIS (D-Bus) + PipeWire** во внутриигровое колесо радио. Основан на встроенных в PengVIn модах **Spotify Radio** (автор Dot, GPL-3.0-or-later) и **Radio volume**.

> Встроена собственная реализация SHA-1 / SHA-256 без внешних зависимостей, а HTTPS-обложки запрашиваются через PengVIn ABI 1.6 `host.http` (`network = true`) — **прямые зависимости от `libcrypto` и `libcurl` полностью удалены**.
>
> Зеркало: [`git.gtahub.st/asrielxuwu/Omni-Radio`](https://git.gtahub.st/asrielxuwu/Omni-Radio) (автоматически синхронизируется с GitHub через GitHub Actions при отправке в `main` и публикации новых тегов `v*`).

---

## Быстрая установка

### Способ 1: Скрипт установки (рекомендуется)

Автоматически находит каталог `mods` PengVIn, проверяет контрольную сумму SHA-256 и системные библиотеки, а также сохраняет существующие настройки и уровень громкости:

```bash
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh
```

Полезные параметры:

```bash
# Указать свой каталог mods PengVIn
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --mods-dir /path/to/PengVIn/mods

# Установить конкретную версию
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --version v0.4.4

# Удалить мод (сохраняя конфигурацию и данные в .pengvin/)
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --uninstall
```

### Способ 2: Ручная загрузка

1. Скачайте `omni-radio-linux-x64.tar.gz` со страницы [GitHub Releases](https://github.com/AsrielXuwu/Omni-Radio/releases/latest) (или с [зеркала gtahub](https://git.gtahub.st/asrielxuwu/Omni-Radio/releases)).
2. Распакуйте в каталог `mods` PengVIn (обычно `~/.local/share/PengVIn/mods/`), чтобы структура выглядела так:
   ```text
   ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
   ~/.local/share/PengVIn/mods/omni-radio/mod.toml
   ~/.local/share/PengVIn/mods/omni-radio/icon.svg
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
   ```
3. В **PengVIn Launcher → Mods** включите **`Omni Radio`** и оставьте встроенные **`Radio volume`** и **`Spotify Radio`** выключенными.

### Способ 3: Сборка из исходников

Зависимости: `dbus`, `pipewire`, `pkg-config`, компилятор C++20 и Rust (зафиксирован на `1.100.1` в `rust-toolchain.toml`):

```bash
# Arch / CachyOS
sudo pacman -S --needed base-devel pkgconf dbus pipewire rust

# Ubuntu 24.04+ / Debian 13+
sudo apt install -y build-essential pkg-config libdbus-1-dev libpipewire-0.3-dev

# Тесты и сборка
cargo test --locked
cargo build --release --locked

# Установка
install -Dm755 target/release/libomni_radio.so ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
install -Dm644 mod.toml icon.svg README.md LICENSE ~/.local/share/PengVIn/mods/omni-radio/
install -Dm644 vendor-v1/pengvin-mod/LICENSE ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
```

---

## Совместимость с дистрибутивами Linux

Релизные сборки выполняются на `ubuntu-24.04` (PipeWire 1.0, glibc 2.39). Прямые динамические зависимости включают только `libdbus-1.so.3`, `libpipewire-0.3.so.0`, `libstdc++.so.6`, `libgcc_s.so.1`, `libm.so.6` и `libc.so.6`:

| Дистрибутив | Статус | Примечание |
| --- | --- | --- |
| Arch / CachyOS / EndeavourOS / Manjaro | ✅ Поддерживается | Пакет совместимости `openssl-3` не нужен (нет прямой зависимости от `libcrypto`) |
| Ubuntu 24.04 / 26.04 / 26.10 | ✅ Поддерживается | Работает из коробки |
| Debian 13+ | ✅ Поддерживается | Работает из коробки |
| Fedora 40+ / Bazzite / Nobara | ✅ Поддерживается | Работает из коробки |
| SteamOS 3.7+ | ✅ Поддерживается | Работает на совместимой версии glibc |
| Ubuntu 22.04 / Debian 12 | ⚠️ Сборка из исходников | glibc ниже 2.39 |

---

## Поддерживаемые плееры и пресеты

Переключайте пресет прямо в игре: **`Пауза → Настройки → PengVIn → Mods → Omni Radio → Player Preset`**. Название станции в колесе радио обновляется автоматически (`Station Label Language` по умолчанию **`Auto / 自动 (System)`** — определяет язык по `LC_ALL` → `LC_MESSAGES` → `LANGUAGE` → `LANG` и переключает `本地(...)` / `Local(...)`):

| `Player Preset` | Название в игре | Описание |
| --- | --- | --- |
| `Folia` | `本地(Folia)` | `chthollyphile/folia-major` (все встроенные источники: QQ Music, Apple Music, Kugou, Bodian, YouTube Music, Spotify, fnMusic, LX) |
| `YAQMC` | `本地(YAQMC)` | `YAQMC/YAQMC` сторонний клиент QQ Music (нативный MPRIS 2.2) |
| `Quaver Music` | `本地(Quaver Music)` | `Team-Quaver/quaver-music` |
| `Lilt` | `本地(Lilt)` | `Amamiya23/Lilt` |
| `Auto (Exclude Browsers)` | `本地(Auto No Web)` | Автоматически захватывает любой MPRIS-плеер, исключая браузеры (Chrome/Firefox/Edge и др.; музыкальные Electron-приложения сохраняются) |
| `Auto (All MPRIS)` *(по умолчанию)* | `本地(Auto ALL)` | Захватывает любой MPRIS-плеер, включая браузеры |
| `Custom (player.conf)` | `本地(Custom)` | Использует пользовательские правила из `player.conf` |

---

## Пользовательская настройка (`player.conf`)

При первом запуске шаблон создаётся по пути `<mods>/.pengvin/data/omni-radio/player.conf` (существующий файл не перезаписывается). После редактирования нажмите **`Reload Player Config`** в меню мода — маршрутизация перезагрузится без перезапуска игры:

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

- **Как узнать имя плеера:** выполните `playerctl -l` для списка MPRIS-сервисов. Если плеер не найден, откройте `<mods>/.pengvin/logs/omni-radio.log` — туда один раз записываются обнаруженные MPRIS-сервисы и потоки PipeWire того же PID.
- **`match_by_pid_only`:** если плеер сообщает общее имя в PipeWire (`Chromium`, `electron`, `ALSA plug-in`), установите `true` для безопасного сопоставления в пределах дерева PID / одной песочницы Flatpak.
- **`artwork_hosts`:** `file://` и популярные HTTPS-CDN (QQ, NetEase, Apple, Kugou, Kuwo, Spotify) уже встроены. Дополнительные домены можно указать через запятую или включить `allow_any_https_artwork = true` (`host.http` разрешает до 10 только HTTPS-редиректов; лимит 4 MiB и проверка PNG/JPEG/WEBP сохраняются).

---

## Основные возможности

- **Встроенный UI `Radio volume`:** нативная строка `VOLUME` и кривая громкости для транспорта и наушников (отдельный встроенный мод `Radio volume` не требуется). При выборе Omni Radio процент отображается рядом с уровнем громкости (например, `音量（中） (75%)`) и восстанавливается при переключении на другую станцию.
- **Синхронизация громкости по сущностям:** базовый уровень хранится отдельно для каждой сущности (`ped` / каждого транспортного средства), а переключение `Y` синхронизируется только при открытом колесе радио, выбранной станции и без паузы — **посадка в транспорт больше не сбрасывает громкость на 100%**.
- **Независимая точная громкость DSP (0%–100%):** применяется исключительно внутри DSP-конвейера мода, не затрагивая штатное радио и ползунок громкости плеера. Сохраняется в `<mods>/.pengvin/data/omni-radio/volume.txt` и синхронизируется с **`Omni Radio Volume (%)`**.
- **Метаданные и обложки:** поддержка UTF-8 (включая CJK), локальных файлов (`file:///tmp/...`, читаются напрямую без `libcurl`), кэша Spotify и HTTPS через PengVIn ABI 1.6 `host.http` (`network = true`). Обложка сохраняется при переключении на соседние станции, а координаты колеса перечитываются при отрисовке для минимизации мерцания.
- **Фоновое воспроизведение:** сохранена оригинальная логика паузы/воспроизведения из `Spotify Radio` (`backend/controller.h` не изменён).

---

## Управление

| Действие | Клавиатура | Геймпад | Когда активно |
| --- | --- | --- | --- |
| Переключить уровень Низк./Сред./Выс. | `G` | `Y` | Открыто колесо радио |
| Открыть / закрыть панель точной громкости | **`F8`** *(настраивается)* | **`LS`** *(настраивается)* | Открыто колесо радио и выбрана Omni Radio (не мешает обычному геймплею) |
| Регулировка громкости | `← / →` (`±1%`), `Shift` (`±5%`) | Крестовина `← / →` (левый стик не используется) | Панель открыта (управление транспортом не блокируется; без повторного тоста при настройке) |
| Подтвердить и закрыть панель | `Enter` / `Esc` / клавиша вызова | `A` / `B` / кнопка вызова | Мгновенно (удержание блокируется до отпускания) или автоматически через **`3s`** без регулировки громкости (при паузе/потере фокуса — сразу) |
| Предыдущий / следующий трек | **`J` / `L`** *(настраивается)* | **`X` / `B`** *(по умолчанию задаётся пресетом `Skip Buttons (Pad)`: `X/B`, `LT/RT`, `UP/DN`, `Custom Action Binding` или выкл.; в Actions колонка геймпада пуста по умолчанию, т.к. `PadChord` поддерживает только цифровые кнопки)* | Открыто колесо, выбрана Omni Radio, питание включено, панель закрыта |
| Воспроизведение / Пауза | **`Ctrl+Alt+K`** *(настраивается, только клавиатура)* | Игнорируется | Окно в фокусе, без паузы, выбрана и включена Omni Radio (панель закрыта) |
| Наушники / портативное радио пешком | **`Ctrl+Shift+H` / `Ctrl+Shift+P`** *(настраивается, только клавиатура)* | Игнорируется | Окно в фокусе и без паузы (вне колеса). **Программное перенаправление звука** как в `Spotify Radio` / `YTMusic Radio` (не надевает 3D-наушники и не меняет индекс станции) |

---

## Примечания и благодарности

- **`Reset Mod Defaults`** сбрасывает настройки мода (громкость `75%`, язык `Auto`, пресет `Auto (All MPRIS)`, пресет переключения треков `X / B`). Привязки клавиш принадлежат общему файлу PengVIn `<mods>/.pengvin/hotkeys.toml` (ABI не содержит `reset_binding`); сбрасывайте их в интерфейсе Hotkeys или удалив `[actions."omni-radio:*"]`.
- Подписи и описания в меню PengVIn двуязычные (`English / 中文`). Из-за ограничений ABI (текст регистрируется один раз при старте) и шрифта `Inter` в игровом оверлее (без CJK) китайская часть во внутриигровом меню может отображаться как `?`, тогда как в лаунчере текст отображается полностью; название станции в игре (`本地(...)` / `Local(...)`) переключается на лету.

- Держите встроенные **`Radio volume`** и **`Spotify Radio`** выключенными во избежание двойного усиления или дублирующихся станций. Поскольку Omni Radio отключается при изменении количества зарегистрированных станций, он конфликтует с любым модом, добавляющим радиостанции (например, Nubston Radio Manager, Non-Stop-Pop, Yumi Co. Radio, PengFM, Skyline, Kerosene, YTMusic Radio, Custom Radio и Plaza Radio).
- Пересечения клавиш по умолчанию: `F8` (переназначаемая) пересекается с ViceDrive, Uno com Escada, FasterMP, Skyline, Webshooters, Friendzone, Menu Mouse и SE Speedometer; при открытом колесе — `J` (The Contractor, Brake Check), `L` (Lightbar, Hair Control, Brake Check) и `LS` / `G` (Game DeVIce); `Ctrl+Shift+P` пересекается с Brian's Boatworks & Marina (сохранение снаряжения).
- Electron-плееры (`folia-major`, `YAQMC`, `Quaver Music`) рекомендуется сворачивать в системный трей для снижения нагрузки на CPU/GPU.
- Основано на встроенных в PengVIn **Spotify Radio** (автор Dot) и **Radio volume**, с указанием авторов **Alex Guale Muñoz** и **SardineCat** (`LARP-SpotifyRadio`, согласно `THIRD-PARTY.md` PengVIn). Лицензия [GPL-3.0-or-later](LICENSE); `pengvin-mod` поставляется под [лицензией MIT](vendor-v1/pengvin-mod/LICENSE) (`LICENSE-pengvin-mod` в архиве релиза).
