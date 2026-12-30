import type { SpacesStore } from "./spaces_store_types";
import { SpaceRequestError } from "@/features/spaces/api/api";
import {
  setSpaceReferenceOnly,
  subscribeSpaceReferenceOnly,
} from "@/features/spaces/api/connectivity";
import type { SpacesSnapshot } from "@/features/spaces/api/dto/entities";

export function liveSpaceSnapshotState(snapshot: SpacesSnapshot): Partial<SpacesStore> {
  setSpaceReferenceOnly(false);
  return {
    spaces: snapshot.spaces,
    invitations: snapshot.invitations,
    snapshotReady: true,
    referenceOnly: false,
    loading: false,
  };
}

/** While the server can't answer, the Spaces already shown stay, to read. */
export async function referenceSpaceSnapshotState(
  error: unknown,
  shown: boolean,
): Promise<Partial<SpacesStore> | null> {
  if (!canUseSpaceReferenceFallback(error)) return null;
  setSpaceReferenceOnly(true);
  if (shown) return { referenceOnly: true, loading: false, error: null };
  return {
    spaces: [],
    invitations: [],
    membersBySpace: {},
    messagesBySpace: {},
    snapshotReady: false,
    referenceOnly: true,
    loading: false,
    error: null,
  };
}

function canUseSpaceReferenceFallback(error: unknown): boolean {
  if (!(error instanceof SpaceRequestError)) return true;
  return error.status === 429 || error.status >= 500;
}

export function resetSpaceReferenceMode(): void {
  setSpaceReferenceOnly(false);
}

export function bindSpaceReferenceMode(
  update: (state: Pick<SpacesStore, "referenceOnly">) => void,
): void {
  subscribeSpaceReferenceOnly((referenceOnly) => update({ referenceOnly }));
}
