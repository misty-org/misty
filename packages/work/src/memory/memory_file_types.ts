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
