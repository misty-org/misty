import { useAppThemeStore, type ResolvedAppTheme } from "./use_app_theme_store";
import { appThemeChangedEvent, applyNamedThemeForMode } from "./theme_catalog";

export { appThemeChangedEvent };

export type AppThemeMode = "system" | ResolvedAppTheme;

type AppThemeSnapshot = {
  themeId: string;
  mode: ResolvedAppTheme;
};

let current = snapshotFor("dark");

export function appThemeSnapshot(): AppThemeSnapshot {
  return current;
}

function resolveAppTheme(mode: AppThemeMode): ResolvedAppTheme {
  if (mode !== "system") return mode;
  return window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

const themeCacheKey = "misty.device:theme-mode";

export function cachedAppThemeMode(): AppThemeMode | null {
  let mode: string | null = null;
  try {
    mode = window.localStorage.getItem(themeCacheKey);
  } catch {
    return null;
  }
  return mode === "light" || mode === "dark" || mode === "system" ? mode : null;
}

export function applyCachedAppTheme(): void {
  const mode = cachedAppThemeMode();
  if (mode) applyAppTheme(mode);
}

export function applyAppTheme(mode: AppThemeMode): AppThemeSnapshot {
  try {
    window.localStorage.setItem(themeCacheKey, mode);
  } catch {}
  const resolved = resolveAppTheme(mode);
  const changed = current.mode !== resolved;
  current = snapshotFor(resolved);
  applySnapshot(current);
  if (changed) window.dispatchEvent(new Event(appThemeChangedEvent));
  return current;
}

function snapshotFor(mode: ResolvedAppTheme): AppThemeSnapshot {
  return { themeId: `misty-${mode}`, mode };
}

export function themeSurfaceColor(): string {
  return getComputedStyle(document.documentElement).getPropertyValue("--misty-theme-bg").trim();
}

function applySnapshot(snapshot: AppThemeSnapshot): void {
  const root = document.documentElement;
  const light = snapshot.mode === "light";
  root.dataset.theme = snapshot.mode;
  root.dataset.themeMode = snapshot.mode;
  root.dataset.mistyTheme = snapshot.themeId;
  root.classList.toggle("dark", !light);
  root.style.colorScheme = snapshot.mode;
  applyNamedThemeForMode(snapshot.mode, { notify: false });
  useAppThemeStore.getState().setResolvedTheme(snapshot.mode);
}
