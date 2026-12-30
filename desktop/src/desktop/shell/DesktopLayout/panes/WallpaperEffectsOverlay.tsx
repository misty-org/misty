import type { WallpaperEffects } from "@/features/app-windows/core";
import { wallpaperCss } from "./wallpaper_effects";

/** The picture, pattern, tint and grain laid over the backdrop, in that order. */
export function WallpaperEffectsOverlay({ fx }: { fx: WallpaperEffects }) {
  const { galleryCss, patternCss } = wallpaperCss(fx);
  return (
    <>
      {galleryCss ? (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 rounded-[inherit]"
          style={{ backgroundImage: galleryCss }}
        />
      ) : null}
      {patternCss ? (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 rounded-[inherit]"
          style={{
            backgroundImage: patternCss,
            backgroundSize:
              fx.patternId === "dots" || fx.patternId === "grid" ? "20px 20px" : undefined,
          }}
        />
      ) : null}
      {fx.tintOpacity > 0 ? (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 rounded-[inherit]"
          style={{
            backgroundColor: fx.tintColor,
            opacity: fx.tintOpacity / 100,
          }}
        />
      ) : null}
      {fx.grainPercent > 0 ? (
        <svg
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 h-full w-full rounded-[inherit]"
          style={{ opacity: fx.grainPercent / 100 }}
        >
          <filter id="misty-backdrop-grain">
            <feTurbulence
              type="fractalNoise"
              baseFrequency="0.85"
              numOctaves="3"
              stitchTiles="stitch"
            />
          </filter>
          <rect width="100%" height="100%" filter="url(#misty-backdrop-grain)" />
        </svg>
      ) : null}
    </>
  );
}
