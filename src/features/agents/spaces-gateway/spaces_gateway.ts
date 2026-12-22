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
  agent_id?: string;
  thread_id?: string;
  project_id?: string;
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
  audience?: "space" | "single" | "direct" | "group";
  created_by_user_id?: string;
  archived_at?: string | null;
  kind: string;
  title: string;
  agent_id?: string | null;
  agent_unavailable?: "removed" | "private";
  project_id?: string | null;
  project_name?: string;
  project_member?: boolean;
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
  canCreatePrivateChannel(spaceId: string): boolean;
  createConversation(
    spaceId: string,
    title: string,
    options: {
      kind: "agent";
      audience?: "space" | "single";
      agentId: string;
      categoryId: string | null;
    },
  ): Promise<SpaceChannelInfo>;
  chatPath(spaceId: string, query?: string | URLSearchParams): string;
  store: ReadableStore<SpacesState>;
  pace: ReadableStore<AgentPaceState>;
}

export const spacesGateway = createPort<SpacesGateway>("Spaces for agents");

export interface SpaceProjectSummary {
  id: string;
  space_id?: string;
  owner_user_id?: string;
  revision?: number;
  role?: "admin" | "member";
  repository_url?: string;
  key: string;
  name: string;
  archived_at?: string | null;
}

export const spaceProjects = (spaceId: string, signal?: AbortSignal) =>
  spacesGateway
    .get()
    .spaceRequest<{ projects: SpaceProjectSummary[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/projects`,
      signal ? { signal, cache: "no-store" } : undefined,
    );

export const spaceMembers = (spaceId: string) =>
  spacesGateway.get().store.getState().membersBySpace[spaceId];

export const spaceIds = () =>
  spacesGateway
    .get()
    .store.getState()
    .spaces.map((space) => space.id);

export function useSpaceMembers(spaceId: string) {
  return useStore(spacesGateway.get().store, (state) => state.membersBySpace[spaceId]);
}

export function useSpaceInfo(spaceId: string) {
  return useStore(spacesGateway.get().store, (state) =>
    state.spaces.find((space) => space.id === spaceId),
  );
}

export function useSpacesReady() {
  return useStore(
    spacesGateway.get().store,
    (state) => state.snapshotReady && !state.referenceOnly,
  );
}

export function useAgentPace<T>(select: (state: AgentPaceState) => T) {
  return useStore(spacesGateway.get().pace, select);
}
