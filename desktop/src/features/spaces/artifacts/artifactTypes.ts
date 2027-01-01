export type ArtifactDocType =
  | "spec"
  | "ticket"
  | "story"
  | "review"
  | "walkthrough"
  | "brief"
  | "plan"
  | "canvas"
  | "html";

export type ArtifactVersionActorKind = "you" | "agent" | "agents" | "external";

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
  /** Holds notes. */
  notebook?: boolean;
  /** The notebook it is in. */
  notebook_id?: string;
  /** Arbitrary parent document this artifact nests under. */
  parent_artifact_id?: string;
  /** Typed planning/review document category. */
  doc_type?: ArtifactDocType | "";
  /** Space task this document belongs to. */
  task_id?: string;
  /** Build or workspace thread this document belongs to. */
  thread_id?: string;
  /** The note it was put inside. It is in no list, and as private as that note. */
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
  /** "" un-nests it from its parent document. */
  parent_artifact_id?: string;
  doc_type?: ArtifactDocType | "";
  task_id?: string;
  thread_id?: string;
  shared?: boolean;
  icon?: string;
  position?: number;
}

export interface ArtifactVersion {
  version: number;
  size: number;
  sha256: string;
  saved_by_user_id: string;
  actor_bot_id?: string;
  actor_run_id?: string;
  actor_kind?: ArtifactVersionActorKind;
  actor_agent_label?: string;
  actor_conversation_id?: string;
  created_at: string;
}

export interface ArtifactTags {
  path?: string;
  /** Left out, something new is loose and private. */
  place?: ArtifactPlace & { notebook?: boolean; page_id?: string };
}

export type ArtifactBytes = Blob | ArrayBuffer | Uint8Array;
