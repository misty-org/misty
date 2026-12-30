import { useMemo } from "react";
import { create } from "zustand";
import type { BrowserTheme } from "@/features/app-windows";
import { useSettingsStore } from "@/features/settings";
import {
  clampViewportEdge,
  defaultDisplay,
  pageAppearance,
  viewportPresetById,
  viewportPresetForDimensions,
  viewportScaleOptions,
  type PagePresentation,
} from "@/features/browser/settings/browser_display";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { useBrowserTabs, webTab, type WebTab } from "./browser_tabs";
import { useLivePage } from "./web_pages";

export interface TabViewportState {
  mode: "fit" | "device";
  presetId?: string;
  width: number;
  height: number;
  ratioLocked?: boolean;
  scale?: number | null;
  appearance?: BrowserTheme;
  barOpen?: boolean;
  /** Remember that this tab changed emulation so resetting to Fit clears CEF overrides. */
  touched?: boolean;
}

type SavedViewportRecord = Record<string, TabViewportState>;

const DEFAULT_DEVICE_WIDTH = 390;
const DEFAULT_DEVICE_HEIGHT = 844;

function validScale(value: unknown): number | null {
  if (value === null || value === undefined) return null;
  const num = Number(value);
  return viewportScaleOptions.includes(num as (typeof viewportScaleOptions)[number]) ? num : null;
}

function normalizeEntry(raw: unknown): TabViewportState | undefined {
  const item = raw as Partial<TabViewportState> | null;
  if (!item || typeof item !== "object") return undefined;
  const mode = item.mode === "device" ? "device" : "fit";
  const width =
    typeof item.width === "number" && Number.isFinite(item.width)
      ? clampViewportEdge(item.width)
      : DEFAULT_DEVICE_WIDTH;
  const height =
    typeof item.height === "number" && Number.isFinite(item.height)
      ? clampViewportEdge(item.height)
      : DEFAULT_DEVICE_HEIGHT;
  const preset = typeof item.presetId === "string" ? viewportPresetById(item.presetId) : undefined;
  const appearance =
    typeof item.appearance === "string" ? pageAppearance(item.appearance) : undefined;
  return {
    mode,
    ...(preset ? { presetId: preset.id } : {}),
    width,
    height,
    ...(item.ratioLocked === true ? { ratioLocked: true } : {}),
    ...(validScale(item.scale) !== null ? { scale: validScale(item.scale) } : {}),
    ...(appearance && appearance !== "system" ? { appearance } : {}),
    ...(item.barOpen === true ? { barOpen: true } : {}),
    ...(mode === "device" || (appearance && appearance !== "system") ? { touched: true } : {}),
  };
}

// Keyed by window/account owner and tab id only. Never store URLs here.
const savedViewports = createDeviceSettingMap<SavedViewportRecord>({
  scope: "browser.viewports.v1",
  limit: 40,
  normalize: (raw) => {
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
    const out: SavedViewportRecord = {};
    for (const [id, value] of Object.entries(raw as Record<string, unknown>).slice(0, 120)) {
      const normalized = normalizeEntry(value);
      if (normalized) out[id] = normalized;
    }
    return out;
  },
});

interface BrowserViewportStore {
  owner: string;
  byTab: Record<string, TabViewportState>;
}

export const useBrowserViewportState = create<BrowserViewportStore>(() => ({
  owner: "",
  byTab: {},
}));

function syncOwner(owner: string) {
  if (useBrowserViewportState.getState().owner === owner) return;
  const restored = owner ? (savedViewports.get(owner) ?? {}) : {};
  useBrowserViewportState.setState({ owner, byTab: restored });
}

void savedViewports.ready().then(() => {
  const owner = useBrowserTabs.getState().owner;
  if (!owner) return;
  const saved = savedViewports.get(owner);
  if (!saved) return;
  useBrowserViewportState.setState((state) => ({
    owner,
    byTab: { ...saved, ...state.byTab },
  }));
});

useBrowserTabs.subscribe((state) => {
  syncOwner(state.owner);
  const open = new Set(state.tabs.map((tab) => tab.id));
  const current = useBrowserViewportState.getState();
  const prunedEntries = Object.entries(current.byTab).filter(([id]) => open.has(id));
  if (prunedEntries.length !== Object.keys(current.byTab).length) {
    const next = Object.fromEntries(prunedEntries);
    useBrowserViewportState.setState({ byTab: next });
    persistForOwner(state.owner, next);
  }
});

function persistForOwner(owner: string, byTab: Record<string, TabViewportState>) {
  if (!owner) return;
  const persistable: SavedViewportRecord = {};
  for (const [id, entry] of Object.entries(byTab)) {
    const tab = webTab(id);
    // Private tabs stay in memory only.
    if (!tab || tab.private) continue;
    if (
      entry.mode === "device" ||
      entry.barOpen ||
      (entry.appearance && entry.appearance !== "system")
    ) {
      persistable[id] = entry;
    }
  }
  savedViewports.set(owner, persistable);
}

function updateTabViewport(
  tabId: string,
  updater: (current: TabViewportState) => TabViewportState,
) {
  const owner = useBrowserTabs.getState().owner;
  syncOwner(owner);
  const existing = useBrowserViewportState.getState().byTab[tabId] ?? {
    mode: "fit" as const,
    width: DEFAULT_DEVICE_WIDTH,
    height: DEFAULT_DEVICE_HEIGHT,
  };
  const updated = updater(existing);
  const byTab = { ...useBrowserViewportState.getState().byTab, [tabId]: updated };
  useBrowserViewportState.setState({ owner, byTab });
  persistForOwner(owner, byTab);
}

export function toggleViewportBar(tabId: string) {
  updateTabViewport(tabId, (current) => ({ ...current, barOpen: !current.barOpen }));
}

export function setViewportBarOpen(tabId: string, barOpen: boolean) {
  updateTabViewport(tabId, (current) => ({ ...current, barOpen }));
}

export function selectViewportPreset(tabId: string, presetId: string) {
  if (presetId === "fill") {
    updateTabViewport(tabId, (current) => ({
      ...current,
      mode: "fit",
      presetId: undefined,
      scale: null,
      touched: true,
    }));
    return;
  }
  const preset = viewportPresetById(presetId);
  if (!preset) return;
  updateTabViewport(tabId, (current) => ({
    ...current,
    mode: "device",
    presetId: preset.id,
    width: preset.width,
    height: preset.height,
    barOpen: true,
    touched: true,
  }));
}

export function setViewportDimensions(tabId: string, width: number, height: number) {
  const nextWidth = clampViewportEdge(width);
  const nextHeight = clampViewportEdge(height);
  const matched = viewportPresetForDimensions(nextWidth, nextHeight);
  updateTabViewport(tabId, (current) => ({
    ...current,
    mode: "device",
    presetId: matched?.id,
    width: nextWidth,
    height: nextHeight,
    barOpen: true,
    touched: true,
  }));
}

export function rotateViewport(tabId: string) {
  updateTabViewport(tabId, (current) => {
    const baseWidth = current.mode === "device" ? current.width : DEFAULT_DEVICE_WIDTH;
    const baseHeight = current.mode === "device" ? current.height : DEFAULT_DEVICE_HEIGHT;
    const nextWidth = clampViewportEdge(baseHeight);
    const nextHeight = clampViewportEdge(baseWidth);
    const matched = viewportPresetForDimensions(nextWidth, nextHeight);
    return {
      ...current,
      mode: "device",
      presetId: matched?.id,
      width: nextWidth,
      height: nextHeight,
      barOpen: true,
      touched: true,
    };
  });
}

export function toggleViewportRatioLock(tabId: string) {
  updateTabViewport(tabId, (current) => ({ ...current, ratioLocked: !current.ratioLocked }));
}

export function setViewportScale(tabId: string, scale: number | null) {
  const nextScale = validScale(scale);
  updateTabViewport(tabId, (current) => ({
    ...current,
    scale: nextScale,
    touched: true,
  }));
}

export function setViewportAppearance(tabId: string, appearance: BrowserTheme) {
  updateTabViewport(tabId, (current) => ({
    ...current,
    appearance: pageAppearance(appearance),
    touched: true,
  }));
}

export function resetViewport(tabId: string) {
  updateTabViewport(tabId, (current) => ({
    ...current,
    mode: "fit",
    presetId: undefined,
    scale: null,
    ratioLocked: false,
    appearance: undefined,
    touched: true,
  }));
}

export function useTabViewport(tab?: WebTab) {
  const document = useSettingsStore((state) => state.settings?.document);
  const defaults = useMemo(() => defaultDisplay(document ?? {}), [document]);
  const stored = useBrowserViewportState((state) => (tab ? state.byTab[tab.id] : undefined));
  const live = useLivePage(tab?.id ?? null);

  return useMemo(() => {
    const defaultPreset =
      defaults.viewport !== "fill" ? viewportPresetById(defaults.viewport) : undefined;
    const mode: "fit" | "device" = stored ? stored.mode : defaultPreset ? "device" : "fit";
    const width = stored ? stored.width : (defaultPreset?.width ?? DEFAULT_DEVICE_WIDTH);
    const height = stored ? stored.height : (defaultPreset?.height ?? DEFAULT_DEVICE_HEIGHT);
    const preset =
      mode === "device"
        ? (viewportPresetById(stored?.presetId) ?? viewportPresetForDimensions(width, height))
        : undefined;
    const scale = stored?.scale ?? null;
    const ratioLocked = stored?.ratioLocked === true;
    const appearance: BrowserTheme = stored?.appearance ?? defaults.appearance;
    const barOpen = stored?.barOpen === true;
    const touched = stored?.touched === true || Boolean(defaultPreset) || appearance !== "system";
    const hasOverride = mode === "device" || scale !== null || appearance !== defaults.appearance;
    const zoom = Math.round((live.zoom || 1) * 100);

    const presentation: PagePresentation | undefined = touched
      ? {
          zoom,
          appearance,
          ...(mode === "device" ? { viewport: [width, height] as [number, number] } : {}),
          ...(mode === "device" && scale !== null ? { scale } : {}),
        }
      : undefined;

    return {
      mode,
      width,
      height,
      preset,
      scale,
      ratioLocked,
      appearance,
      barOpen,
      hasOverride,
      presentation,
    };
  }, [defaults, live.zoom, stored]);
}
