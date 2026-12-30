const backdropTimeKey = "misty.content-backdrop.time.v1";

export function readSavedBackdropTime(name: string | null): number {
  try {
    const raw =
      typeof sessionStorage !== "undefined" ? sessionStorage.getItem(backdropTimeKey) : null;
    if (!raw) return 0;
    const parsed = JSON.parse(raw) as { name?: string | null; time?: number };
    if (parsed.name !== name) return 0;
    return typeof parsed.time === "number" && Number.isFinite(parsed.time) && parsed.time > 0
      ? parsed.time
      : 0;
  } catch {
    return 0;
  }
}

export function saveBackdropTime(name: string | null, time: number) {
  try {
    if (typeof sessionStorage === "undefined" || !Number.isFinite(time) || time < 0) return;
    sessionStorage.setItem(backdropTimeKey, JSON.stringify({ name, time }));
  } catch {
    return;
  }
}

export function configureBackdropVideo(video: HTMLVideoElement) {
  video.muted = true;
  video.defaultMuted = true;
  video.loop = true;
  video.playsInline = true;
  video.setAttribute("muted", "");
  video.setAttribute("playsinline", "");
  video.setAttribute("autoplay", "");
}

export function playBackdropVideo(video: HTMLVideoElement, onBlocked?: () => void) {
  void video.play().catch((error: unknown) => {
    if ((error as Error | undefined)?.name === "NotAllowedError") {
      onBlocked?.();
    }
  });
}
