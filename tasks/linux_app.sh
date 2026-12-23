#!/usr/bin/env bash
# Builds the desktop app for Linux in a container and opens it on a virtual screen.
# linux_app.sh: builds, then saves a picture of the window as linux-app.png in the system's temporary folder.
# linux_app.sh look [seconds]: only opens the last build. linux_app.sh cargo <arguments...>: runs that cargo command.
# Run `npm run build` first: the app holds the pages in dist. Build output stays in Docker volumes named misty-linux-*.
set -euo pipefail
command -v docker >/dev/null || { echo "Install Docker first." >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
image=misty-linux-app:local
jobs="${CARGO_BUILD_JOBS:-6}"

prepare() {
  [ -f "$root/dist/index.html" ] || { echo "Run npm run build first." >&2; exit 1; }
  # Makes the image this one starts from.
  "$root/tasks/linux_agents.sh" --version >/dev/null
  docker build --quiet --tag "$image" - >/dev/null <<'DOCKERFILE'
FROM misty-linux-agents:local
USER root
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev \
  cmake dbus-daemon file imagemagick xvfb xauth >/dev/null && rm -rf /var/lib/apt/lists/*
USER misty
DOCKERFILE
}

# The build writes generated files next to the source, so it works in a copy.
build() {
  docker run --rm --init --volume "$root:/misty:ro" \
    --volume misty-linux-home:/home/misty --volume misty-linux-target:/target \
    --cpus "$jobs" --env CARGO_BUILD_JOBS="$jobs" "$image" bash -c '
      rm -rf /target/src && mkdir -p /target/src
      tar -C /misty --exclude=node_modules --exclude=./desktop/src-tauri/target --exclude=.git --exclude=./mobile -cf - . |
        tar -C /target/src -xf -
      cd /target/src/desktop/src-tauri && exec cargo "$@"' cargo "$@"
}

look() {
  local out="${TMPDIR:-/tmp}"
  docker run --rm --init --shm-size 1g --cpus "$jobs" --env SECONDS_OPEN="${1:-20}" \
    --volume misty-linux-target:/target:ro "$image" bash -c '
      export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run LIBGL_ALWAYS_SOFTWARE=1 MISTY_HOST_DISABLE_SOUND=1 DISPLAY=:9
      mkdir -p -m 700 $HOME $XDG_RUNTIME_DIR /tmp/app
      cp /target/debug/misty-desktop /target/debug/misty-agents /tmp/app/
      Xvfb :9 -screen 0 1920x1200x24 >/dev/null 2>&1 &
      sleep 1
      dbus-run-session -- bash -c "/tmp/app/misty-desktop >&2 & app=\$!; sleep $SECONDS_OPEN; import -window root png:-; kill -0 \$app"
    ' >"${out%/}/linux-app.png"
  echo "Misty stayed open. Its picture: ${out%/}/linux-app.png"
}

case "${1:-}" in
  "")
    prepare
    build build --locked -p misty --features custom-protocol
    # Last, because the app's build puts an empty file in its place.
    build build --locked -p agents
    look
    ;;
  look) shift; look "$@" ;;
  cargo) shift; prepare; build "$@" ;;
  *) echo "Usage: linux_app.sh [look [seconds] | cargo <arguments...>]" >&2; exit 2 ;;
esac
