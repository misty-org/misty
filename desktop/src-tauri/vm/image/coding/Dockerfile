# syntax=docker/dockerfile:1
# The computer a Build chat works in: what a Bot's has, with the common languages, their build tools and Docker.
# coding/build.sh builds it into one file, which Misty downloads and checks when the first chat is given a computer of
# its own. It holds nothing of the owner's and no sign-in.
FROM debian:13-slim

ARG TARGETARCH
ARG DRIVER_VERSION=0.87.0
ARG DRIVER_SHA256_ARM64=389ce2a1df6e0d5adbc7093f26f5348dda5c3d824f1d5285dd5f59623d0cd28b
ARG DRIVER_SHA256_AMD64=2191da762f42c2a311304464a552bf8f375370b53d26602a60aab19828d68d88
# Set by the build script to one day, so that the same day always gives the same packages.
ARG DEBIAN_DAY=

RUN set -eu; \
    if [ -n "$DEBIAN_DAY" ]; then \
      rm -f /etc/apt/sources.list.d/debian.sources; \
      printf 'deb [check-valid-until=no] http://snapshot.debian.org/archive/debian/%s trixie main\ndeb [check-valid-until=no] http://snapshot.debian.org/archive/debian-security/%s trixie-security main\n' \
        "$DEBIAN_DAY" "$DEBIAN_DAY" > /etc/apt/sources.list; \
    fi; \
    apt-get update; \
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      ca-certificates tzdata procps util-linux iproute2 socat file less \
      dbus dbus-x11 at-spi2-core libatk-adaptor openbox tigervnc-standalone-server tigervnc-tools x11-utils xdotool \
      adwaita-icon-theme fonts-dejavu-core fonts-liberation fonts-noto-color-emoji libglib2.0-bin \
      chromium mousepad ffmpeg \
      git git-lfs curl wget unzip zip xz-utils zstd jq ripgrep fd-find tree nano vim-tiny bash-completion \
      build-essential pkg-config cmake ninja-build meson autoconf automake libtool clang lld gdb \
      libssl-dev libffi-dev zlib1g-dev libsqlite3-dev libpq-dev libyaml-dev \
      python3 python3-dev python3-pip python3-venv pipx nodejs npm \
      golang rustc cargo rustfmt rust-clippy default-jdk-headless maven gradle \
      ruby-full bundler php-cli php-curl php-mbstring php-sqlite3 php-xml php-zip composer \
      sqlite3 postgresql-client default-mysql-client redis-tools \
      docker.io docker-cli docker-buildx docker-compose rootlesskit slirp4netns uidmap fuse-overlayfs iptables; \
    npm install --global corepack; corepack enable; \
    rm -rf /var/lib/apt/lists/* /var/cache/apt/* /root/.npm

RUN set -eu; \
    case "$TARGETARCH" in \
      arm64) name=arm64 sum=$DRIVER_SHA256_ARM64 ;; \
      amd64) name=x86_64 sum=$DRIVER_SHA256_AMD64 ;; \
      *) echo "No driver for $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    mkdir /tmp/driver; cd /tmp/driver; \
    curl --fail --location --silent --show-error --output driver.tar.gz \
      "https://github.com/trycua/cua/releases/download/cua-driver-rs-v$DRIVER_VERSION/cua-driver-rs-$DRIVER_VERSION-linux-$name.tar.gz"; \
    echo "$sum  driver.tar.gz" | sha256sum --check --quiet; \
    tar --extract --gzip --file driver.tar.gz; \
    install -D -m 755 "$(find . -type f -name cua-driver | head -n 1)" /usr/local/bin/cua-driver; \
    mkdir -p /usr/share/doc/cua-driver; \
    find . -type f -iname 'LICENSE*' -exec cp {} /usr/share/doc/cua-driver/ \;; \
    cd /; rm -rf /tmp/driver

RUN set -eu; \
    useradd --create-home --uid 1000 --shell /bin/bash bot; \
    grep -q '^bot:' /etc/subuid || echo 'bot:100000:65536' >> /etc/subuid; \
    grep -q '^bot:' /etc/subgid || echo 'bot:100000:65536' >> /etc/subgid; \
    install -d -o bot -g bot -m 755 /home/bot/work /home/bot/.misty; \
    install -d -o root -g root -m 755 /var/lib/misty/commands; \
    install -d -o bot -g bot -m 755 /var/lib/misty/commands/home /var/lib/misty/commands/home/work; \
    install -d -o root -g root -m 1777 /var/lib/misty/commands/tmp; \
    test -x /usr/share/docker.io/contrib/dockerd-rootless.sh

COPY --chmod=755 files/env files/run files/room files/start-desktop files/files /usr/local/lib/misty/
COPY --chmod=755 coding/files/ /usr/local/lib/misty/
COPY --chmod=644 files/chromium-flags /etc/chromium.d/misty
COPY --chmod=644 files/chromium-policy.json /etc/chromium/policies/managed/misty.json

CMD ["/bin/sleep", "infinity"]
