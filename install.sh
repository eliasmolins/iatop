#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# iatop — created by Elías Molins · https://github.com/eliasmolins/iatop
#
# Installs the latest iatop release binary into ~/.local/bin (or $IATOP_BIN_DIR).
#   curl -fsSL https://raw.githubusercontent.com/eliasmolins/iatop/main/install.sh | sh
# Pin a version with IATOP_VERSION=v0.1.0. Without a matching release it falls back to `cargo install`.
set -eu

REPO="eliasmolins/iatop"
BIN_DIR="${IATOP_BIN_DIR:-$HOME/.local/bin}"
VERSION="${IATOP_VERSION:-latest}"

say() { printf '\033[1;36m◆ iatop\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31m✗ iatop\033[0m %s\n' "$*" >&2; exit 1; }

case "$(uname -s)" in
  Linux) ;;
  *) fail "prebuilt binaries are Linux-only for now; build with: cargo install --git https://github.com/$REPO" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) ARCH=x86_64 ;;
  aarch64 | arm64) ARCH=aarch64 ;;
  *) fail "unsupported architecture $(uname -m); build with: cargo install --git https://github.com/$REPO" ;;
esac

ASSET="iatop-$ARCH-unknown-linux-musl.tar.gz"
if [ -n "${IATOP_BASE_URL:-}" ]; then
  BASE="$IATOP_BASE_URL"  # mirrors and testing
elif [ "$VERSION" = latest ]; then
  BASE="https://github.com/$REPO/releases/latest/download"
else
  BASE="https://github.com/$REPO/releases/download/$VERSION"
fi

command -v curl >/dev/null 2>&1 || fail "curl is required"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT INT TERM

say "downloading $ASSET ($VERSION)…"
if ! curl -fsSL "$BASE/$ASSET" -o "$TMP/$ASSET"; then
  if command -v cargo >/dev/null 2>&1; then
    say "no prebuilt binary found; building from source with cargo…"
    exec cargo install --git "https://github.com/$REPO" --locked
  fi
  fail "no prebuilt binary found and cargo is not installed (https://rustup.rs)"
fi

if curl -fsSL "$BASE/$ASSET.sha256" -o "$TMP/$ASSET.sha256" 2>/dev/null; then
  (cd "$TMP" && sha256sum -c "$ASSET.sha256" >/dev/null) || fail "checksum mismatch for $ASSET"
  say "checksum ok"
fi

tar -xzf "$TMP/$ASSET" -C "$TMP"
mkdir -p "$BIN_DIR"
install -m 755 "$TMP/iatop" "$BIN_DIR/iatop"
say "installed $("$BIN_DIR/iatop" --version | head -1) → $BIN_DIR/iatop"

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) say "add $BIN_DIR to your PATH, e.g.: echo 'export PATH=\"$BIN_DIR:\$PATH\"' >> ~/.profile" ;;
esac
say "try it: iatop --url http://localhost:8080   (or iatop --muestras for a demo)"
