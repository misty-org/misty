import { useEffect, useState } from "react";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { onArtifactChange } from "./artifactEvents";
import { getPendingArtifact, peekArtifact } from "./artifactHandoff";
import type { Artifact } from "./artifactTypes";

type Opened =
  | { state: "loading" }
  | { state: "failed"; error: string }
  | { state: "ready"; artifact: Artifact };

const ready = (artifact: Artifact): Opened => ({ state: "ready", artifact });
const failed = (cause: unknown, otherwise: string): Opened => ({
  state: "failed",
  error: cause instanceof Error && cause.message ? cause.message : otherwise,
});

/** What can be shown at once, without asking the server. */
function atHand(spaceId: string, artifactId: string, showMaking: boolean): Opened {
  const pending = getPendingArtifact(artifactId);
  if (pending?.resolved) return ready(pending.resolved);
  if (pending?.error) return { state: "failed", error: pending.error };
  if (pending) return showMaking ? ready(pending.placeholder) : { state: "loading" };
  const cached = peekArtifact(spaceId, artifactId);
  return cached ? ready(cached) : { state: "loading" };
}

/**
 * Opens a file of a Space by its id, also one that is still being made, and follows its changes.
 * With `showMaking` its editor opens before the file exists.
 */
export function useOpenArtifact(
  spaceId: string,
  artifactId: string,
  noun: string,
  showMaking: boolean,
) {
  const [opened, setOpened] = useState(() => atHand(spaceId, artifactId, showMaking));
  const [round, setRound] = useState(0);

  useEffect(() => {
    let current = true;
    const show = (next: Opened) => {
      if (current) setOpened(next);
    };
    const pending = getPendingArtifact(artifactId);
    const now = atHand(spaceId, artifactId, showMaking);
    if (pending) {
      setOpened(now);
      if (!pending.resolved && !pending.error)
        void pending.promise.then(
          (artifact) => show(ready(artifact)),
          (cause: unknown) => show(failed(cause, `The ${noun} couldn't be created.`)),
        );
    } else if (round === 0 && now.state === "ready") {
      setOpened(now);
    } else {
      setOpened({ state: "loading" });
      artifactsAPI.get(spaceId, artifactId).then(
        (artifact) => show(ready(artifact)),
        (cause: unknown) => show(failed(cause, `The ${noun} couldn't open.`)),
      );
    }
    return () => {
      current = false;
    };
  }, [spaceId, artifactId, round, noun, showMaking]);

  // Renamed, moved or shared while it is open.
  useEffect(
    () =>
      onArtifactChange((change) => {
        if (change.kind !== "changed" || change.spaceId !== spaceId) return;
        setOpened((now) =>
          now.state === "ready" && now.artifact.id === change.artifact.id
            ? ready(change.artifact)
            : now,
        );
      }),
    [spaceId],
  );

  return {
    opened,
    show: (artifact: Artifact) => setOpened(ready(artifact)),
    retry: () => setRound((value) => value + 1),
  };
}
