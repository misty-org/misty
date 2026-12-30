#!/usr/bin/env sh
set -eu

# Install and launch Misty inside Windows Subsystem for Linux (WSLg) as a separate WSL host.
if [ -z "${WSL_DISTRO_NAME:-}" ] && ! grep -qiE "microsoft|wsl" /proc/version 2>/dev/null; then
  echo "This helper is intended to run inside a WSL 2 distribution on Windows." >&2
  exit 1
fi

DISTRO="${WSL_DISTRO_NAME:-WSL}"
HOST_NAME="$(hostname) (WSL: ${DISTRO})"
echo "Setting up Misty in WSL distribution: ${DISTRO} (host name: ${HOST_NAME})"

if [ -n "${WAYLAND_DISPLAY:-}" ] || [ -n "${DISPLAY:-}" ]; then
  echo "WSLg display detected (WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-none}, DISPLAY=${DISPLAY:-none})."
  echo "You can install the Linux .deb/.rpm/.AppImage inside WSL to run Misty's window via WSLg."
fi

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
if [ -f "${SCRIPT_DIR}/install-linux-host.sh" ]; then
  sh "${SCRIPT_DIR}/install-linux-host.sh"
else
  # Run through a pipe, so the other script isn't beside this one.
  curl -fsSL "https://raw.githubusercontent.com/${MISTY_REPO:-misty-org/misty}/main/packaging/scripts/install-linux-host.sh" | sh
fi

SERVER="${MISTY_SERVER:-https://mistysys.com}"
echo ""
echo "Sign in this WSL environment as its own Misty computer:"
echo "  misty-agents host login --server ${SERVER} --name \"${HOST_NAME}\""
echo "  misty-agents host ensure"
