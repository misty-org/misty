import { useEffect } from "react";
import { create } from "zustand";
import type { OpenPage } from "@misty/agent-kit/runs/openPage";
import type { FileItem } from "./model";
import type { PaneAPI } from "./paneContext";
import { placeName } from "./sidebar/PlaceIcon";
import { usePlacesStore } from "./sidebar/useFilesPlaces";

const mostNamed = 50;

/** The pane the person works in. Null until Files is open. */
const useOpenPane = create<{ pane: PaneAPI | null; label: string }>(() => ({
  pane: null,
  label: "Files",
}));

const nameOfPlace = (pane: PaneAPI) => {
  const { places } = usePlacesStore.getState();
  return placeName(pane.store.getState().place, places, null);
};

function labelOf(pane: PaneAPI): string {
  const picked = pane.store.getState().selected.size;
  return picked ? `${nameOfPlace(pane)}, ${picked} selected` : nameOfPlace(pane);
}

/** Keeps track of what Files shows, for the agents beside it. */
export function useFollowOpenPane(pane: PaneAPI) {
  useEffect(() => {
    const follow = () => useOpenPane.setState({ pane, label: labelOf(pane) });
    follow();
    const stops = [pane.store.subscribe(follow), usePlacesStore.subscribe(follow)];
    return () => {
      for (const stop of stops) stop();
      if (useOpenPane.getState().pane === pane)
        useOpenPane.setState({ pane: null, label: "Files" });
    };
  }, [pane]);
}

export const useOpenFilesPlace = () => useOpenPane((state) => state.label);

function whereIs({ name, source }: FileItem): string {
  if (source.kind === "disk") return source.entry.path;
  if (source.kind === "trash") return `${name} (in the Trash, was at ${source.item.originalPath})`;
  return source.stat.path || name;
}

function listed(items: readonly FileItem[]): string {
  const lines = items
    .slice(0, mostNamed)
    .map((item) => `- ${whereIs(item)}${item.folder ? " (folder)" : ""}`);
  if (items.length > mostNamed) lines.push(`- and ${items.length - mostNamed} more`);
  return lines.join("\n");
}

/** The open folder, what is selected in it and what it lists. Names only, never what is in a file. */
export function readOpenFilesPlace(): OpenPage {
  const { pane } = useOpenPane.getState();
  if (!pane) return { name: "Files", facts: [] };
  const { place, selected, query } = pane.store.getState();
  const shown = pane.shown.current;
  const picked = [...selected].flatMap((id) => shown.get(id) ?? []);
  const facts = [
    place.kind === "disk"
      ? { label: "Open folder", value: place.path }
      : { label: "Open place", value: nameOfPlace(pane) },
  ];
  if (place.kind === "source")
    facts.push({
      label: "Where it is",
      value: `Online storage, at ${place.path || "/"}. Its files are not on this computer.`,
    });
  if (query.trim()) facts.push({ label: "Searching for", value: query.trim() });
  if (picked.length) facts.push({ label: "Selected", value: listed(picked) });
  if (shown.size) facts.push({ label: "In view", value: listed([...shown.values()]) });
  return { name: "Files", facts };
}
