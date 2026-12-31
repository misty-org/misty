import { useCallback } from "react";
import { createUiMemory, type CollectionZoom } from "@misty-ui/desktop";
import type { FilesSort } from "@/features/file-manager/store/arrangeRules";

export type { FilesSort } from "@/features/file-manager/store/arrangeRules";

export type FilesView = "list" | "grid" | "columns";

interface FilesChoices {
  view?: FilesView;
  hidden?: boolean;
  inspector?: boolean;
  zoom?: CollectionZoom;
  folded?: string[];
  sort?: FilesSort;
  /** They know that what goes to the Trash comes back only in Finder. */
  finderTrash?: boolean;
}

const sortKeys = new Set(["name", "modified", "size", "kind", "tags", "added"]);

const filesMemory = createUiMemory<FilesChoices>({
  scope: "files-browser",
  normalize: (stored) => {
    if (!stored || typeof stored !== "object") return undefined;
    const saved = stored as Record<string, unknown>;
    return {
      view:
        saved.view === "grid" || saved.view === "list" || saved.view === "columns"
          ? saved.view
          : undefined,
      hidden: saved.hidden === true,
      inspector: typeof saved.inspector === "boolean" ? saved.inspector : undefined,
      zoom: saved.zoom === 0 || saved.zoom === 1 || saved.zoom === 2 ? saved.zoom : undefined,
      folded: Array.isArray(saved.folded)
        ? saved.folded.filter((key): key is string => typeof key === "string")
        : undefined,
      sort:
        saved.sort && typeof saved.sort === "object" && sortKeys.has((saved.sort as FilesSort).key)
          ? {
              key: (saved.sort as FilesSort).key,
              descending: (saved.sort as FilesSort).descending === true,
            }
          : undefined,
      finderTrash: saved.finderTrash === true,
    };
  },
});

const memoryKey = "page";

export const finderTrash = {
  accepted: () => filesMemory.get(memoryKey)?.finderTrash === true,
  accept: () => filesMemory.set(memoryKey, (now) => ({ ...now, finderTrash: true })),
};

export function useFilesChoices() {
  const remembered = filesMemory.useEntry(memoryKey);
  const view: FilesView = remembered?.view ?? "list";
  const hidden = remembered?.hidden === true;
  const setView = useCallback(
    (next: FilesView) => filesMemory.set(memoryKey, (now) => ({ ...now, view: next })),
    [],
  );
  const toggleHidden = useCallback(
    () => filesMemory.set(memoryKey, (now) => ({ ...now, hidden: !now?.hidden })),
    [],
  );
  const info = remembered?.inspector ?? true;
  const zoom: CollectionZoom = remembered?.zoom ?? 1;
  const folded = remembered?.folded ?? [];
  const setInfo = useCallback(
    (next: boolean | ((on: boolean) => boolean)) =>
      filesMemory.set(memoryKey, (now) => {
        const was = now?.inspector ?? true;
        return { ...now, inspector: typeof next === "function" ? next(was) : next };
      }),
    [],
  );
  const setZoom = useCallback(
    (next: CollectionZoom) => filesMemory.set(memoryKey, (now) => ({ ...now, zoom: next })),
    [],
  );
  const setFolded = useCallback(
    (section: string, fold: boolean) =>
      filesMemory.set(memoryKey, (now) => {
        const rest = (now?.folded ?? []).filter((key) => key !== section);
        return { ...now, folded: fold ? [...rest, section] : rest };
      }),
    [],
  );

  const setSort = useCallback(
    (next: FilesSort | undefined) => filesMemory.set(memoryKey, (now) => ({ ...now, sort: next })),
    [],
  );
  return {
    view,
    setView,
    hidden,
    toggleHidden,
    info,
    setInfo,
    zoom,
    setZoom,
    folded,
    setFolded,
    sort: remembered?.sort,
    setSort,
  };
}
