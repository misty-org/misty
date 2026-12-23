import { createDeviceSetting } from "@/shared/lib/device_setting";
import type { FilesPlace } from "@/features/file-manager/model";
import { EVEN_SPLIT, type TabsState } from "./tabs_store";

/** What is kept between runs: only where each tab was, never what was in it. */
export interface SavedTabs {
  sides: { places: FilesPlace[]; open: number }[];
  active: number;
  split: number;
}

const MOST_TABS = 100;
const plain = new Set(["recent", "starred", "screenshots", "videos", "map", "trash"]);
const isText = (value: unknown): value is string => typeof value === "string";
const isIndex = (value: unknown): value is number => Number.isInteger(value) && Number(value) >= 0;

function placeOf(stored: unknown): FilesPlace | null {
  if (!stored || typeof stored !== "object") return null;
  const { kind, path, id, name, color, source, writable, photos, device } = stored as Record<
    string,
    unknown
  >;
  if (isText(kind) && plain.has(kind)) return { kind } as FilesPlace;
  if (kind === "disk" && isText(path) && path) return { kind, path };
  if (kind === "album" && isText(id) && isText(name)) return { kind, id, name };
  if (kind === "tag" && isText(name) && typeof color === "number") return { kind, name, color };
  if (kind === "source" && isText(source) && isText(name) && isText(path))
    return {
      kind,
      source,
      name,
      path,
      writable: writable === true,
      ...(photos === true ? { photos } : {}),
    };
  if (kind === "computer" && isText(device) && device && isText(name) && isText(path))
    return { kind, device, name, path };
  return null;
}

export function readSavedTabs(stored: unknown): SavedTabs | null {
  if (!stored || typeof stored !== "object") return null;
  const { sides, active, split } = stored as Record<string, unknown>;
  if (!Array.isArray(sides)) return null;
  const kept = sides.slice(0, 2).flatMap((side: unknown) => {
    const { places, open } = (side ?? {}) as Record<string, unknown>;
    if (!Array.isArray(places)) return [];
    const good = places.slice(0, MOST_TABS).flatMap((place) => placeOf(place) ?? []);
    return good.length
      ? [{ places: good, open: isIndex(open) && open < good.length ? open : 0 }]
      : [];
  });
  if (!kept.length) return null;
  return {
    sides: kept,
    active: isIndex(active) && active < kept.length ? active : 0,
    split: typeof split === "number" && split >= 10 && split <= 90 ? split : EVEN_SPLIT,
  };
}

export const savedTabsOf = ({ sides, active, split }: TabsState): SavedTabs => ({
  sides: sides.map((side) => ({
    places: side.tabs.map((tab) => tab.place),
    open: Math.max(
      0,
      side.tabs.findIndex((tab) => tab.id === side.open),
    ),
  })),
  active: Math.max(
    0,
    sides.findIndex((side) => side.id === active),
  ),
  split,
});

export const useSavedTabs = createDeviceSetting<SavedTabs | null>({
  scope: "files-tabs",
  defaults: null,
  normalize: readSavedTabs,
});
