import { useState } from "react";
import { createUiMemory, useCollectionView, type CollectionSortDirection } from "@misty-ui/desktop";
import type { ArtifactSortOrder } from "@/features/spaces/artifacts/artifactKinds";

export type Show = "all" | "private" | "shared";
export type Section = "recent" | "artifacts";

export const ALL = "all";

const detailsMemory = createUiMemory<boolean>({
  scope: "library-details",
  normalize: (stored) => (typeof stored === "boolean" ? stored : undefined),
});

export function useHomeView() {
  const [show, setShow] = useState<Show>("all");
  const [view, setView] = useCollectionView("library-home", "list");
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState<string[]>([]);
  const [updated, setUpdated] = useState(ALL);
  const [order, setOrder] = useState<ArtifactSortOrder>("updated");
  const [direction, setDirection] = useState<CollectionSortDirection>("asc");
  const [selection, setSelection] = useState<{ ids: string[]; section: Section }>({
    ids: [],
    section: "artifacts",
  });
  const detailsShown = detailsMemory.useEntry("shown") ?? false;
  const setDetailsShown = (shown: boolean) => detailsMemory.set("shown", shown);
  const setPicked = (id: string | null, section: Section = "artifacts") =>
    setSelection({ ids: id ? [id] : [], section });
  const setSelectedIds = (ids: string[], section: Section = "artifacts") =>
    setSelection({ ids, section });
  return {
    show,
    setShow,
    view,
    setView,
    query,
    setQuery,
    kindFilter,
    setKindFilter,
    updated,
    setUpdated,
    order,
    setOrder,
    direction,
    setDirection,
    selection,
    selectedIds: selection.ids,
    picked: selection.ids[selection.ids.length - 1] ?? null,
    setPicked,
    setSelectedIds,
    detailsShown,
    setDetailsShown,
  };
}
export type HomeView = ReturnType<typeof useHomeView>;
