import { numberSetting, stringSetting } from "@/features/settings/settings_values";
import type { BrowserBounds, BrowserTheme } from "@/features/app-windows";

export const VIEWPORT_MIN_EDGE = 240;
export const VIEWPORT_MAX_EDGE = 3840;

export const viewportPresets = [
  { id: "laptop", label: "Laptop", width: 1366, height: 768 },
  { id: "desktop", label: "Desktop", width: 1920, height: 1080 },
  { id: "iphone-se", label: "iPhone SE", width: 375, height: 667 },
  { id: "iphone-xr", label: "iPhone XR", width: 414, height: 896 },
  { id: "iphone-12-pro", label: "iPhone 12 Pro", width: 390, height: 844 },
  { id: "iphone-14-pro-max", label: "iPhone 14 Pro Max", width: 430, height: 932 },
  { id: "pixel-7", label: "Pixel 7", width: 412, height: 915 },
  { id: "samsung-galaxy-s8-plus", label: "Samsung Galaxy S8+", width: 360, height: 740 },
  { id: "samsung-galaxy-s20-ultra", label: "Samsung Galaxy S20 Ultra", width: 412, height: 915 },
  { id: "ipad-mini", label: "iPad Mini", width: 768, height: 1024 },
  { id: "ipad-air", label: "iPad Air", width: 820, height: 1180 },
  { id: "ipad-pro", label: "iPad Pro", width: 1024, height: 1366 },
  { id: "surface-pro-7", label: "Surface Pro 7", width: 912, height: 1368 },
  { id: "surface-duo", label: "Surface Duo", width: 540, height: 720 },
  { id: "galaxy-z-fold-5", label: "Galaxy Z Fold 5", width: 344, height: 882 },
  { id: "asus-zenbook-fold", label: "Asus Zenbook Fold", width: 853, height: 1280 },
  { id: "samsung-galaxy-a51-71", label: "Samsung Galaxy A51/71", width: 412, height: 914 },
  { id: "nest-hub", label: "Nest Hub", width: 1024, height: 600 },
  { id: "nest-hub-max", label: "Nest Hub Max", width: 1280, height: 800 },
] as const;

export const viewportScaleOptions = [50, 75, 90, 100, 125, 150, 200] as const;

export const clampViewportEdge = (value: number) =>
  Math.max(VIEWPORT_MIN_EDGE, Math.min(VIEWPORT_MAX_EDGE, Math.round(value)));

export const viewportPresetById = (id?: string) =>
  viewportPresets.find((preset) => preset.id === id);

export const viewportPresetForDimensions = (width: number, height: number) =>
  viewportPresets.find(
    (preset) =>
      (preset.width === width && preset.height === height) ||
      (preset.width === height && preset.height === width),
  );

export type PagePresentation = NonNullable<BrowserBounds["presentation"]> & {
  scale?: number;
};

export const viewportOptions = [
  { value: "fill", label: "Fit pane" },
  ...viewportPresets.map(({ id, label, width, height }) => ({
    value: id,
    label: label + " (" + width + " × " + height + ")",
  })),
];

const zoomSteps = [25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];
export const zoomOptions = zoomSteps.map((value) => ({ value: String(value), label: value + "%" }));
export const appearanceOptions = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

export const pageZoom = (zoom: number) => (zoomSteps.includes(zoom) ? zoom : 100);
export const pageAppearance = (value: string): BrowserTheme =>
  value === "dark" || value === "light" ? value : "system";
export const pageViewport = (value: string) =>
  viewportPresets.find(({ id }) => value === id)?.id ?? "fill";

export function defaultDisplay(document: Record<string, unknown>) {
  return {
    zoom: pageZoom(numberSetting(document, "general", "browser_page_zoom", 100)),
    appearance: pageAppearance(
      stringSetting(document, "general", "browser_page_appearance", "system"),
    ),
    viewport: pageViewport(stringSetting(document, "general", "browser_page_viewport", "fill")),
  };
}

export type DisplayPreferences = ReturnType<typeof defaultDisplay>;
export function presentationFor({
  zoom,
  viewport,
  appearance,
}: DisplayPreferences): NonNullable<BrowserBounds["presentation"]> {
  const preset = viewportPresets.find(({ id }) => id === viewport);
  return {
    zoom,
    appearance,
    ...(preset && { viewport: [preset.width, preset.height] as [number, number] }),
  };
}

export function pageOrigin(url: string) {
  try {
    const location = new URL(url);
    if (
      (location.protocol === "https:" || location.protocol === "http:") &&
      !location.username &&
      !location.password
    )
      return location.origin;
  } catch {
    // Empty tab or navigation in progress.
  }
}
