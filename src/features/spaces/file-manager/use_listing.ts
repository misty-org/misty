import { useEffect, useState } from "react";
import { create } from "zustand";
import {
  disk,
  fileEvents,
  onFilesEvent,
  sourcesApi,
  type ContentHit,
  type IndexStatus,
  type SearchNarrow,
} from "@/features/files";
import { messageOf } from "./format";
import { diskItem, sourceItem, type FileItem, type FilesPlace } from "./model";

export type SearchState =
  | { status: "loading" }
  | { status: "failed"; message: string }
  | { status: "ready"; items: FileItem[] };

const useIndexStore = create<{ status: IndexStatus }>(() => ({
  status: { state: "off", files: 0 },
}));

let followers = 0;
let stopIndex: (() => void) | null = null;

function followIndex() {
  followers += 1;
  if (followers === 1) {
    void disk.indexStatus().then(
      (status) => useIndexStore.setState({ status }),
      () => undefined,
    );
    stopIndex = onFilesEvent<IndexStatus>(fileEvents.index, (status) =>
      useIndexStore.setState({ status }),
    );
  }
  return () => {
    followers -= 1;
    if (followers === 0) {
      stopIndex?.();
      stopIndex = null;
    }
  };
}

export function useIndexStatus(on: boolean): IndexStatus {
  useEffect(() => (on ? followIndex() : undefined), [on]);
  return useIndexStore((store) => store.status);
}

const SEARCH_LIMIT = 500;
const SEARCH_WAIT_MS = 200;

function hitItem(hit: ContentHit): FileItem {
  const item =
    hit.item.kind === "disk"
      ? diskItem(hit.item.entry)
      : sourceItem(hit.item.source, hit.item.stat, hit.item.writable);
  return { ...item, found: { snippet: hit.snippet, atMs: hit.atMs } };
}

function joined(names: FileItem[], said: FileItem[]): FileItem[] {
  const byId = new Map(said.map((item) => [item.id, item]));
  const named = names.map((item) => {
    const hit = byId.get(item.id);
    return hit ? { ...item, found: hit.found } : item;
  });
  const shown = new Set(named.map((item) => item.id));
  const rest: FileItem[] = [];
  for (const item of said) {
    if (shown.has(item.id)) continue;
    shown.add(item.id);
    rest.push(item);
  }
  return [...named, ...rest];
}

export function useIndexSearch(
  place: FilesPlace,
  query: string,
  index: IndexStatus,
  everywhere = false,
  meaning = false,
  narrow?: SearchNarrow,
): SearchState | null {
  const narrowKey = narrow ? JSON.stringify(narrow) : "";
  const needle = query.trim();
  const scope = place.kind === "disk" ? place.path : null;
  const inPlace = place.kind === "source" && !place.photos && !everywhere ? place : null;
  const usable = Boolean(needle && (everywhere || (scope && index.state === "ready") || inPlace));
  const placeKey = inPlace ? `${inPlace.source}:${inPlace.path}` : "";
  const [state, setState] = useState<SearchState>({ status: "loading" });
  useEffect(() => {
    if (!usable) return;
    let live = true;
    setState({ status: "loading" });
    const timer = setTimeout(() => {
      const names =
        everywhere && index.state === "ready"
          ? disk.search(needle, null, SEARCH_LIMIT, narrow)
          : scope && !everywhere
            ? disk.search(needle, scope, SEARCH_LIMIT, narrow)
            : Promise.resolve([]);
      const said = sourcesApi
        .search(
          needle,
          everywhere
            ? {}
            : inPlace
              ? { source: inPlace.source, path: inPlace.path }
              : { folder: scope ?? undefined },
          SEARCH_LIMIT,
        )
        .catch(() => [] as ContentHit[]);
      const meant = meaning
        ? sourcesApi
            .meaning(needle, inPlace ? inPlace.source : null, SEARCH_LIMIT)
            .catch(() => [] as ContentHit[])
        : Promise.resolve([] as ContentHit[]);
      void Promise.all([names, said, meant]).then(
        ([entries, hits, close]) =>
          live &&
          setState({
            status: "ready",
            items: joined(entries.map(diskItem), [...close, ...hits].map(hitItem)),
          }),
        (cause) =>
          live &&
          messageOf(cause, "") !== "superseded" &&
          setState({ status: "failed", message: messageOf(cause, "Search couldn't run.") }),
      );
    }, SEARCH_WAIT_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [usable, needle, scope, placeKey, everywhere, meaning, narrowKey]);
  return usable ? state : null;
}
