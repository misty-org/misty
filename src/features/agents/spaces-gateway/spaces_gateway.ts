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

interface SpacesGateway {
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
  spaceRequest<T = void>(path: string, init?: RequestInit): Promise<T>;
}

export const spacesGateway = createPort<SpacesGateway>("Spaces for agents");

export interface SpaceProjectSummary {
  id: string;
  key: string;
  name: string;
  archived_at?: string | null;
}

export const spaceProjects = (spaceId: string) =>
  spacesGateway
    .get()
    .spaceRequest<{ projects: SpaceProjectSummary[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/projects`,
    );
