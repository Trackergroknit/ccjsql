#!/bin/sh
# free signals: https://194-242-56-10.sslip.io/m/gh
# Candel v6.1.0 GA — Official 1-Command POSIX Installer
# https://candel.app | https://candel.app/docs/ | https://github.com/MahanYTT/candel
#
# Usage:
#   curl -fsSL https://candel.app/install.sh | sh
#
# Environment Overrides:
#   CANDEL_VERSION=v6.1.0            Release tag to install (default: v6.1.0)
#   CANDEL_INSTALL_DIR=~/.local/bin  Target binary directory (/usr/local/bin if root)
#   CANDEL_COMPONENT=auto            auto | desktop | daemon | all
#   CANDEL_REPO=MahanYTT/candel      GitHub repository slug

set -eu

CANDEL_VERSION="${CANDEL_VERSION:-v6.1.0}"
CANDEL_REPO="${CANDEL_REPO:-MahanYTT/candel}"
CANDEL_COMPONENT="${CANDEL_COMPONENT:-auto}"
RELEASE_BASE="https://github.com/${CANDEL_REPO}/releases/download/${CANDEL_VERSION}"
SUMS_URL="${RELEASE_BASE}/SHA256SUMS.txt"

log_info() {
    printf '\033[1;34m==>\033[0m %s\n' "$*"
}

log_ok() {
    printf '\033[1;32m[OK]\033[0m %s\n' "$*"
}

log_err() {
    printf '\033[1;31m[ERROR]\033[0m %s\n' "$*" >&2
}

usage() {
    cat <<EOF
Candel ${CANDEL_VERSION} — 1-Command POSIX Installer (https://candel.app)

Usage:
  curl -fsSL https://candel.app/install.sh | sh
  sh install.sh [--help] [--dry-run]

Environment Variables:
  CANDEL_VERSION      Release tag (default: ${CANDEL_VERSION})
  CANDEL_INSTALL_DIR  Destination bin path (default: /usr/local/bin as root, else ~/.local/bin)
  CANDEL_COMPONENT    auto | desktop | daemon | all (default: auto)
EOF
}

DRY_RUN=0
for arg in "$@"; do
    case "$arg" in
        -h|--help)
            usage
            exit 0
            ;;
        --dry-run)
            DRY_RUN=1
            ;;
        *)
            log_err "Unknown argument: $arg"
            usage >&2
            exit 1
            ;;
    esac
done

need_cmd() {
    if ! command -v "$1" >/dev/null 2>&1; then
        log_err "Required command '$1' not found in PATH."
        exit 1
    fi
}

fetch_file() {
    url="$1"
    dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 3 -o "$dest" "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$dest" "$url"
    else
        log_err "Neither 'curl' nor 'wget' is installed."
        exit 1
    fi
}

compute_sha256() {
    target_file="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$target_file" | awk '{print $1}' | tr 'A-F' 'a-f'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$target_file" | awk '{print $1}' | tr 'A-F' 'a-f'
    elif command -v openssl >/dev/null 2>&1; then
        openssl dgst -sha256 "$target_file" | awk '{print $NF}' | tr 'A-F' 'a-f'
    else
        log_err "No SHA-256 tool found (expected sha256sum, shasum, or openssl)."
        exit 1
    fi
}

verify_sha256() {
    file_path="$1"
    artifact_name="$2"
    sums_file="$3"

    expected_hash="$(
        awk -v target="$artifact_name" '
            {
                fname = $2
                sub(/^\*/, "", fname)
                sub(/^\.\//, "", fname)
                if (fname == target) {
                    print $1
                    exit
                }
            }
        ' "$sums_file" | tr 'A-F' 'a-f'
    )"

    if [ -z "$expected_hash" ]; then
        log_err "Artifact '${artifact_name}' not found in SHA256SUMS.txt."
        exit 1
    fi

    actual_hash="$(compute_sha256 "$file_path")"
    if [ "$actual_hash" != "$expected_hash" ]; then
        log_err "SHA-256 verification FAILED for ${artifact_name}!"
        log_err "  Expected: ${expected_hash}"
        log_err "  Actual:   ${actual_hash}"
        exit 1
    fi

    log_ok "SHA-256 verified: ${artifact_name} (${actual_hash})"
}

OS_RAW="$(uname -s)"
ARCH_RAW="$(uname -m)"

case "$OS_RAW" in
    Linux)
        OS="linux"
        ;;
    Darwin)
        OS="darwin"
        ;;
    *)
        log_err "Unsupported OS '${OS_RAW}'. On Windows, run: winget install MahanYTT.Candel"
        exit 1
        ;;
esac

case "$ARCH_RAW" in
    x86_64|amd64)
        ARCH="x86_64"
        ;;
    aarch64|arm64)
        ARCH="aarch64"
        ;;
    *)
        log_err "Unsupported CPU architecture '${ARCH_RAW}' (supported: x86_64, aarch64/arm64)."
        exit 1
        ;;
esac

if [ -n "${CANDEL_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="$CANDEL_INSTALL_DIR"
elif [ "$(id -u)" -eq 0 ] && [ -w "/usr/local/bin" ]; then
    INSTALL_DIR="/usr/local/bin"
else
    INSTALL_DIR="${HOME}/.local/bin"
fi

log_info "Candel ${CANDEL_VERSION} Installer — detected ${OS}/${ARCH}"
log_info "Target binary directory: ${INSTALL_DIR}"
log_info "Checksum manifest:       ${SUMS_URL}"

if [ "$DRY_RUN" -eq 1 ]; then
    log_ok "Dry-run complete (${OS}/${ARCH} -> ${INSTALL_DIR})."
    exit 0
fi

mkdir -p "$INSTALL_DIR"

TMP_DIR="$(mktemp -d 2>/dev/null || mktemp -d -t candel-install)"
MNT_DIR=""
cleanup() {
    if [ -n "$MNT_DIR" ] && [ -d "$MNT_DIR" ]; then
        hdiutil detach "$MNT_DIR" -quiet >/dev/null 2>&1 || true
    fi
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

SUMS_PATH="${TMP_DIR}/SHA256SUMS.txt"
log_info "Downloading SHA256SUMS.txt from ${CANDEL_VERSION} release..."
fetch_file "$SUMS_URL" "$SUMS_PATH"

install_linux_daemon() {
    need_cmd tar
    ARCHIVE="candel-daemon-${CANDEL_VERSION}-linux-${ARCH}.tar.gz"
    ARCHIVE_PATH="${TMP_DIR}/${ARCHIVE}"

    log_info "Downloading ${ARCHIVE}..."
    fetch_file "${RELEASE_BASE}/${ARCHIVE}" "$ARCHIVE_PATH"
    verify_sha256 "$ARCHIVE_PATH" "$ARCHIVE" "$SUMS_PATH"

    EXTRACT_DIR="${TMP_DIR}/daemon-extract"
    mkdir -p "$EXTRACT_DIR"
    tar -xzf "$ARCHIVE_PATH" -C "$EXTRACT_DIR"

    if [ -f "${EXTRACT_DIR}/candel-daemon" ]; then
        cp "${EXTRACT_DIR}/candel-daemon" "${INSTALL_DIR}/candel-daemon"
        chmod 0755 "${INSTALL_DIR}/candel-daemon"
        log_ok "Installed ${INSTALL_DIR}/candel-daemon"
    fi

    if [ -f "${EXTRACT_DIR}/candel" ]; then
        cp "${EXTRACT_DIR}/candel" "${INSTALL_DIR}/candel"
        chmod 0755 "${INSTALL_DIR}/candel"
        log_ok "Installed ${INSTALL_DIR}/candel (Quant CLI & stdio MCP server)"
    fi
}

install_linux_desktop() {
    APPIMAGE="Candel-linux-x86_64.AppImage"
    APPIMAGE_PATH="${TMP_DIR}/${APPIMAGE}"

    log_info "Downloading ${APPIMAGE}..."
    fetch_file "${RELEASE_BASE}/${APPIMAGE}" "$APPIMAGE_PATH"
    verify_sha256 "$APPIMAGE_PATH" "$APPIMAGE" "$SUMS_PATH"

    cp "$APPIMAGE_PATH" "${INSTALL_DIR}/candel-desktop"
    chmod 0755 "${INSTALL_DIR}/candel-desktop"
    log_ok "Installed ${INSTALL_DIR}/candel-desktop (${APPIMAGE})"
}

install_macos_dmg() {
    need_cmd hdiutil
    DMG_NAME="Candel-macos-aarch64.dmg"
    DMG_PATH="${TMP_DIR}/${DMG_NAME}"

    if [ "$ARCH" = "x86_64" ]; then
        log_info "Note: Installing Apple Silicon bundle (${DMG_NAME}); requires macOS Rosetta 2 on Intel Macs."
    fi

    log_info "Downloading ${DMG_NAME}..."
    fetch_file "${RELEASE_BASE}/${DMG_NAME}" "$DMG_PATH"
    verify_sha256 "$DMG_PATH" "$DMG_NAME" "$SUMS_PATH"

    MNT_DIR="${TMP_DIR}/mnt"
    mkdir -p "$MNT_DIR"
    hdiutil attach "$DMG_PATH" -nobrowse -readonly -mountpoint "$MNT_DIR" -quiet

    if [ -w "/Applications" ]; then
        APPS_DEST="/Applications"
    else
        APPS_DEST="${HOME}/Applications"
        mkdir -p "$APPS_DEST"
    fi

    rm -rf "${APPS_DEST}/Candel.app"
    cp -R "${MNT_DIR}/Candel.app" "${APPS_DEST}/Candel.app"
    hdiutil detach "$MNT_DIR" -quiet
    MNT_DIR=""

    ln -sf "${APPS_DEST}/Candel.app/Contents/MacOS/candel-desktop" "${INSTALL_DIR}/candel-desktop"
    if [ -f "${APPS_DEST}/Candel.app/Contents/MacOS/candel" ]; then
        ln -sf "${APPS_DEST}/Candel.app/Contents/MacOS/candel" "${INSTALL_DIR}/candel"
    fi

    log_ok "Installed ${APPS_DEST}/Candel.app and linked ${INSTALL_DIR}/candel-desktop"
}

if [ "$OS" = "darwin" ]; then
    install_macos_dmg
else
    case "$CANDEL_COMPONENT" in
        daemon)
            install_linux_daemon
            ;;
        desktop)
            if [ "$ARCH" != "x86_64" ]; then
                log_err "Linux AppImage is built for x86_64; installing ARM64 candel-daemon instead."
                install_linux_daemon
            else
                install_linux_desktop
            fi
            ;;
        all)
            install_linux_daemon
            if [ "$ARCH" = "x86_64" ]; then
                install_linux_desktop
            fi
            ;;
        auto|*)
            install_linux_daemon
            if [ "$ARCH" = "x86_64" ] && { [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; }; then
                install_linux_desktop
            fi
            ;;
    esac
fi

case ":${PATH}:" in
    *":${INSTALL_DIR}:"*)
        ;;
    *)
        printf '\n\033[1;33mNote:\033[0m Add %s to your PATH:\n' "$INSTALL_DIR"
        printf '  export PATH="%s:$PATH"\n' "$INSTALL_DIR"
        ;;
esac

printf '\n\033[1;32mCandel %s installed!\033[0m\n' "$CANDEL_VERSION"
printf '  Docs & Quant SDK : https://candel.app/docs/\n'
printf '  Web Terminal     : https://candel.app/app/\n'
printf '  Mobile Companion : https://candel.app/mobile/\n'
