import { useEffect, useState } from "react";
import { create } from "zustand";
import {
  disk,
  onFilesEvent,
  sourcesAPI,
  sourcesEvent,
  type FinderTag,
  type FreeSpace,
  type Places,
  type SourcePlaces,
} from "@/features/files";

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
let followingSources = false;

function loadSources() {
  void sourcesAPI.places().then(
    (sourcePlaces) => usePlacesStore.setState({ sourcePlaces }),
    () => undefined,
  );
}

export function refreshPlaces() {
  if (!loaded) return;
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

export function useLoadPlaces(granted: boolean) {
  useEffect(() => {
    if (!granted) return;
    loaded = true;
    void disk.places().then(
      (places) => usePlacesStore.setState({ places }),
      () => undefined,
    );
    refreshPlaces();
    loadSources();
    if (!followingSources) {
      followingSources = true;
      onFilesEvent(sourcesEvent, loadSources);
    }
  }, [granted]);
}

export function useFreeSpace(folder: string | undefined, granted: boolean, revision: number) {
  const [free, setFree] = useState<FreeSpace | null>(null);
  useEffect(() => {
    if (!folder || !granted) return setFree(null);
    let live = true;
    void disk.freeSpace(folder).then(
      (next) => live && setFree(next),
      () => live && setFree(null),
    );
    return () => {
      live = false;
    };
  }, [folder, granted, revision]);
  return free;
}
