export interface Artifact {
  id: string;
  space_id: string;
  name: string;
  mime: string;
  size: number;
  current_version: number;
  version_count: number;
  project_id?: string;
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
  created_at: string;
}

export interface ArtifactTags {
  path?: string;
}

export type ArtifactBytes = Blob | ArrayBuffer | Uint8Array;
