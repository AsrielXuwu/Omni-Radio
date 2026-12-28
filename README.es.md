# Omni Radio (v0.4.3)

[![CI](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/ci.yml)
[![Release](https://github.com/AsrielXuwu/Omni-Radio/actions/workflows/release.yml/badge.svg)](https://github.com/AsrielXuwu/Omni-Radio/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · **Español** · [Русский](README.ru.md)

Un mod nativo de Linux para **PengVIn** (**ABI 1.6+**, compatible con `0.3.2` Stable `1.8` y Unstable `1.9+`) que enruta cualquier reproductor de música de escritorio compatible con **MPRIS (D-Bus) + PipeWire** hacia la rueda de radio dentro del juego. Adaptado de los mods integrados de PengVIn **Spotify Radio** (por Dot, GPL-3.0-or-later) y **Radio volume**.

> Incluye una implementación integrada y sin dependencias de SHA-1 / SHA-256 y usa `host.http` de PengVIn ABI 1.6 (`network = true`) para carátulas HTTPS, **sin dependencias directas de `libcrypto` ni `libcurl`**.
>
> Espejo: [`git.gtahub.st/asrielxuwu/Omni-Radio`](https://git.gtahub.st/asrielxuwu/Omni-Radio) (sincronizado automáticamente desde GitHub mediante GitHub Actions al subir a `main` o crear nuevas etiquetas `v*`).

---

## Instalación rápida

### Opción 1: Instalador en una línea (Recomendado)

Detecta automáticamente tu carpeta `mods` de PengVIn, verifica la suma SHA-256, comprueba las librerías necesarias y conserva tu configuración y volumen guardados:

```bash
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh
```

Opciones útiles:

```bash
# Especificar una carpeta mods personalizada de PengVIn
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --mods-dir /path/to/PengVIn/mods

# Instalar una versión específica
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --version v0.4.3

# Desinstalar (conserva los datos de configuración y volumen en .pengvin/)
curl -fsSL https://github.com/AsrielXuwu/Omni-Radio/releases/latest/download/install.sh | sh -s -- --uninstall
```

### Opción 2: Descarga manual

1. Descarga `omni-radio-linux-x64.tar.gz` desde [GitHub Releases](https://github.com/AsrielXuwu/Omni-Radio/releases/latest) (o desde el [espejo en gtahub](https://git.gtahub.st/asrielxuwu/Omni-Radio/releases)).
2. Extráelo en la carpeta `mods` de PengVIn (normalmente `~/.local/share/PengVIn/mods/`) con esta estructura:
   ```text
   ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
   ~/.local/share/PengVIn/mods/omni-radio/mod.toml
   ~/.local/share/PengVIn/mods/omni-radio/icon.svg
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE
   ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
   ```
3. Abre **PengVIn Launcher → Mods**, activa **`Omni Radio`** y mantén desactivados los mods integrados **`Radio volume`** y **`Spotify Radio`**.

### Opción 3: Compilar desde el código fuente

Dependencias: `dbus`, `pipewire`, `pkg-config`, compilador C++20 y Rust (fijado en `1.100.1` en `rust-toolchain.toml`):

```bash
# Arch / CachyOS
sudo pacman -S --needed base-devel pkgconf dbus pipewire rust

# Ubuntu 24.04+ / Debian 13+
sudo apt install -y build-essential pkg-config libdbus-1-dev libpipewire-0.3-dev

# Probar y compilar
cargo test --locked
cargo build --release --locked

# Instalar
install -Dm755 target/release/libomni_radio.so ~/.local/share/PengVIn/mods/omni-radio/libomni_radio.so
install -Dm644 mod.toml icon.svg README.md LICENSE ~/.local/share/PengVIn/mods/omni-radio/
install -Dm644 vendor-v1/pengvin-mod/LICENSE ~/.local/share/PengVIn/mods/omni-radio/LICENSE-pengvin-mod
```

---

## Compatibilidad con distribuciones Linux

Los binarios publicados se compilan en `ubuntu-24.04` (PipeWire 1.0, glibc 2.39). Las dependencias dinámicas directas se limitan a `libdbus-1.so.3`, `libpipewire-0.3.so.0`, `libstdc++.so.6`, `libgcc_s.so.1`, `libm.so.6` y `libc.so.6`:

| Distribución | Estado | Notas |
| --- | --- | --- |
| Arch / CachyOS / EndeavourOS / Manjaro | ✅ Compatible | No requiere `openssl-3` (sin dependencia directa de `libcrypto`) |
| Ubuntu 24.04 / 26.04 / 26.10 | ✅ Compatible | Funciona directamente |
| Debian 13+ | ✅ Compatible | Funciona directamente |
| Fedora 40+ / Bazzite / Nobara | ✅ Compatible | Funciona directamente |
| SteamOS 3.7+ | ✅ Compatible | Compatible con glibc 2.39+ |
| Ubuntu 22.04 / Debian 12 | ⚠️ Compilar desde fuente | glibc anterior a 2.39 |

---

## Reproductores compatibles y preajustes

Cambia de preajuste en vivo desde **`Pausa → Ajustes → PengVIn → Mods → Omni Radio → Player Preset`**. El nombre de la emisora en la rueda de radio se actualiza dinámicamente (`Station Label Language` usa **`Auto / 自动 (System)`** por defecto según `LC_ALL` → `LC_MESSAGES` → `LANGUAGE` → `LANG` para alternar `本地(...)` / `Local(...)`):

| `Player Preset` | Etiqueta en juego | Descripción |
| --- | --- | --- |
| `Folia` | `本地(Folia)` | `chthollyphile/folia-major` (todas las fuentes integradas: QQ Music, Apple Music, Kugou, Bodian, YouTube Music, Spotify, fnMusic, LX) |
| `YAQMC` | `本地(YAQMC)` | `YAQMC/YAQMC` cliente de terceros para QQ Music (MPRIS 2.2 nativo) |
| `Quaver Music` | `本地(Quaver Music)` | `Team-Quaver/quaver-music` |
| `Lilt` | `本地(Lilt)` | `Amamiya23/Lilt` |
| `Auto (Exclude Browsers)` | `本地(Auto No Web)` | Detecta cualquier reproductor MPRIS excluyendo navegadores (Chrome/Firefox/Edge, etc.; conserva apps de música en Electron) |
| `Auto (All MPRIS)` *(predeterminado)* | `本地(Auto ALL)` | Detecta cualquier reproductor MPRIS, incluidos navegadores |
| `Custom (player.conf)` | `本地(Custom)` | Carga reglas personalizadas desde `player.conf` |

---

## Configuración personalizada (`player.conf`)

En el primer inicio se crea una plantilla en `<mods>/.pengvin/data/omni-radio/player.conf` (no se sobrescribe si ya existe). Tras editarla, pulsa **`Reload Player Config`** en los ajustes del mod para recargar en caliente sin reiniciar:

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

- **Encontrar nombres:** ejecuta `playerctl -l` para ver los servicios MPRIS. Si no hay coincidencia, revisa `<mods>/.pengvin/logs/omni-radio.log`, donde se registran los servicios MPRIS detectados y los flujos de PipeWire del mismo PID.
- **`match_by_pid_only`:** si un reproductor reporta un nombre genérico en PipeWire (`Chromium`, `electron`, `ALSA plug-in`), ponlo en `true` para coincidir de forma segura dentro del mismo árbol de PID / sandbox Flatpak.
- **`artwork_hosts`:** `file://` y los CDN HTTPS habituales (QQ, NetEase, Apple, Kugou, Kuwo, Spotify) ya están incluidos. Añade dominios separados por comas o activa `allow_any_https_artwork = true` (`host.http` permite hasta 10 redirecciones solo HTTPS; se mantienen el límite de 4 MiB y la validación PNG/JPEG/WEBP).

---

## Características principales

- **UI integrada de `Radio volume`:** incluye la fila nativa `VOLUME` y la curva de volumen tanto en vehículos como con auriculares (no necesitas activar el mod integrado `Radio volume`). Al sintonizar Omni Radio muestra el porcentaje junto al nivel nativo (p. ej. `音量（中） (75%)`) y lo restaura al cambiar de emisora.
- **Sincronización por entidad:** mantiene una línea base independiente por entidad (`ped` / cada vehículo) y solo sincroniza cambios de nivel (`Y`) con la rueda abierta, Omni Radio seleccionado y sin pausa — **entrar o cambiar de vehículo ya no sube el volumen al 100%**.
- **Volumen fino DSP independiente (0%–100%):** afecta únicamente a Omni Radio sin tocar las emisoras nativas ni el control de volumen del reproductor. Se guarda en `<mods>/.pengvin/data/omni-radio/volume.txt` y se sincroniza con **`Omni Radio Volume (%)`**.
- **Metadatos y carátulas:** soporta UTF-8 (incluido CJK), portadas locales (`file:///tmp/...` leídas directamente sin `libcurl`), caché local de Spotify y HTTPS mediante `host.http` de PengVIn ABI 1.6 (`network = true`). Conserva la carátula al navegar por emisoras adyacentes y relee las coordenadas al dibujar para reducir parpadeos.
- **Reproducción en segundo plano:** conserva la coordinación original de reproducción/pausa de `Spotify Radio` (`backend/controller.h` sin modificar).

---

## Controles

| Acción | Teclado | Mando | Cuándo está activo |
| --- | --- | --- | --- |
| Cambiar nivel nativo Bajo/Medio/Alto | `G` | `Y` | Con la rueda de radio abierta |
| Abrir / cerrar panel de volumen fino | **`F8`** *(configurable)* | **`LS`** *(configurable)* | Con la rueda abierta y Omni Radio seleccionado (no bloquea botones durante el juego normal) |
| Ajustar volumen fino | `← / →` (`±1%`), `Shift` (`±5%`) | Cruceta `← / →` o stick izquierdo | Panel abierto (mantener pulsado conserva el panel aunque se cierre la rueda; sin aviso duplicado al ajustar) |
| Confirmar y cerrar panel | `Enter` / `Esc` / tecla asignada | `A` / `B` / botón asignado | Cierre inmediato o automático tras **`3s`** fuera de la rueda/emisora sin ajustar (límite máximo `8s`; pausa/pérdida de foco inmediato) |
| Pista anterior / siguiente | **`J` / `L`** *(configurable)* | **`X` / `B`** *(predeterminado en `Skip Buttons (Pad)`: `X/B`, `LT/RT`, `UP/DN`, `Custom Action Binding` o desactivado; la columna de mando en Actions aparece sin asignar por defecto porque `PadChord` es solo digital)* | Con la rueda abierta, Omni Radio seleccionado, encendido y panel cerrado |
| Reproducir / Pausar | **`Ctrl+Alt+K`** *(configurable, solo teclado)* | Ignorado | Ventana enfocada, sin pausa, Omni Radio seleccionado y encendido (panel cerrado) |
| Auriculares / Radio portátil a pie | **`Ctrl+Shift+H` / `Ctrl+Shift+P`** *(configurable, solo teclado)* | Ignorado | Ventana enfocada y sin pausa (fuera de la rueda). **Anulación de audio por software** igual que `Spotify Radio` / `YTMusic Radio` (no equipa auriculares 3D ni cambia el índice de emisora) |

---

## Notas y créditos

- **`Reset Mod Defaults`** restaura los ajustes propios del mod (volumen `75%`, idioma `Auto`, preajuste `Auto (All MPRIS)`, salto con mando `X / B`). Los atajos pertenecen a `<mods>/.pengvin/hotkeys.toml` de PengVIn (el ABI no incluye `reset_binding`); restablécelos en la pestaña Hotkeys o borrando `[actions."omni-radio:*"]`.
- Las etiquetas y descripciones del menú de PengVIn son bilingües (`English / 中文`). Por límites del ABI y la fuente `Inter` integrada en el menú del juego (sin glifos CJK), la parte china puede mostrarse como `?` dentro del juego mientras el lanzador la muestra correctamente; el nombre de la emisora en el juego (`本地(...)` / `Local(...)`) cambia en vivo.

- Mantén desactivados **`Radio volume`** y **`Spotify Radio`** para evitar doble ganancia o emisoras duplicadas. Como Omni Radio se desactiva si cambia el número de emisoras registradas, es incompatible con cualquier mod que añada emisoras (p. ej. Nubston Radio Manager, Non-Stop-Pop, Yumi Co. Radio, PengFM, Skyline, Kerosene, YTMusic Radio, Custom Radio y Plaza Radio).
- Solapamientos de teclas por defecto: `F8` (reasignable) coincide con ViceDrive, Uno com Escada, FasterMP, Skyline, Webshooters, Friendzone, Menu Mouse y SE Speedometer; con la rueda abierta coinciden `J` (The Contractor, Brake Check), `L` (Lightbar, Hair Control, Brake Check) y `LS` / `G` (Game DeVIce); `Ctrl+Shift+P` coincide con Brian's Boatworks & Marina (guardar equipo).
- Con reproductores basados en Electron (`folia-major`, `YAQMC`, `Quaver Music`), minimizar la ventana a la bandeja reduce el uso de CPU y GPU.
- Adaptado de **Spotify Radio** (por Dot) y **Radio volume** de PengVIn, con crédito a **Alex Guale Muñoz** y **SardineCat** (`LARP-SpotifyRadio`, según `THIRD-PARTY.md` de PengVIn). Licencia [GPL-3.0-or-later](LICENSE); `pengvin-mod` se incluye bajo [licencia MIT](vendor-v1/pengvin-mod/LICENSE) (`LICENSE-pengvin-mod` en el archivo publicado).
