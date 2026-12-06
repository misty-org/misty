export interface Artifact {
  id: string;
  space_id: string;
  name: string;
  mime: string;
  size: number;
  current_version: number;
  version_count: number;
  agent_id: string;
  thread_id: string;
  project_id: string;
  path: string;
  created_by: string;
  updated_by: string;
  created_at: string;
  updated_at: string;
}

export interface ArtifactVersion {
  version: number;
  size: number;
  sha256: string;
  saved_by_user_id: string;
  saved_by_agent_id: string;
  created_at: string;
}

export interface ArtifactRef {
  id: string;
  name: string;
  mime: string;
  size: number;
  current_version: number;
}

export interface ArtifactTags {
  agent_id?: string;
  thread_id?: string;
  project_id?: string;
  path?: string;
}

export type ArtifactBytes = Blob | ArrayBuffer | Uint8Array;
