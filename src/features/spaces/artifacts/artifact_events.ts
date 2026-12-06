import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { SpaceEvent } from "@/features/spaces/api/dto/entities";
import type { Artifact } from "./artifact_types";

export const spaceArtifactEvent = "misty:space-artifact-event";

export type ArtifactChange =
  | { kind: "changed"; spaceId: string; artifact: Artifact }
  | { kind: "deleted"; spaceId: string; id: string };

export function dispatchArtifactEvent(event: SpaceEvent) {
  const sealed = event.type === "artifact.changed" ? event.payload.artifact : undefined;
  if (!sealed) {
    window.dispatchEvent(new CustomEvent(spaceArtifactEvent, { detail: event }));
    return;
  }
  void artifactsAPI.open(sealed).then(
    (artifact) =>
      window.dispatchEvent(
        new CustomEvent(spaceArtifactEvent, {
          detail: { ...event, payload: { ...event.payload, artifact } },
        }),
      ),
    () => undefined,
  );
}

function changeOf(event: SpaceEvent): ArtifactChange | null {
  if (event.type === "artifact.changed") {
    const artifact = event.payload.artifact as Artifact | undefined;
    return artifact?.id ? { kind: "changed", spaceId: event.space_id, artifact } : null;
  }
  if (event.type === "artifact.deleted") {
    const id = event.payload.id;
    return typeof id === "string" && id ? { kind: "deleted", spaceId: event.space_id, id } : null;
  }
  return null;
}

export function onArtifactChange(listener: (change: ArtifactChange) => void): () => void {
  const handle = (event: Event) => {
    const change = changeOf((event as CustomEvent<SpaceEvent>).detail);
    if (change) listener(change);
  };
  window.addEventListener(spaceArtifactEvent, handle);
  return () => window.removeEventListener(spaceArtifactEvent, handle);
}

export function announceArtifact(artifact: Artifact) {
  window.dispatchEvent(
    new CustomEvent(spaceArtifactEvent, {
      detail: {
        id: 0,
        space_id: artifact.space_id,
        type: "artifact.changed",
        payload: { artifact },
        created_at: artifact.updated_at,
      } satisfies SpaceEvent,
    }),
  );
}

export function announceArtifactDeleted(spaceId: string, id: string) {
  window.dispatchEvent(
    new CustomEvent(spaceArtifactEvent, {
      detail: {
        id: 0,
        space_id: spaceId,
        type: "artifact.deleted",
        payload: { id },
        created_at: new Date().toISOString(),
      } satisfies SpaceEvent,
    }),
  );
}
