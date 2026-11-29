#!/usr/bin/env bash
set -Eeuo pipefail

BINARY="${1:-target/release/ds4u}"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
BLUE='\033[0;34m'
RESET='\033[0m'

info()    { echo -e "${BLUE}[INFO]${RESET} $*"; }
success() { echo -e "${GREEN}[OK]${RESET} $*"; }
warn()    { echo -e "${YELLOW}[WARN]${RESET} $*"; }
error()   { echo -e "${RED}[ERROR]${RESET} $*"; }

for cmd in cargo readelf ldd pacman; do
    if ! command -v "$cmd" &>/dev/null; then
        error "Missing command: $cmd"
    fi
done

info "Checking Cargo dependencies..."

if command -v cargo-machete &>/dev/null; then
    cargo machete || true
else
    warn "cargo-machete not installed"
    echo "Install: cargo install cargo-machete"
fi

echo
info "Native/system-related Rust crates:"
cargo tree 2>/dev/null |
    grep -Ei '(-sys|alsa|udev|openssl|hidapi|sqlite|dbus)' ||
    success "No obvious native dependencies found"

echo
info "Checking binary: $BINARY"

if [[ ! -f "$BINARY" ]]; then
    error "Binary not found. Build with: cargo build --release"
    exit 1
fi

echo
info "ELF NEEDED libraries:"
readelf -d "$BINARY" |
    grep NEEDED || warn "No NEEDED entries found"

echo
info "Resolving shared libraries:"

if command -v lddtree &>/dev/null; then
    lddtree "$BINARY"
else
    ldd "$BINARY"
fi

echo
info "Checking missing shared libraries:"

MISSING=$(ldd "$BINARY" 2>/dev/null | grep 'not found' || true)

if [[ -n "$MISSING" ]]; then
    error "Missing shared libraries:"
    echo "$MISSING"
else
    success "No missing shared libraries"
fi

echo
info "Mapping linked libraries to Arch packages:"

while IFS= read -r LIB; do
    [[ -z "$LIB" ]] && continue

    PATH_LIB=$(ldd "$BINARY" 2>/dev/null |
        awk -v lib="$LIB" '$1 == lib && $2 == "=>" {print $3; exit}')

    [[ -z "$PATH_LIB" || ! -e "$PATH_LIB" ]] && continue

    printf "%-25s " "$LIB"

    pacman -Qoq "$PATH_LIB" 2>/dev/null ||
        warn "Not owned by an installed package: $PATH_LIB"

done < <(
    readelf -d "$BINARY" |
        grep NEEDED |
        sed -E 's/.*Shared library: \[(.*)\]/\1/'
)

echo
success "Dependency inspection completed."
warn "Review dynamically loaded libraries manually (dlopen, plugins, backends)."
