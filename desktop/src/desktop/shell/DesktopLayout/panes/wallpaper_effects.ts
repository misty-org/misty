import { useEffect, useState } from "react";
import {
  readWallpaperEffects,
  WALLPAPER_GALLERY,
  WALLPAPER_PATTERNS,
  wallpaperEffectsChangedEvent,
  type WallpaperEffects,
} from "@/features/app-windows/core";

/** The chosen picture's and pattern's CSS, empty when there is none. */
export function wallpaperCss(fx: WallpaperEffects): { galleryCss: string; patternCss: string } {
  return {
    galleryCss: WALLPAPER_GALLERY.find((g) => g.id === fx.galleryId)?.css ?? "",
    patternCss: WALLPAPER_PATTERNS.find((p) => p.id === fx.patternId)?.css ?? "",
  };
}

export function hasWallpaperEffects(fx: WallpaperEffects): boolean {
  const { galleryCss, patternCss } = wallpaperCss(fx);
  return Boolean(galleryCss || patternCss || fx.grainPercent > 0 || fx.tintOpacity > 0);
}

export function useWallpaperEffects(): WallpaperEffects {
  const [fx, setFx] = useState<WallpaperEffects>(() => readWallpaperEffects());
  useEffect(() => {
    const sync = () => {
      const next = readWallpaperEffects();
      setFx((current) => (JSON.stringify(current) === JSON.stringify(next) ? current : next));
    };
    window.addEventListener(wallpaperEffectsChangedEvent, sync);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener(wallpaperEffectsChangedEvent, sync);
      window.removeEventListener("storage", sync);
    };
  }, []);
  return fx;
}
