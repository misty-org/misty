import { useCallback, useMemo } from "react";
import type { EditorDockAreas, EditorDockSide, EditorDockSizes } from "@misty/ui";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { browserAvailable } from "@/shared/platform/os";

export type EditorBlockId =
  | "files"
  | "changes"
  | "history"
  | "problems"
  | "terminal"
  | "browser"
  | "simulator"
  | "agent";

export type EditorLayoutPresetName =
  | "Editor only"
  | "With agent"
  | "Review"
  | "Git"
  | "Everything";

export interface EditorWorkspaceLayout {
  areas: EditorDockAreas<EditorBlockId>;
  sizes: EditorDockSizes;
  lastSide: Record<EditorBlockId, EditorDockSide>;
  splitCode: boolean;
}

const VALID_BLOCKS = new Set<EditorBlockId>([
  "files",
  "changes",
  "history",
  "problems",
  "terminal",
  "browser",
  "simulator",
  "agent",
]);

const VALID_SIDES: readonly EditorDockSide[] = ["left", "right", "top", "bottom"];

const EMPTY_AREAS: EditorDockAreas<EditorBlockId> = {
  left: [],
  right: [],
  top: [],
  bottom: [],
};

export const EDITOR_LAYOUT_PRESETS: Record<
  EditorLayoutPresetName,
  EditorDockAreas<EditorBlockId>
> = {
  "Editor only": EMPTY_AREAS,
  "With agent": { ...EMPTY_AREAS, right: ["agent"] },
  Review: { ...EMPTY_AREAS, left: ["changes"], right: ["agent"] },
  Git: { ...EMPTY_AREAS, left: ["changes"], top: ["history"] },
  Everything: {
    left: ["files", "changes"],
    right: ["agent"],
    top: [],
    bottom: ["terminal"],
  },
};

export const DEFAULT_EDITOR_LAST_SIDE: Record<EditorBlockId, EditorDockSide> = {
  files: "left",
  changes: "left",
  history: "top",
  problems: "bottom",
  terminal: "bottom",
  browser: "right",
  simulator: "right",
  agent: "right",
};

export const DEFAULT_EDITOR_SIZES: EditorDockSizes = {
  left: 18,
  right: 27,
  top: 34,
  bottom: 28,
  areas: { left: [44, 56] },
};

export function createDefaultEditorLayout(): EditorWorkspaceLayout {
  return {
    areas: cloneAreas(EDITOR_LAYOUT_PRESETS.Everything),
    sizes: { ...DEFAULT_EDITOR_SIZES, areas: { ...DEFAULT_EDITOR_SIZES.areas } },
    lastSide: { ...DEFAULT_EDITOR_LAST_SIDE },
    splitCode: false,
  };
}

function cloneAreas(areas: EditorDockAreas<EditorBlockId>): EditorDockAreas<EditorBlockId> {
  return {
    left: [...areas.left],
    right: [...areas.right],
    top: [...areas.top],
    bottom: [...areas.bottom],
  };
}

function isBlockId(value: unknown): value is EditorBlockId {
  return typeof value === "string" && VALID_BLOCKS.has(value as EditorBlockId);
}

function isSide(value: unknown): value is EditorDockSide {
  return typeof value === "string" && VALID_SIDES.includes(value as EditorDockSide);
}

function sanitizeAreas(raw: unknown): EditorDockAreas<EditorBlockId> | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const obj = raw as Record<string, unknown>;
  const seen = new Set<EditorBlockId>();
  const allowBrowser = browserAvailable();
  const pick = (side: EditorDockSide): EditorBlockId[] => {
    const list = obj[side];
    if (!Array.isArray(list)) return [];
    const out: EditorBlockId[] = [];
    for (const item of list) {
      if (!isBlockId(item)) continue;
      if (item === "browser" && !allowBrowser) continue;
      if (seen.has(item)) continue;
      seen.add(item);
      out.push(item);
    }
    return out;
  };
  return {
    left: pick("left"),
    right: pick("right"),
    top: pick("top"),
    bottom: pick("bottom"),
  };
}

function sanitizeSizes(raw: unknown): EditorDockSizes {
  if (!raw || typeof raw !== "object") return { ...DEFAULT_EDITOR_SIZES };
  const obj = raw as Record<string, unknown>;
  const clamp = (value: unknown) =>
    typeof value === "number" && Number.isFinite(value) && value >= 10 && value <= 75
      ? value
      : undefined;
  const areasRaw = obj.areas && typeof obj.areas === "object" ? (obj.areas as Record<string, unknown>) : {};
  const areas: Partial<Record<EditorDockSide, number[]>> = {};
  for (const side of VALID_SIDES) {
    const list = areasRaw[side];
    if (Array.isArray(list) && list.every((n) => typeof n === "number" && Number.isFinite(n) && n > 0)) {
      areas[side] = list as number[];
    }
  }
  return {
    left: clamp(obj.left) ?? DEFAULT_EDITOR_SIZES.left,
    right: clamp(obj.right) ?? DEFAULT_EDITOR_SIZES.right,
    top: clamp(obj.top) ?? DEFAULT_EDITOR_SIZES.top,
    bottom: clamp(obj.bottom) ?? DEFAULT_EDITOR_SIZES.bottom,
    areas,
  };
}

function normalizeLayout(raw: unknown): EditorWorkspaceLayout | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const obj = raw as Record<string, unknown>;
  const areas = sanitizeAreas(obj.areas);
  if (!areas) return undefined;
  const lastSide: Record<EditorBlockId, EditorDockSide> = { ...DEFAULT_EDITOR_LAST_SIDE };
  if (obj.lastSide && typeof obj.lastSide === "object") {
    const map = obj.lastSide as Record<string, unknown>;
    for (const id of VALID_BLOCKS) {
      if (isSide(map[id])) lastSide[id] = map[id];
    }
  }
  return {
    areas,
    sizes: sanitizeSizes(obj.sizes),
    lastSide,
    splitCode: typeof obj.splitCode === "boolean" ? obj.splitCode : false,
  };
}

const layoutStore = createDeviceSettingMap<EditorWorkspaceLayout>({
  scope: "shell.editor-layout.v1",
  normalize: normalizeLayout,
});

export function editorLayoutKey(scope: string, workspaceId: string): string {
  return JSON.stringify([scope, workspaceId]);
}

export function blockSideOf(
  areas: EditorDockAreas<EditorBlockId>,
  block: EditorBlockId,
): EditorDockSide | undefined {
  for (const side of VALID_SIDES) {
    if (areas[side].includes(block)) return side;
  }
  return undefined;
}

export function removeBlockFromAreas(
  areas: EditorDockAreas<EditorBlockId>,
  block: EditorBlockId,
): EditorDockAreas<EditorBlockId> {
  return {
    left: areas.left.filter((id) => id !== block),
    right: areas.right.filter((id) => id !== block),
    top: areas.top.filter((id) => id !== block),
    bottom: areas.bottom.filter((id) => id !== block),
  };
}

export function moveBlockInAreas(
  areas: EditorDockAreas<EditorBlockId>,
  block: EditorBlockId,
  side: EditorDockSide,
  target?: EditorBlockId,
  before = false,
): EditorDockAreas<EditorBlockId> {
  const cleaned = removeBlockFromAreas(areas, block);
  const nextList = [...cleaned[side]];
  const index = target ? nextList.indexOf(target) + (before ? 0 : 1) : nextList.length;
  nextList.splice(Math.max(0, index), 0, block);
  return { ...cleaned, [side]: nextList };
}

export function matchingPresetName(
  areas: EditorDockAreas<EditorBlockId>,
): EditorLayoutPresetName | null {
  const sameList = (a: readonly EditorBlockId[], b: readonly EditorBlockId[]) =>
    a.length === b.length && a.every((item, idx) => item === b[idx]);
  for (const name of Object.keys(EDITOR_LAYOUT_PRESETS) as EditorLayoutPresetName[]) {
    const preset = EDITOR_LAYOUT_PRESETS[name];
    if (VALID_SIDES.every((side) => sameList(areas[side], preset[side]))) return name;
  }
  return null;
}

export function useEditorWorkspaceLayout(scope: string, workspaceId: string) {
  const key = editorLayoutKey(scope, workspaceId);
  const saved = layoutStore.useEntry(key);
  const layout = useMemo(() => saved ?? createDefaultEditorLayout(), [saved]);

  const update = useCallback(
    (updater: (current: EditorWorkspaceLayout) => EditorWorkspaceLayout) => {
      layoutStore.set(key, (prev) => updater(prev ?? createDefaultEditorLayout()));
    },
    [key],
  );

  const moveBlock = useCallback(
    (block: EditorBlockId, side: EditorDockSide, target?: EditorBlockId, before = false) => {
      if (block === "browser" && !browserAvailable()) return;
      update((current) => ({
        ...current,
        areas: moveBlockInAreas(current.areas, block, side, target, before),
        lastSide: { ...current.lastSide, [block]: side },
      }));
    },
    [update],
  );

  const closeBlock = useCallback(
    (block: EditorBlockId) => {
      update((current) => {
        const wasOn = blockSideOf(current.areas, block);
        return {
          ...current,
          areas: removeBlockFromAreas(current.areas, block),
          lastSide: wasOn ? { ...current.lastSide, [block]: wasOn } : current.lastSide,
        };
      });
    },
    [update],
  );

  const showBlock = useCallback(
    (block: EditorBlockId, preferredSide?: EditorDockSide) => {
      if (block === "browser" && !browserAvailable()) return;
      update((current) => {
        if (blockSideOf(current.areas, block)) return current;
        const side = preferredSide ?? current.lastSide[block] ?? DEFAULT_EDITOR_LAST_SIDE[block];
        return {
          ...current,
          areas: moveBlockInAreas(current.areas, block, side),
          lastSide: { ...current.lastSide, [block]: side },
        };
      });
    },
    [update],
  );

  const toggleBlock = useCallback(
    (block: EditorBlockId) => {
      if (block === "browser" && !browserAvailable()) return;
      update((current) => {
        const currentSide = blockSideOf(current.areas, block);
        if (currentSide) {
          return {
            ...current,
            areas: removeBlockFromAreas(current.areas, block),
            lastSide: { ...current.lastSide, [block]: currentSide },
          };
        }
        const side = current.lastSide[block] ?? DEFAULT_EDITOR_LAST_SIDE[block];
        return {
          ...current,
          areas: moveBlockInAreas(current.areas, block, side),
          lastSide: { ...current.lastSide, [block]: side },
        };
      });
    },
    [update],
  );

  const applyPreset = useCallback(
    (preset: EditorLayoutPresetName) => {
      update((current) => {
        const nextAreas = cloneAreas(EDITOR_LAYOUT_PRESETS[preset]);
        const nextLast = { ...current.lastSide };
        for (const side of VALID_SIDES) {
          for (const id of nextAreas[side]) nextLast[id] = side;
        }
        return {
          ...current,
          areas: nextAreas,
          lastSide: nextLast,
        };
      });
    },
    [update],
  );

  const setSizes = useCallback(
    (sizes: EditorDockSizes) => {
      update((current) => ({ ...current, sizes }));
    },
    [update],
  );

  const resetLayout = useCallback(() => {
    layoutStore.set(key, createDefaultEditorLayout());
  }, [key]);

  const toggleSplitCode = useCallback(() => {
    update((current) => ({ ...current, splitCode: !current.splitCode }));
  }, [update]);

  const setSplitCode = useCallback(
    (splitCode: boolean) => {
      update((current) => ({ ...current, splitCode }));
    },
    [update],
  );

  return {
    layout,
    activePreset: matchingPresetName(layout.areas),
    moveBlock,
    closeBlock,
    showBlock,
    toggleBlock,
    applyPreset,
    setSizes,
    resetLayout,
    toggleSplitCode,
    setSplitCode,
  };
}
