import type { ServerRequest } from "../conversation/conversations_api";
import { wireMaybe, wireNumber, wireOf, wireText } from "../wire_fields";
import type {
  MemoryFileRecord,
  MemoryFileVersionRecord,
  MemoryOrigin,
  MemorySearchHit,
} from "./memory_file_types";

export interface ListMemoryFilesParams {
  spaceId?: string;
  prefix?: string;
  includeTeammates?: boolean;
  includeTrash?: boolean;
}

export interface SearchMemoryFilesParams {
  query: string;
  spaceId?: string;
  includeTeammates?: boolean;
  limit?: number;
}

export interface WriteMemoryFileInput {
  space_id: string;
  path: string;
  content: string;
  expected_version?: number;
  origin?: MemoryOrigin;
  source_detail?: string;
}

export interface MoveMemoryFileInput {
  target_space_id?: string;
  target_path: string;
  expected_version: number;
}

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

function buildQuery(params: Record<string, string | number | boolean | undefined> = {}): string {
  const parts = Object.entries(params)
    .filter(([, value]) => value !== undefined && value !== "" && value !== false)
    .map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

const basePath = "/me/memory-files";
const filePath = (fileId: string) => `${basePath}/${encodeURIComponent(fileId)}`;

/** The server names a teammate `owner_name` and leaves out what is empty. */
export function memoryFileOf(value: unknown): MemoryFileRecord {
  const raw = wireOf(value);
  const name = wireText(raw.owner_display_name) || wireText(raw.owner_name);
  return {
    ...(raw as MemoryFileRecord),
    space_id: wireMaybe(raw.space_id),
    ...(name ? { owner_display_name: name } : {}),
    content: wireText(raw.content),
    source_detail: wireText(raw.source_detail),
    checked_version: wireNumber(raw.checked_version),
    checked_at: wireMaybe(raw.checked_at),
    departed_at: wireMaybe(raw.departed_at),
    move_deadline_at: wireMaybe(raw.move_deadline_at),
    trashed_at: wireMaybe(raw.trashed_at),
  };
}

function searchHitOf(value: unknown): MemorySearchHit {
  const raw = wireOf(value);
  const name = wireText(raw.owner_display_name) || wireText(raw.owner_name);
  return {
    ...(raw as MemorySearchHit),
    space_id: wireMaybe(raw.space_id),
    ...(name ? { owner_display_name: name } : {}),
    source_detail: wireText(raw.source_detail),
  };
}

/** Teammates' files are left out only when that is said outright. */
const teammates = (include: boolean | undefined) => (include === false ? "false" : include);

/** Typed HTTP client for unified Memory as Files (`/v1/me/memory-files`). */
export function createMemoryFilesApi(request: ServerRequest) {
  return {
    list: async (params?: ListMemoryFilesParams): Promise<MemoryFileRecord[]> => {
      const res = await request<{ files?: unknown[] }>(
        `${basePath}${buildQuery({
          space_id: params?.spaceId,
          prefix: params?.prefix,
          include_teammates: teammates(params?.includeTeammates),
          include_trashed: params?.includeTrash,
        })}`,
      );
      return (res.files ?? []).map(memoryFileOf);
    },

    get: async (fileId: string): Promise<MemoryFileRecord> =>
      memoryFileOf(await request<unknown>(filePath(fileId))),

    versions: async (fileId: string): Promise<MemoryFileVersionRecord[]> => {
      const res = await request<{ versions?: MemoryFileVersionRecord[] }>(
        `${filePath(fileId)}/versions`,
      );
      return (res.versions ?? []).map((version) => ({
        ...version,
        source_detail: wireText(version.source_detail),
      }));
    },

    search: async (params: SearchMemoryFilesParams): Promise<MemorySearchHit[]> => {
      const res = await request<{ hits?: unknown[] }>(
        `${basePath}/search${buildQuery({
          q: params.query,
          space_id: params.spaceId,
          include_teammates: teammates(params.includeTeammates),
          limit: params.limit,
        })}`,
      );
      return (res.hits ?? []).map(searchHitOf);
    },

    write: async (input: WriteMemoryFileInput): Promise<MemoryFileRecord> =>
      memoryFileOf(await request<unknown>(basePath, send("PUT", input))),

    move: async (fileId: string, input: MoveMemoryFileInput): Promise<MemoryFileRecord> =>
      memoryFileOf(await request<unknown>(`${filePath(fileId)}/move`, send("POST", input))),

    /** Marks the current version as reviewed by the owner ("I checked this"). */
    check: async (fileId: string, expectedVersion: number): Promise<MemoryFileRecord> =>
      memoryFileOf(
        await request<unknown>(
          `${filePath(fileId)}/check`,
          send("POST", { expected_version: expectedVersion }),
        ),
      ),

    /** Human-only toggle switching a file between private and public (version-pinned). */
    setPublic: async (
      fileId: string,
      input: { is_public: boolean; expected_version: number },
    ): Promise<MemoryFileRecord> =>
      memoryFileOf(await request<unknown>(`${filePath(fileId)}/public`, send("PUT", input))),

    /** Bulk action making all owner files in a Space (or folder prefix) private. */
    makeFolderAllPrivate: async (
      spaceId: string,
      prefix?: string,
    ): Promise<{ updated: number }> => {
      const res = await request<{ updated?: number; updated_count?: number }>(
        `${basePath}/make-private`,
        send("POST", { space_id: spaceId, ...(prefix ? { prefix } : {}) }),
      );
      return { updated: res.updated ?? res.updated_count ?? 0 };
    },

    trash: async (fileId: string, expectedVersion: number): Promise<MemoryFileRecord> =>
      memoryFileOf(
        await request<unknown>(
          `${filePath(fileId)}/trash`,
          send("POST", { expected_version: expectedVersion }),
        ),
      ),

    restore: async (fileId: string, expectedVersion = 0): Promise<MemoryFileRecord> =>
      memoryFileOf(
        await request<unknown>(
          `${filePath(fileId)}/restore`,
          send("POST", { expected_version: expectedVersion }),
        ),
      ),

    emptyTrash: async (spaceId?: string): Promise<{ deleted: number }> => {
      const res = await request<{ deleted?: number; deleted_count?: number }>(
        `${basePath}/trash/empty`,
        send("POST", spaceId ? { space_id: spaceId } : {}),
      );
      return { deleted: res.deleted ?? res.deleted_count ?? 0 };
    },
  };
}

export type MemoryFilesApi = ReturnType<typeof createMemoryFilesApi>;
