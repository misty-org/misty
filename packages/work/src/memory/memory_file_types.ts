export type MemoryOrigin = "you" | "agent" | "website" | "teammate";
export type MemoryWriterKind = "user" | "bot";

export type MemoryFileRecord = {
  id: string;
  server_id: string;
  space_id: string | null;
  owner_user_id: string;
  owner_display_name?: string;
  path: string;
  content: string;
  byte_size: number;
  is_public: boolean;
  version: number;
  last_writer_kind: MemoryWriterKind;
  last_writer_id: string;
  origin: MemoryOrigin;
  source_detail: string;
  checked_version: number;
  checked_at: string | null;
  departed_at: string | null;
  move_deadline_at: string | null;
  trashed_at: string | null;
  created_at: string;
  updated_at: string;
};

export type MemoryFileVersionRecord = {
  id: string;
  file_id: string;
  version: number;
  path: string;
  content: string;
  writer_kind: MemoryWriterKind;
  writer_id: string;
  origin: MemoryOrigin;
  source_detail: string;
  created_at: string;
};

export type MemorySearchHit = {
  id: string;
  space_id: string | null;
  owner_user_id: string;
  owner_display_name?: string;
  path: string;
  is_public: boolean;
  origin: MemoryOrigin;
  source_detail: string;
  snippet: string;
  version: number;
  updated_at: string;
};

export type MemoryTreeNode = {
  id: string;
  name: string;
  path: string;
  kind: "space" | "owner_root" | "teammates_root" | "teammate" | "folder" | "file";
  is_public?: boolean;
  read_only?: boolean;
  origin?: MemoryOrigin;
  needs_check?: boolean;
  file?: MemoryFileRecord;
  children: MemoryTreeNode[];
};
