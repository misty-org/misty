export type DensityPreset = "compact" | "default" | "comfortable";

export interface WallpaperEffects {
  galleryId: string; // "" = none/custom
  patternId: "none" | "dots" | "grid" | "diagonal" | "waves";
  grainPercent: number; // 0..40
  tintColor: string;
  tintOpacity: number; // 0..60
  startPageOnly: boolean;
}

export interface AccessibilityExtras {
  contrastPercent: number; // 70..130
  animationScalePercent: number; // 0..200
}

const DENSITY_KEY = "misty.layout.density.v1";
const WALLPAPER_EFFECTS_KEY = "misty.appearance.wallpaperEffects.v1";
const ACCESSIBILITY_EXTRAS_KEY = "misty.accessibility.extras.v1";

export const WALLPAPER_GALLERY: ReadonlyArray<{ id: string; label: string; css: string }> = [
  { id: "", label: "None / Custom file", css: "" },
  {
    id: "aurora",
    label: "Midnight Aurora",
    css: "radial-gradient(circle at 20% 20%, rgba(56,189,248,0.22), transparent 50%), radial-gradient(circle at 80% 75%, rgba(168,85,247,0.20), transparent 55%)",
  },
  {
    id: "dusk",
    label: "Warm Dusk",
    css: "radial-gradient(circle at 75% 25%, rgba(251,146,60,0.22), transparent 52%), radial-gradient(circle at 25% 80%, rgba(244,63,94,0.16), transparent 55%)",
  },
  {
    id: "forest",
    label: "Pine Mist",
    css: "radial-gradient(circle at 30% 30%, rgba(16,185,129,0.20), transparent 55%), radial-gradient(circle at 80% 80%, rgba(20,184,166,0.15), transparent 55%)",
  },
  {
    id: "slate",
    label: "Studio Slate",
    css: "linear-gradient(135deg, rgba(148,163,184,0.14) 0%, rgba(30,41,59,0.24) 100%)",
  },
  {
    id: "amber",
    label: "Amber Glow",
    css: "radial-gradient(circle at 50% 10%, rgba(245,158,11,0.22), transparent 60%)",
  },
];

export const WALLPAPER_PATTERNS: ReadonlyArray<{
  id: WallpaperEffects["patternId"];
  label: string;
  css: string;
}> = [
  { id: "none", label: "None", css: "" },
  {
    id: "dots",
    label: "Dot grid",
    css: "radial-gradient(rgba(148,163,184,0.18) 1px, transparent 1px)",
  },
  {
    id: "grid",
    label: "Blueprint grid",
    css: "linear-gradient(to right, rgba(148,163,184,0.10) 1px, transparent 1px), linear-gradient(to bottom, rgba(148,163,184,0.10) 1px, transparent 1px)",
  },
  {
    id: "diagonal",
    label: "Diagonal lines",
    css: "repeating-linear-gradient(45deg, rgba(148,163,184,0.08) 0 1px, transparent 1px 14px)",
  },
  {
    id: "waves",
    label: "Soft rings",
    css: "repeating-radial-gradient(circle at 50% 50%, rgba(148,163,184,0.07) 0 1px, transparent 1px 22px)",
  },
];

export function readDensityPreset(): DensityPreset {
  try {
    const raw = window.localStorage.getItem(DENSITY_KEY);
    if (raw === "compact" || raw === "default" || raw === "comfortable") return raw;
  } catch {}
  return "default";
}

export function applyDensityPreset(preset: DensityPreset) {
  const root = document.documentElement;
  root.dataset.density = preset;
  if (preset === "compact") {
    root.style.setProperty("--ui-page-inset", "0.75rem");
    root.style.setProperty("--ui-row-inset", "0.5rem");
  } else if (preset === "comfortable") {
    root.style.setProperty("--ui-page-inset", "1.5rem");
    root.style.setProperty("--ui-row-inset", "1rem");
  } else {
    root.style.removeProperty("--ui-page-inset");
    root.style.removeProperty("--ui-row-inset");
  }
}

export function writeDensityPreset(preset: DensityPreset) {
  try {
    window.localStorage.setItem(DENSITY_KEY, preset);
  } catch {}
  applyDensityPreset(preset);
}

export function readWallpaperEffects(): WallpaperEffects {
  try {
    const raw = window.localStorage.getItem(WALLPAPER_EFFECTS_KEY);
    const parsed = raw ? (JSON.parse(raw) as Partial<WallpaperEffects>) : {};
    return {
      galleryId: parsed.galleryId ?? "",
      patternId: parsed.patternId ?? "none",
      grainPercent: typeof parsed.grainPercent === "number" ? parsed.grainPercent : 0,
      tintColor: parsed.tintColor ?? "#0f172a",
      tintOpacity: typeof parsed.tintOpacity === "number" ? parsed.tintOpacity : 0,
      startPageOnly: Boolean(parsed.startPageOnly),
    };
  } catch {
    return {
      galleryId: "",
      patternId: "none",
      grainPercent: 0,
      tintColor: "#0f172a",
      tintOpacity: 0,
      startPageOnly: false,
    };
  }
}

export const wallpaperEffectsChangedEvent = "misty:wallpaper-fx-changed";

export function applyWallpaperEffects(fx: WallpaperEffects) {
  const root = document.documentElement;
  const gallery = WALLPAPER_GALLERY.find((g) => g.id === fx.galleryId)?.css ?? "";
  const pattern = WALLPAPER_PATTERNS.find((p) => p.id === fx.patternId)?.css ?? "";
  const layers = [pattern, gallery].filter(Boolean).join(", ");
  if (layers) {
    root.style.setProperty("--misty-wallpaper-layers", layers);
    root.dataset.wallpaperFx = "on";
  } else {
    root.style.removeProperty("--misty-wallpaper-layers");
    delete root.dataset.wallpaperFx;
  }
  root.dataset.wallpaperScope = fx.startPageOnly ? "start-only" : "content";
  root.style.setProperty("--misty-wallpaper-grain", `${fx.grainPercent / 100}`);
  root.style.setProperty("--misty-wallpaper-tint", fx.tintColor);
  root.style.setProperty("--misty-wallpaper-tint-opacity", `${fx.tintOpacity / 100}`);
}

export function writeWallpaperEffects(fx: WallpaperEffects) {
  try {
    window.localStorage.setItem(WALLPAPER_EFFECTS_KEY, JSON.stringify(fx));
  } catch {}
  applyWallpaperEffects(fx);
  window.dispatchEvent(new CustomEvent(wallpaperEffectsChangedEvent, { detail: fx }));
}

export function readAccessibilityExtras(): AccessibilityExtras {
  try {
    const raw = window.localStorage.getItem(ACCESSIBILITY_EXTRAS_KEY);
    const parsed = raw ? (JSON.parse(raw) as Partial<AccessibilityExtras>) : {};
    return {
      contrastPercent:
        typeof parsed.contrastPercent === "number"
          ? Math.min(130, Math.max(70, parsed.contrastPercent))
          : 100,
      animationScalePercent:
        typeof parsed.animationScalePercent === "number"
          ? Math.min(200, Math.max(0, parsed.animationScalePercent))
          : 100,
    };
  } catch {
    return { contrastPercent: 100, animationScalePercent: 100 };
  }
}

export function applyAccessibilityExtras(extras: AccessibilityExtras) {
  const root = document.documentElement;
  if (extras.contrastPercent !== 100) {
    root.style.filter = `contrast(${extras.contrastPercent}%)`;
  } else {
    root.style.removeProperty("filter");
  }
  root.style.setProperty("--misty-anim-scale", `${extras.animationScalePercent / 100}`);
  if (extras.animationScalePercent === 0) {
    root.dataset.reduceMotionOverride = "true";
    delete root.dataset.animScaleActive;
  } else if (extras.animationScalePercent !== 100) {
    delete root.dataset.reduceMotionOverride;
    root.dataset.animScaleActive = "true";
  } else {
    delete root.dataset.reduceMotionOverride;
    delete root.dataset.animScaleActive;
  }
}

export function writeAccessibilityExtras(extras: AccessibilityExtras) {
  try {
    window.localStorage.setItem(ACCESSIBILITY_EXTRAS_KEY, JSON.stringify(extras));
  } catch {}
  applyAccessibilityExtras(extras);
}

if (typeof document !== "undefined") {
  applyDensityPreset(readDensityPreset());
  applyWallpaperEffects(readWallpaperEffects());
  applyAccessibilityExtras(readAccessibilityExtras());
}
