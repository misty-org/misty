import { useEffect, useState } from "react";
import { create } from "zustand";
import {
  disk,
  fileEvents,
  onFilesEvent,
  sourcesAPI,
  sourcesEvent,
  type FinderTag,
  type FreeSpace,
  type Places,
  type SourcePlaces,
} from "@/features/file-access";

interface PlacesStore {
  places: Places | null;
  sourcePlaces: SourcePlaces | null;
  tags: FinderTag[];
  starred: ReadonlySet<string>;
}

export const usePlacesStore = create<PlacesStore>(() => ({
  places: null,
  sourcePlaces: null,
  tags: [],
  starred: new Set(),
}));

let loaded = false;
let following = false;

function loadDrives() {
  void disk.places().then(
    (places) => usePlacesStore.setState({ places }),
    () => undefined,
  );
}

function loadSources() {
  void sourcesAPI.places().then(
    (sourcePlaces) => usePlacesStore.setState({ sourcePlaces }),
    () => undefined,
  );
}

export function refreshPlaces() {
  if (!loaded) return;
  loadDrives();
  void Promise.all([disk.tags(), sourcesAPI.tagNames().catch(() => [])]).then(
    ([local, elsewhere]) =>
      usePlacesStore.setState({
        tags: [
          ...local,
          ...elsewhere.filter((tag) => !local.some((other) => other.name === tag.name)),
        ],
      }),
    () => undefined,
  );
  void disk.starred().then(
    (entries) => usePlacesStore.setState({ starred: new Set(entries.map((entry) => entry.path)) }),
    () => undefined,
  );
}

export function useLoadPlaces() {
  useEffect(() => {
    loaded = true;
    refreshPlaces();
    loadSources();
    if (following) return;
    following = true;
    const reload = () => {
      loadDrives();
      loadSources();
    };
    onFilesEvent(sourcesEvent, reload);
    onFilesEvent(fileEvents.drives, reload);
    // Only macOS tells Misty when a drive comes or goes, so the others look again on focus.
    window.addEventListener("focus", reload);
  }, []);
}

export function useFreeSpace(folder: string | undefined, revision: number) {
  const [free, setFree] = useState<FreeSpace | null>(null);
  useEffect(() => {
    if (!folder) return setFree(null);
    let live = true;
    void disk.freeSpace(folder).then(
      (next) => live && setFree(next),
      () => live && setFree(null),
    );
    return () => {
      live = false;
    };
  }, [folder, revision]);
  return free;
}
