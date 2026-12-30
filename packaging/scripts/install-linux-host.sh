#!/usr/bin/env sh
set -eu

# Headless Linux & WSL installer for the Misty host daemon (`misty-agents`).
REPO="${MISTY_REPO:-misty-org/misty}"
SERVER="${MISTY_SERVER:-https://mistysys.com}"
INSTALL_DIR="${MISTY_INSTALL_DIR:-$HOME/.local/bin}"
mkdir -p "$INSTALL_DIR"

ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|amd64) ASSET="misty-agents-linux-x86_64" ;;
  aarch64|arm64) ASSET="misty-agents-linux-aarch64" ;;
  *) echo "Unsupported architecture: $ARCH" >&2; exit 1 ;;
esac

if [ -n "${MISTY_VERSION:-}" ]; then
  VERSION="${MISTY_VERSION#misty-v}"
  VERSION="${VERSION#v}"
  URL="https://github.com/${REPO}/releases/download/misty-v${VERSION}/${ASSET}"
else
  URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"
fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Downloading ${URL}..."
curl -fsSL "$URL" -o "$TMP/$ASSET"
install -m 0755 "$TMP/$ASSET" "$INSTALL_DIR/misty-agents"
ln -sf "$INSTALL_DIR/misty-agents" "$INSTALL_DIR/misty"

if command -v loginctl >/dev/null 2>&1; then
  loginctl enable-linger "$USER" 2>/dev/null || echo "Note: run 'sudo loginctl enable-linger $USER' to keep Misty running after logout."
fi

echo "Installed misty-agents to $INSTALL_DIR/misty-agents"
echo "Next steps:"
echo "  1. Ensure $INSTALL_DIR is in your PATH"
echo "  2. Run: misty-agents host login --server ${SERVER}"
echo "  3. Run: misty-agents host ensure"
