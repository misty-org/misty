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
  /** Holds pages. */
  notebook?: boolean;
  /** The notebook it is in. */
  notebook_id?: string;
  /** The page it was put inside. It is in no list, and as private as that page. */
  page_id?: string;
  /** An emoji. */
  icon?: string;
  position?: number;
  /** Its own switch. In a notebook, "on" means it follows the notebook. */
  shared?: boolean;
  /** Everyone in the Space can open it. */
  open?: boolean;
  trashed_at?: string;
}

/** Where something is in the Library and who can see it, as a change to it. */
export interface ArtifactPlace {
  /** "" takes it out of its notebook. */
  notebook_id?: string;
  shared?: boolean;
  icon?: string;
  position?: number;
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
  /** Left out, something new is loose and private. */
  place?: ArtifactPlace & { notebook?: boolean; page_id?: string };
}

export type ArtifactBytes = Blob | ArrayBuffer | Uint8Array;
