import { useCallback, useEffect, useSyncExternalStore } from "react";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { onArtifactChange } from "./artifact_events";
import type { Artifact } from "./artifact_types";

export interface SpaceArtifactsState {
  artifacts: Artifact[];
  loaded: boolean;
  error: string;
}

interface Entry {
  state: SpaceArtifactsState;
  listeners: Set<() => void>;
  loading: Promise<void> | null;
  stop: (() => void) | null;
}

const empty: SpaceArtifactsState = { artifacts: [], loaded: false, error: "" };
const entries = new Map<string, Entry>();

const newestFirst = (a: Artifact, b: Artifact) => b.updated_at.localeCompare(a.updated_at);

function entryOf(spaceId: string): Entry {
  let entry = entries.get(spaceId);
  if (!entry) {
    entry = { state: empty, listeners: new Set(), loading: null, stop: null };
    entries.set(spaceId, entry);
  }
  return entry;
}

function set(spaceId: string, state: SpaceArtifactsState) {
  const entry = entryOf(spaceId);
  entry.state = state;
  for (const listener of entry.listeners) listener();
}

function follow(spaceId: string, entry: Entry) {
  if (entry.stop) return;
  entry.stop = onArtifactChange((change) => {
    if (change.spaceId !== spaceId) return;
    const current = entry.state;
    if (change.kind === "deleted") {
      set(spaceId, {
        ...current,
        // Its pages went with it.
        artifacts: current.artifacts.filter(
          (artifact) => artifact.id !== change.id && artifact.notebook_id !== change.id,
        ),
      });
      return;
    }
    const isBack =
      change.artifact.notebook &&
      current.loaded &&
      !current.artifacts.some((artifact) => artifact.id === change.artifact.id);
    const others = current.artifacts.filter((artifact) => artifact.id !== change.artifact.id);
    set(spaceId, { ...current, artifacts: [change.artifact, ...others].sort(newestFirst) });
    // Out of Trash, or shared just now: its pages came with it.
    if (isBack && change.artifact.created_at !== change.artifact.updated_at)
      void loadSpaceArtifacts(spaceId, true);
  });
}

export function loadSpaceArtifacts(spaceId: string, force = false): Promise<void> {
  const entry = entryOf(spaceId);
  follow(spaceId, entry);
  if (entry.loading) return entry.loading;
  if (entry.state.loaded && !force) return Promise.resolve();
  const before = new Set(entry.state.artifacts);
  entry.loading = artifactsAPI
    .list(spaceId)
    .then(
      (artifacts) => {
        if (entries.get(spaceId) !== entry) return;
        const changed = entry.state.artifacts.filter((item) => !before.has(item));
        const byId = new Map<string, Artifact>();
        for (const item of artifacts) {
          if (item.space_id === spaceId) byId.set(item.id, item);
        }
        for (const item of changed) byId.set(item.id, item);
        set(spaceId, {
          artifacts: [...byId.values()].sort(newestFirst),
          loaded: true,
          error: "",
        });
      },
      (cause: unknown) => {
        if (entries.get(spaceId) !== entry) return;
        set(spaceId, {
          ...entry.state,
          error:
            cause instanceof Error && cause.message
              ? cause.message
              : "The artifacts couldn't load.",
        });
      },
    )
    .finally(() => {
      entry.loading = null;
    });
  return entry.loading;
}

export function spaceArtifactsNow(spaceId: string): SpaceArtifactsState {
  return entries.get(spaceId)?.state ?? empty;
}

export function useSpaceArtifacts(spaceId: string): SpaceArtifactsState & { retry(): void } {
  const subscribe = useCallback(
    (listener: () => void) => {
      const entry = entryOf(spaceId);
      entry.listeners.add(listener);
      return () => entry.listeners.delete(listener);
    },
    [spaceId],
  );
  const getSnapshot = useCallback(() => spaceArtifactsNow(spaceId), [spaceId]);
  const state = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  useEffect(() => {
    if (spaceId) void loadSpaceArtifacts(spaceId);
  }, [spaceId]);
  const retry = useCallback(() => {
    set(spaceId, { ...spaceArtifactsNow(spaceId), error: "" });
    void loadSpaceArtifacts(spaceId, true);
  }, [spaceId]);
  return {
    ...state,
    retry,
  };
}

export function resetSpaceArtifacts() {
  for (const entry of entries.values()) entry.stop?.();
  entries.clear();
}
