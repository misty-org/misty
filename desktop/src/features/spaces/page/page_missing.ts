import { useEffect, useSyncExternalStore } from "react";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";

/** What became of something a page still points at. `null`: deleted, or private to someone else. */
type Fate = Artifact | null | undefined;

const fates = new Map<string, Fate>();
const asked = new Map<string, Promise<Fate>>();
const listeners = new Set<() => void>();
let listening = false;

function tell(key: string, fate: Fate) {
  fates.set(key, fate);
  listeners.forEach((listener) => listener());
}

function listen() {
  if (listening) return;
  listening = true;
  onArtifactChange((change) => {
    const id = change.kind === "changed" ? change.artifact.id : change.id;
    const key = `${change.spaceId}:${id}`;
    asked.delete(key);
    if (fates.has(key)) tell(key, change.kind === "deleted" ? change.trashed : undefined);
  });
}

export function fateOf(spaceId: string, id: string): Promise<Fate> {
  listen();
  const key = `${spaceId}:${id}`;
  let answer = asked.get(key);
  if (!answer) {
    answer = artifactsAPI.get(spaceId, id).then(
      (artifact) => artifact,
      (cause: unknown) => {
        // Only a plain "not there" is an answer; without a connection nothing is known.
        if ((cause as { status?: number } | null)?.status === 404) return null;
        asked.delete(key);
        return undefined;
      },
    );
    asked.set(key, answer);
    void answer.then((fate) => tell(key, fate));
  }
  return answer;
}

/** Looks up something that isn't in the Library's list. */
export function useFate(spaceId: string, id: string, missing: boolean): Fate {
  const fate = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => fates.get(`${spaceId}:${id}`),
  );
  useEffect(() => {
    if (missing && id && fate === undefined) void fateOf(spaceId, id);
  }, [missing, spaceId, id, fate]);
  return fate;
}
