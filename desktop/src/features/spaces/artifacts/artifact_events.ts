import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { SpaceEvent } from "@/features/spaces/api/dto/entities";
import { refreshHandoff } from "./artifact_handoff";
import type { Artifact } from "./artifact_types";

export const spaceArtifactEvent = "misty:space-artifact-event";

export type ArtifactChange =
  | { kind: "changed"; spaceId: string; artifact: Artifact }
  | {
      kind: "deleted";
      spaceId: string;
      id: string;
      /** Set when it only went to Trash. */
      trashed?: Artifact;
    };

export function dispatchArtifactEvent(event: SpaceEvent) {
  const wire = event.type === "artifact.changed" ? event.payload.artifact : undefined;
  if (!wire) {
    window.dispatchEvent(new CustomEvent(spaceArtifactEvent, { detail: event }));
    return;
  }
  void artifactsAPI.open(wire).then(
    (artifact) => {
      refreshHandoff(artifact);
      window.dispatchEvent(
        new CustomEvent(spaceArtifactEvent, {
          detail: { ...event, payload: { ...event.payload, artifact } },
        }),
      );
    },
    () => undefined,
  );
}

function changeOf(event: SpaceEvent): ArtifactChange | null {
  if (event.type === "artifact.changed") {
    const artifact = event.payload.artifact as Artifact | undefined;
    // What is inside a page is news to nobody but that page.
    if (!artifact?.id || artifact.page_id) return null;
    return artifact.trashed_at
      ? { kind: "deleted", spaceId: event.space_id, id: artifact.id, trashed: artifact }
      : { kind: "changed", spaceId: event.space_id, artifact };
  }
  // Hidden is said to everyone but its owner: it is private now.
  if (event.type === "artifact.deleted" || event.type === "artifact.hidden") {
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

/** Every version of one file as the server says it was saved, and whether an agent saved it. */
export function onVersionSaved(
  spaceId: string,
  id: string,
  listener: (version: number, byAgent: boolean) => void,
): () => void {
  const handle = (raw: Event) => {
    const event = (raw as CustomEvent<SpaceEvent>).detail;
    // What this window announced itself (id 0) doesn't say who saved the version.
    if (!event.id || event.type !== "artifact.changed" || event.space_id !== spaceId) return;
    const artifact = event.payload.artifact as Artifact | undefined;
    if (artifact?.id === id) listener(artifact.current_version, event.payload.by_agent === true);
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
