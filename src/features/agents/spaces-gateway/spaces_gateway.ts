import { useStore, type StoreApi } from "zustand";
import { createPort } from "@/shared/lib/seams";

export interface SpaceArtifactFile {
  id: string;
  space_id: string;
  name: string;
  mime: string;
  size: number;
  current_version: number;
}

export type SpaceArtifactBytes = ArrayBuffer | Uint8Array | Blob;

export interface SpaceArtifactTags {
  path?: string;
}

export interface SpaceInfo {
  is_personal?: boolean;
  owner_user_id?: string;
  id: string;
  name: string;
}

export interface SpaceMemberInfo {
  user_id: string;
  name: string;
  avatar_version?: number;
}

export interface SpaceChannelInfo {
  id: string;
  space_id?: string;
  audience?: "space" | "direct" | "group";
  created_by_user_id?: string;
  archived_at?: string | null;
  kind: string;
  title: string;
  readable?: boolean;
  permissions?: string[];
  participants: { user_id?: string }[];
  created_at: string;
}

export interface SpaceChannelListing {
  conversations: SpaceChannelInfo[];
  categories?: { id: string; position: number }[];
}

export type AgentPaceMode = "human" | "fast";

type ReadableStore<T> = Pick<StoreApi<T>, "getState" | "getInitialState" | "subscribe">;

interface SpacesState {
  spaces: SpaceInfo[];
  membersBySpace: Record<string, SpaceMemberInfo[] | undefined>;
  snapshotReady: boolean;
  referenceOnly: boolean;
}

interface AgentPaceState {
  mode: AgentPaceMode;
  setMode(mode: AgentPaceMode): void;
  toggleMode(): void;
}

interface SpacesGateway {
  personalProjectFolder?(
    owner: { account: string; profile: string; spaceId: string },
    projectId: string,
  ): { folder: string; generation: number } | undefined;
  saveArtifact(
    spaceId: string,
    name: string,
    bytes: SpaceArtifactBytes,
    tags?: SpaceArtifactTags,
  ): Promise<SpaceArtifactFile>;
  saveFileAsArtifact(
    spaceId: string,
    path: string,
    name?: string,
    tags?: SpaceArtifactTags,
  ): Promise<SpaceArtifactFile>;
  artifactFile(spaceId: string, id: string): Promise<File>;
  sharedWindowSpace(): { id: string; name: string } | undefined;
  otherMembers(spaceId: string): Promise<{ userId: string; name: string }[]>;
  sendHandoff(spaceId: string, userId: string, text: string): Promise<void>;
  spaceRequest<T = void>(
    path: string,
    init?: RequestInit & { onCached?: (value: never) => void },
  ): Promise<T>;
  conversations(spaceId: string): Promise<SpaceChannelListing>;
  chatPath(spaceId: string, query?: string | URLSearchParams): string;
  store: ReadableStore<SpacesState>;
  pace: ReadableStore<AgentPaceState>;
}

export const spacesGateway = createPort<SpacesGateway>("Spaces for agents");

export const spaceMembers = (spaceId: string) =>
  spacesGateway.get().store.getState().membersBySpace[spaceId];

export function useAgentPace<T>(select: (state: AgentPaceState) => T) {
  return useStore(spacesGateway.get().pace, select);
}
