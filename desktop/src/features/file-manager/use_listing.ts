import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import {
  computerFiles,
  disk,
  fileEvents,
  onFilesEvent,
  sourcesAPI,
  type ContentHit,
  type IndexStatus,
  type SearchNarrow,
} from "@/features/files";
import { endedEarly, searchFolder } from "./folder_search";
import { messageOf } from "./format";
import { computerItem, diskItem, sourceItem, type FileItem, type FilesPlace } from "./model";
import { searchInTurn } from "./search_turns";

export type SearchState =
  | { status: "loading" }
  | { status: "failed"; message: string; retry(): void }
  /** `partly` says why there may be more to find. */
  | { status: "ready"; items: FileItem[]; partly?: string };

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

export function useIndexStatus(): IndexStatus {
  useEffect(followIndex, []);
  return useIndexStore((store) => store.status);
}

const SEARCH_LIMIT = 500;
const SEARCH_WAIT_MS = 200;

function hitItem(hit: ContentHit): FileItem {
  const item =
    hit.item.kind === "disk"
      ? diskItem(hit.item.entry)
      : sourceItem(hit.item.source, hit.item.stat, hit.item.writable);
  return { ...item, found: { snippet: hit.snippet } };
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

const partlyThere = (name: string, state: IndexStatus["state"]) =>
  state === "ready"
    ? undefined
    : state === "indexing"
      ? `${name} is still being indexed, so there may be more.`
      : `${name} isn't indexed, so its files aren't searched.`;

type There = Extract<FilesPlace, { kind: "computer" }>;

async function searchThere(
  place: There,
  needle: string,
): Promise<{ items: FileItem[]; partly?: string }> {
  const { items, state } = await computerFiles.find(
    place.device,
    needle,
    place.path || undefined,
    SEARCH_LIMIT,
  );
  return {
    items: items.map((entry) => computerItem(place.device, entry)),
    partly: partlyThere(place.name, state),
  };
}

const HOUR_MS = 3_600_000;

/** "In the last week" moves with the clock, which would start the search over at every render. */
const settled = (narrow: SearchNarrow): SearchNarrow =>
  narrow.modifiedAfter === undefined
    ? narrow
    : { ...narrow, modifiedAfter: Math.floor(narrow.modifiedAfter / HOUR_MS) * HOUR_MS };

/**
 * What a search finds, or null to filter the open folder alone. A folder on this computer that the
 * index doesn't cover is looked through on the spot, up to a limit. A new `revision` looks again
 * while what was found stays on screen.
 */
export function useIndexSearch(
  place: FilesPlace,
  query: string,
  index: IndexStatus,
  everywhere = false,
  asked?: SearchNarrow,
  revision = 0,
): SearchState | null {
  const narrow = asked && settled(asked);
  const narrowKey = narrow ? JSON.stringify(narrow) : "";
  const indexed = index.state === "ready";
  const needle = query.trim();
  const scope = place.kind === "disk" ? place.path : null;
  const inPlace = place.kind === "source" && !place.photos && !everywhere ? place : null;
  const there = place.kind === "computer" && !everywhere ? place : null;
  const usable = Boolean(needle && (everywhere || scope || inPlace || there));
  const placeKey = inPlace
    ? `${inPlace.source}:${inPlace.path}`
    : there
      ? `${there.device}:${there.path}`
      : "";
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<SearchState | null>({ status: "loading" });
  const searched = useRef<string | null>(null);
  useEffect(() => {
    if (!usable) {
      searched.current = null;
      return;
    }
    let live = true;
    let leave = () => {};
    const search = JSON.stringify([
      needle,
      scope,
      placeKey,
      everywhere,
      narrowKey,
      indexed,
      attempt,
    ]);
    if (searched.current !== search) setState({ status: "loading" });
    searched.current = search;
    const failed = (cause: unknown) =>
      live &&
      messageOf(cause, "") !== "superseded" &&
      setState({
        status: "failed",
        message: messageOf(cause, "Search couldn't run."),
        retry: () => setAttempt((count) => count + 1),
      });
    const timer = setTimeout(() => {
      if (there)
        return void searchThere(there, needle).then(
          (found) => live && setState({ status: "ready", ...found }),
          failed,
        );
      const turn =
        indexed && (everywhere || scope)
          ? searchInTurn(needle, everywhere ? null : scope, SEARCH_LIMIT, narrow)
          : null;
      const walk = scope && !everywhere ? searchFolder(needle, scope, narrow) : null;
      leave = () => {
        turn?.leave();
        walk?.leave();
      };
      const names = turn?.found ?? Promise.resolve([]);
      const said = sourcesAPI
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
      const under = walk?.found ?? Promise.resolve(null);
      void Promise.all([names, said, under]).then(([indexedHits, hits, looked]) => {
        if (!live) return;
        if (scope && !everywhere && !indexed && !looked) return setState(null);
        setState({
          status: "ready",
          items: joined((looked?.entries ?? indexedHits).map(diskItem), hits.map(hitItem)),
          partly: looked?.stopped ? endedEarly[looked.stopped] : undefined,
        });
      }, failed);
    }, SEARCH_WAIT_MS);
    return () => {
      live = false;
      clearTimeout(timer);
      leave();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [usable, needle, scope, placeKey, everywhere, narrowKey, indexed, attempt, revision]);
  return usable ? state : null;
}
