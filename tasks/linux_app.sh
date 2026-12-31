#!/usr/bin/env bash
# Builds the desktop app for Linux (Tauri v3 + proprietary-codec CEF + GTK4) in a container and
# opens it on a virtual screen.
# linux_app.sh: builds, then saves a picture of the window as linux-app.png in the system's temporary folder.
# linux_app.sh look [seconds]: only opens the last build. linux_app.sh cargo <arguments...>: runs that cargo command.
# Run `npm run build` first: the app holds the pages in dist. Build output stays in Docker volumes named misty-linux-*.
set -euo pipefail
command -v docker >/dev/null || { echo "Install Docker first." >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
image=misty-linux-app:local
default_jobs="$(sysctl -n hw.perflevel0.physicalcpu 2>/dev/null || nproc 2>/dev/null || echo 6)"
jobs="${CARGO_BUILD_JOBS:-$default_jobs}"

linux_cef_platform() {
  local arch
  arch="$(docker run --rm "$image" uname -m)"
  case "$arch" in
    aarch64|arm64) echo "linuxarm64" ;;
    x86_64|amd64) echo "linux64" ;;
    *) echo "Unsupported Linux arch: $arch" >&2; exit 1 ;;
  esac
}

cef_cache_dir() {
  local plat="$1"
  echo "${MISTY_LINUX_CEF_CACHE:-$HOME/.cache/misty-cef/$plat}"
}

prepare() {
  [ -f "$root/dist/index.html" ] || { echo "Run npm run build first." >&2; exit 1; }
  # Makes the image this one starts from.
  "$root/tasks/linux_agents.sh" --version >/dev/null
  docker build --quiet --tag "$image" - >/dev/null <<'DOCKERFILE'
FROM rust:1.96.0-trixie
COPY --from=misty-linux-agents:local /opt/zig /opt/zig
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends \
  libgtk-4-dev librsvg2-dev libxdo-dev libssl-dev \
  libnss3 libnspr4 libgbm1 libatk1.0-0 libatk-bridge2.0-0 libcups2 libdrm2 \
  libxkbcommon0 libxcomposite1 libxdamage1 libxrandr2 libxfixes3 libpango-1.0-0 \
  libcairo2 libexpat1 libx11-dev libxext-dev libxi-dev libxcursor-dev libxrender-dev \
  libxtst-dev fonts-liberation bzip2 curl ca-certificates \
  cmake lld dbus-daemon file imagemagick xvfb xauth >/dev/null && \
  (apt-get install -y -qq --no-install-recommends libasound2t64 >/dev/null 2>&1 || \
   apt-get install -y -qq --no-install-recommends libasound2 >/dev/null) && \
  rm -rf /var/lib/apt/lists/* && \
  useradd --create-home misty && \
  install -d -o misty -g misty /home/misty/.cargo /target
ENV PATH=/opt/zig:$PATH CARGO_HOME=/home/misty/.cargo CARGO_TARGET_DIR=/target RUSTUP_TOOLCHAIN=1.96.0 RUSTFLAGS="-C link-arg=-fuse-ld=lld"
USER misty
WORKDIR /misty/desktop/src-tauri
DOCKERFILE

  # Fetch and SHA-256-verify the matching Linux proprietary-codec CEF build on the host (Node >=24).
  local plat cef_dir
  plat="$(linux_cef_platform)"
  cef_dir="$(cef_cache_dir "$plat")"
  CEF_PATH="$cef_dir" node "$root/tasks/cefFetch.ts" --platform "$plat"
}

# The build writes generated files next to the source, so it works in a copy.
build() {
  local plat cef_dir
  plat="$(linux_cef_platform)"
  cef_dir="$(cef_cache_dir "$plat")"
  docker run --rm --init --volume "$root:/misty:ro" \
    --volume misty-linux-home:/home/misty \
    --volume misty-linux-target:/target \
    --volume "$cef_dir:/cef:ro" \
    --cpus "$jobs" --env CARGO_BUILD_JOBS="$jobs" --env CEF_PATH=/cef "$image" bash -c '
      rm -rf /target/src && mkdir -p /target/src
      tar -C /misty --exclude=node_modules --exclude=.git --exclude=./mobile \
        --exclude=./desktop/src-tauri/target --exclude=./desktop/src-tauri/vm/target \
        --exclude=./packages/office/target --exclude=./packages/session/target \
        --exclude=./packages/canvas/target --exclude=./harness/target -cf - . |
        tar -C /target/src -xf -
      cd /target/src/desktop/src-tauri && exec cargo "$@"' cargo "$@"
}

look() {
  local out="${TMPDIR:-/tmp}"
  local plat cef_dir
  plat="$(linux_cef_platform)"
  cef_dir="$(cef_cache_dir "$plat")"
  docker run --rm --init --user root --shm-size 1g --cpus "$jobs" --env SECONDS_OPEN="${1:-20}" \
    --volume misty-linux-target:/target:ro \
    --volume "$cef_dir:/cef:ro" "$image" bash -c '
      mkdir -p /tmp/app /tmp/home /tmp/run
      cp /target/debug/misty-desktop /target/debug/misty-agents /tmp/app/
      for item in libcef.so libEGL.so libGLESv2.so libvk_swiftshader.so vk_swiftshader_icd.json libvulkan.so.1 icudtl.dat v8_context_snapshot.bin snapshot_blob.bin chrome_100_percent.pak chrome_200_percent.pak resources.pak locales chrome-sandbox; do
        if [ -e "/cef/$item" ]; then
          cp -a "/cef/$item" /tmp/app/
        fi
      done
      if [ -f /tmp/app/chrome-sandbox ]; then
        chown root:root /tmp/app/chrome-sandbox
        chmod 4755 /tmp/app/chrome-sandbox
      fi
      chown -R misty:misty /tmp/home /tmp/run
      chmod 700 /tmp/home /tmp/run
      su -s /bin/bash misty -c "
        export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run LIBGL_ALWAYS_SOFTWARE=1 MISTY_HOST_DISABLE_SOUND=1 DISPLAY=:9 LD_LIBRARY_PATH=/tmp/app
        Xvfb :9 -screen 0 1920x1200x24 >/dev/null 2>&1 &
        sleep 1
        dbus-run-session -- bash -c \"/tmp/app/misty-desktop >&2 & app=\\\$!; sleep ${SECONDS_OPEN}; import -window root png:-; kill -0 \\\$app\"
      "
    ' >"${out%/}/linux-app.png"
  echo "Misty stayed open. Its picture: ${out%/}/linux-app.png"
}

case "${1:-}" in
  "")
    prepare
    build build --locked -p misty-desktop --features custom-protocol
    # Last, because the app's build puts an empty file in its place.
    build build --locked -p misty-agents
    look
    ;;
  look) shift; look "$@" ;;
  cargo) shift; prepare; build "$@" ;;
  *) echo "Usage: linux_app.sh [look [seconds] | cargo <arguments...>]" >&2; exit 2 ;;
esac
