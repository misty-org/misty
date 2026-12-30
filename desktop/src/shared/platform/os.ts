type PlatformInfo = { platform: string };

function published(): PlatformInfo | undefined {
  if (typeof window === "undefined") return undefined;
  return (window as typeof window & { __MISTY_PLATFORM__?: PlatformInfo }).__MISTY_PLATFORM__;
}

function guessedPlatform(): string {
  const hint = typeof navigator === "undefined" ? "" : navigator.platform || navigator.userAgent;
  if (/mac/i.test(hint)) return "macos";
  return /linux/i.test(hint) ? "linux" : "windows";
}

export function platform(): string {
  return published()?.platform ?? guessedPlatform();
}

/** The Browser runs across all desktop platforms (macOS, Windows, Linux) via sandboxed CEF. */
export function browserAvailable(): boolean {
  const os = platform();
  return os === "macos" || os === "windows" || os === "linux";
}
