// T3 Code apps/web/src/lib/snapShotSound.ts. MIT © 2026 T3 Tools Inc. See NOTICE.
export type SnapShotSound = "soft-pop" | "camera-shutter";

import snapShotClickUrl from "./assets/snap-shot-click.mp3?url";
import snapShotWhooshUrl from "./assets/snap-shot-whoosh.mp3?url";

export function playSnapShotSound(sound: SnapShotSound): void {
  try {
    const audio = new Audio(sound === "soft-pop" ? snapShotWhooshUrl : snapShotClickUrl);
    audio.preload = "auto";
    audio.currentTime = 0;
    void audio.play().catch(() => undefined);
  } catch {
    // Sound output is optional. A disabled audio device must not block preview.
  }
}
