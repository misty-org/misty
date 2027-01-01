#!/usr/bin/env bash
# Builds misty-agents for Linux and runs its crates' tests in a container, as a normal user.
# linux_agents.sh [cargo arguments...]: runs that cargo command instead, or a shell for `shell`.
# linux_agents.sh program [--release] [x86_64|aarch64]: builds what the desktop app installs on SSH servers, into
#   desktop/src-tauri/target/linux-agents with its checksum. Another CPU than this computer's builds slowly.
# The source is mounted read-only. Build output stays in Docker volumes named misty-linux-*.
set -euo pipefail
command -v docker >/dev/null || { echo "Install Docker first." >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
image=misty-linux-agents:local
default_jobs="$(sysctl -n hw.perflevel0.physicalcpu 2>/dev/null || nproc 2>/dev/null || echo 4)"
jobs="${CARGO_BUILD_JOBS:-$default_jobs}"
own="$(uname -m)"; [ "$own" != arm64 ] || own=aarch64
arch="$own"
profile=debug
if [ "${1:-}" = program ]; then
  for word in "${@:2}"; do
    case "$word" in
      --release) profile=release ;;
      x86_64|aarch64) arch="$word" ;;
      *) echo "linux_agents.sh program takes --release and x86_64 or aarch64." >&2; exit 2 ;;
    esac
  done
fi
target=misty-linux-target
# Cargo goes by file times, so checkouts that shared one folder could use each other's builds.
[ "${1:-}" != program ] || target="misty-linux-program-$(printf %s "$root" | cksum | cut -d' ' -f1)"
volumes=(--volume misty-linux-home:/home/misty --volume "$target:/target")
platform=()
if [ "$arch" != "$own" ]; then
  image="misty-linux-agents-$arch:local"
  platform=(--platform "linux/$([ "$arch" = x86_64 ] && echo amd64 || echo arm64)")
  volumes=(--volume "misty-linux-home-$arch:/home/misty" --volume "$target-$arch:/target")
fi
crates=(-p misty-core -p misty-agents)

docker build --quiet ${platform[@]+"${platform[@]}"} --tag "$image" - >/dev/null <<'DOCKERFILE'
FROM rust:1.96.0-bookworm
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends lld >/dev/null && rm -rf /var/lib/apt/lists/*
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
ENV PATH=/opt/zig:$PATH CARGO_HOME=/home/misty/.cargo CARGO_TARGET_DIR=/target RUSTUP_TOOLCHAIN=1.96.0 RUSTFLAGS="-C link-arg=-fuse-ld=lld"
USER misty
WORKDIR /misty/desktop/src-tauri
DOCKERFILE

# The container can't write here, so what misty-agents carries has to be there before.
node "$root/scripts/nahFetch.ts" "$arch-unknown-linux-gnu"

run() {
  docker run --rm --init ${platform[@]+"${platform[@]}"} --volume "$root:/misty:ro" "${volumes[@]}" \
    --cpus "$jobs" --env CARGO_BUILD_JOBS="$jobs" "$@"
}

case "${1:-}" in
  "")
    run "$image" cargo build --locked -p misty-agents
    run "$image" cargo test --locked --no-fail-fast "${crates[@]}"
    ;;
  program)
    release=(); [ "$profile" = debug ] || release=(--release)
    run "$image" cargo build --locked -p misty-agents ${release[@]+"${release[@]}"}
    folder="$root/desktop/src-tauri/target/linux-agents"
    name="misty-agents-linux-$arch"
    mkdir -p "$folder"
    trap 'rm -f "$folder/$name.part"' EXIT
    run "$image" sh -c "strip -o /tmp/program /target/$profile/misty-agents && cat /tmp/program" >"$folder/$name.part"
    [ -s "$folder/$name.part" ] || { echo "The build is empty." >&2; exit 1; }
    chmod 755 "$folder/$name.part"
    mv -f "$folder/$name.part" "$folder/$name"
    (cd "$folder" && shasum -a 256 misty-agents-linux-* >SHA256SUMS && cat SHA256SUMS)
    ;;
  shell) run --interactive --tty "$image" bash ;;
  *) run "$image" cargo "$@" ;;
esac
