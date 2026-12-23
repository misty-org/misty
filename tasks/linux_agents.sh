#!/usr/bin/env bash
# Builds misty-agents for Linux and runs its crates' tests in a container, as a normal user.
# linux_agents.sh [cargo arguments...]: runs that cargo command instead, or a shell for `shell`.
# The source is mounted read-only. Build output stays in Docker volumes named misty-linux-*.
set -euo pipefail
command -v docker >/dev/null || { echo "Install Docker first." >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
image=misty-linux-agents:local
jobs="${CARGO_BUILD_JOBS:-4}"
crates=(-p protocol -p host -p storage -p files -p agents)

docker build --quiet --tag "$image" - >/dev/null <<'DOCKERFILE'
FROM rust:1.96.0-bookworm
RUN set -eu; \
  case "$(uname -m)" in \
    aarch64) sum=ea4b09bfb22ec6f6c6ceac57ab63efb6b46e17ab08d21f69f3a48b38e1534f17 ;; \
    x86_64) sum=70e49664a74374b48b51e6f3fdfbf437f6395d42509050588bd49abe52ba3d00 ;; \
    *) echo "Misty isn't built for $(uname -m)." >&2; exit 1 ;; \
  esac; \
  curl -fsSL "https://ziglang.org/download/0.16.0/zig-$(uname -m)-linux-0.16.0.tar.xz" -o /tmp/zig.tar.xz; \
  echo "$sum  /tmp/zig.tar.xz" | sha256sum -c -; \
  mkdir /opt/zig; tar -xJf /tmp/zig.tar.xz -C /opt/zig --strip-components 1; rm /tmp/zig.tar.xz; \
  useradd --create-home misty; \
  install -d -o misty -g misty /home/misty/.cargo /target
ENV PATH=/opt/zig:$PATH CARGO_HOME=/home/misty/.cargo CARGO_TARGET_DIR=/target RUSTUP_TOOLCHAIN=1.96.0
USER misty
WORKDIR /misty/desktop/src-tauri
DOCKERFILE

run() {
  docker run --rm --init --volume "$root:/misty:ro" \
    --volume misty-linux-home:/home/misty --volume misty-linux-target:/target \
    --cpus "$jobs" --env CARGO_BUILD_JOBS="$jobs" "$@"
}

case "${1:-}" in
  "")
    run "$image" cargo build --locked -p agents
    run "$image" cargo test --locked --no-fail-fast "${crates[@]}"
    ;;
  shell) run --interactive --tty "$image" bash ;;
  *) run "$image" cargo "$@" ;;
esac
