#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Installer for Omni Radio (PengVIn native Linux mod).
set -eu

REPO="AsrielXuwu/Omni-Radio"
ARCHIVE="omni-radio-linux-x64.tar.gz"
VERSION="latest"
MODS_DIR="${PENGVIN_MODS_DIR:-}"
UNINSTALL=0

usage() {
    cat <<EOF
Omni Radio installer for PengVIn (Linux x86_64)

Usage:
  install.sh [options]

Options:
  --mods-dir <path>   Explicit PengVIn mods directory
  --version <tag>     Release tag to install (e.g. v0.3.0; default: latest)
  --uninstall         Remove omni-radio mod files (preserves user config/data)
  -h, --help          Show this help
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --mods-dir)
            [ "$#" -ge 2 ] || { echo "Error: --mods-dir requires a path" >&2; exit 1; }
            MODS_DIR="$2"
            shift 2
            ;;
        --version)
            [ "$#" -ge 2 ] || { echo "Error: --version requires a tag" >&2; exit 1; }
            VERSION="$2"
            shift 2
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Error: unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

detect_mods_dir() {
    if [ -n "$MODS_DIR" ]; then
        printf '%s\n' "$MODS_DIR"
        return 0
    fi
    # Match PengVIn's crates/pengvin-core/src/paths.rs: ignore relative XDG_DATA_HOME.
    case "${XDG_DATA_HOME:-}" in
        /*) xdg_data="$XDG_DATA_HOME" ;;
        *)  xdg_data="$HOME/.local/share" ;;
    esac
    for candidate in \
        "$xdg_data/PengVIn/mods" \
        "$HOME/.local/share/PengVIn/mods" \
        "$HOME/.var/app/io.github.pengvin.PengVIn/data/PengVIn/mods"
    do
        if [ -d "$candidate" ]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    # Fresh PengVIn install where mods/ has not been created yet.
    for base in \
        "$xdg_data/PengVIn" \
        "$HOME/.local/share/PengVIn" \
        "$HOME/.var/app/io.github.pengvin.PengVIn/data/PengVIn"
    do
        if [ -d "$base" ]; then
            printf '%s\n' "$base/mods"
            return 0
        fi
    done
    return 1
}

check_runtime_libs() {
    if ! command -v ldconfig >/dev/null 2>&1; then
        return 0
    fi
    cache="$(ldconfig -p 2>/dev/null || true)"
    [ -n "$cache" ] || return 0
    missing=""
    for soname in libdbus-1.so.3 libpipewire-0.3.so.0 libcurl.so.4; do
        if ! printf '%s\n' "$cache" | grep -qF "$soname"; then
            missing="$missing $soname"
        fi
    done
    if [ -n "$missing" ]; then
        echo "[warn] Missing runtime libraries:$missing"
        echo "       Arch/CachyOS:  sudo pacman -S dbus pipewire curl"
        echo "       Ubuntu/Debian: sudo apt install libdbus-1-3 libpipewire-0.3-0 libcurl4"
        echo "       Fedora:        sudo dnf install dbus-libs pipewire-libs libcurl"
    fi
}

MODS_DIR="$(detect_mods_dir || true)"
if [ -z "$MODS_DIR" ]; then
    echo "Error: could not auto-detect PengVIn mods directory." >&2
    echo "Pass --mods-dir <path> or set PENGVIN_MODS_DIR=<path>." >&2
    exit 1
fi

if [ "$UNINSTALL" -eq 1 ]; then
    target="$MODS_DIR/omni-radio"
    if [ -d "$target" ]; then
        rm -rf "$target"
        echo "[ok] Removed $target"
    else
        echo "[info] $target not found; nothing to remove."
    fi
    echo "[info] User config/data under $MODS_DIR/.pengvin/ was preserved."
    exit 0
fi

arch="$(uname -m)"
if [ "$arch" != "x86_64" ]; then
    echo "Error: unsupported architecture '$arch' (only x86_64 is currently packaged)." >&2
    exit 1
fi

for cmd in curl tar sha256sum; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "Error: required command '$cmd' not found." >&2
        exit 1
    fi
done

if [ "$VERSION" = "latest" ]; then
    BASE_URL="https://github.com/$REPO/releases/latest/download"
else
    BASE_URL="https://github.com/$REPO/releases/download/$VERSION"
fi

echo "[info] PengVIn mods directory: $MODS_DIR"
echo "[info] Downloading $ARCHIVE ($VERSION)..."

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT INT TERM

curl -fsSL --retry 3 "$BASE_URL/$ARCHIVE" -o "$TMP_DIR/$ARCHIVE"
curl -fsSL --retry 3 "$BASE_URL/SHA256SUMS" -o "$TMP_DIR/SHA256SUMS"

echo "[info] Verifying SHA-256 checksum..."
(
    cd "$TMP_DIR"
    grep "  $ARCHIVE$" SHA256SUMS | sha256sum -c -
)

echo "[info] Extracting to $MODS_DIR/omni-radio..."
mkdir -p "$TMP_DIR/extract"
tar -C "$TMP_DIR/extract" -xzf "$TMP_DIR/$ARCHIVE"

if [ ! -f "$TMP_DIR/extract/omni-radio/libomni_radio.so" ]; then
    echo "Error: archive does not contain omni-radio/libomni_radio.so" >&2
    exit 1
fi

# Atomic replacement of the mod directory; user config/data under .pengvin/ is untouched.
mkdir -p "$MODS_DIR"
STAGING="$MODS_DIR/.omni-radio.staging.$$"
BACKUP="$MODS_DIR/.omni-radio.backup.$$"
rm -rf "$STAGING" "$BACKUP"
mv "$TMP_DIR/extract/omni-radio" "$STAGING"
if [ -d "$MODS_DIR/omni-radio" ]; then
    mv "$MODS_DIR/omni-radio" "$BACKUP"
fi
mv "$STAGING" "$MODS_DIR/omni-radio"
rm -rf "$BACKUP"

check_runtime_libs

echo "[ok] Omni Radio installed to $MODS_DIR/omni-radio"

if [ -d "$MODS_DIR/folia-radio" ]; then
    echo "[warn] Legacy '$MODS_DIR/folia-radio' detected; please remove or disable it to avoid duplicate stations."
fi

STATE_FILE="$MODS_DIR/.pengvin/state.toml"
if [ -f "$STATE_FILE" ]; then
    if ! grep -q '^omni-radio[[:space:]]*=[[:space:]]*true' "$STATE_FILE"; then
        echo "[next] Enable 'Omni Radio' in PengVIn Launcher -> Mods."
    fi
    if grep -q '^radio-volume[[:space:]]*=[[:space:]]*true' "$STATE_FILE" || \
       grep -q '^spotify-radio[[:space:]]*=[[:space:]]*true' "$STATE_FILE"; then
        echo "[warn] Disable built-in 'Radio volume' and 'Spotify Radio' (Omni Radio already includes them)."
    fi
else
    echo "[next] Open PengVIn Launcher -> Mods, enable 'Omni Radio', and keep 'Radio volume' / 'Spotify Radio' disabled."
fi
