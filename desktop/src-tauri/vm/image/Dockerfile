# syntax=docker/dockerfile:1
# The computer a Bot works in: a small Linux desktop with a browser, an editor and the usual tools for building
# software. tasks/build_bot_image.sh builds it into one file, which Misty downloads and checks when the first Bot is
# given a computer of its own. It holds nothing of the owner's and no sign-in.
#
# Debian, because Ubuntu has no Chromium package for this: only one that needs a service this machine doesn't run.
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
      chromium mousepad \
      git curl wget unzip zip xz-utils jq ripgrep \
      build-essential pkg-config python3 python3-pip python3-venv nodejs npm; \
    rm -rf /var/lib/apt/lists/* /var/cache/apt/*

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

RUN useradd --create-home --uid 1000 --shell /bin/bash bot \
  && install -d -o bot -g bot -m 755 /home/bot/work /home/bot/.misty \
  && install -d -o root -g root -m 755 /var/lib/misty/commands \
  && install -d -o bot -g bot -m 755 /var/lib/misty/commands/home /var/lib/misty/commands/home/work \
  && install -d -o root -g root -m 1777 /var/lib/misty/commands/tmp

COPY --chmod=755 files/env files/run files/room files/start-desktop files/files /usr/local/lib/misty/
COPY --chmod=644 files/chromium-flags /etc/chromium.d/misty
COPY --chmod=644 files/chromium-policy.json /etc/chromium/policies/managed/misty.json

CMD ["/bin/sleep", "infinity"]
