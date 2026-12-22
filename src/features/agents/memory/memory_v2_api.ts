import { readDeviceHeaders } from "@/api/client/device_headers";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { workspaceMemoryAPI } from "./workspace_memory_api";

export interface OwnerMemoryItem {
  id: string;
  server_id: string;
  owner_user_id: string;
  title: string;
  body: string;
  visibility: "private";
  source_ref: string;
  revision: number;
  superseded_by?: string;
  expires_at?: string;
  deleted_at?: string;
  created_at: string;
  updated_at: string;
}

export interface CreatePrivateMemoryInput {
  id?: string;
  title: string;
  body: string;
  source_ref?: string;
  expires_at?: string;
}

export interface UpdatePrivateMemoryInput {
  title?: string;
  body?: string;
  superseded_by?: string;
  expires_at?: string;
  clear_expires_at?: boolean;
  expected_revision?: number;
}

export interface SpaceMemoryPublication {
  id: string;
  server_id: string;
  space_id: string;
  published_by: string;
  published_by_name?: string;
  title: string;
  body: string;
  source_ref: string;
  revision: number;
  superseded_by?: string;
  expires_at?: string;
  withdrawn_at?: string;
  created_at: string;
  updated_at: string;
}

export interface PublishSpaceMemoryInput {
  id?: string;
  title: string;
  body: string;
  source_ref?: string;
  expires_at?: string;
}

export interface CorrectSpaceMemoryInput {
  title?: string;
  body?: string;
  source_ref?: string;
  expires_at?: string;
  clear_expires_at?: boolean;
  supersede?: boolean;
  expected_revision?: number;
}

export interface ImportWorkspaceMarkdownOptions {
  workspaceId: string;
  workspaceFolder: string;
}

export interface ImportWorkspaceMarkdownResult {
  imported: number;
  skipped: number;
  items: OwnerMemoryItem[];
  sourceRefs: string[];
}

async function callV2<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const headers = new Headers(await readDeviceHeaders());
  return spacesGateway.get().spaceRequest<T>(path, {
    method,
    headers,
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

function buildQuery(params?: Record<string, string | number | boolean | undefined>): string {
  if (!params) return "";
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === "" || value === false) continue;
    query.set(key, String(value));
  }
  const encoded = query.toString();
  return encoded ? `?${encoded}` : "";
}

function spacePublicationsPath(spaceId: string, pubId?: string): string {
  const base = `/spaces/${encodeURIComponent(spaceId)}/memory-publications`;
  return pubId ? `${base}/${encodeURIComponent(pubId)}` : base;
}

export const memoryV2API = {
  // Owner private memory (/v1/me/memory)
  listPrivateMemory: async (params?: {
    source_ref?: string;
    include_deleted?: boolean;
    include_superseded?: boolean;
    include_expired?: boolean;
  }): Promise<OwnerMemoryItem[]> => {
    const res = await callV2<{ items?: OwnerMemoryItem[] }>(`/me/memory${buildQuery(params)}`);
    return res.items ?? [];
  },
  createPrivateMemory: (input: CreatePrivateMemoryInput): Promise<OwnerMemoryItem> =>
    callV2<OwnerMemoryItem>("/me/memory", "POST", input),
  updatePrivateMemory: (
    memoryId: string,
    input: UpdatePrivateMemoryInput,
  ): Promise<OwnerMemoryItem> =>
    callV2<OwnerMemoryItem>(`/me/memory/${encodeURIComponent(memoryId)}`, "PATCH", input),
  deletePrivateMemory: (memoryId: string): Promise<OwnerMemoryItem> =>
    callV2<OwnerMemoryItem>(`/me/memory/${encodeURIComponent(memoryId)}`, "DELETE"),

  // Space memory publications (/v1/spaces/{spaceID}/memory-publications)
  listSpacePublications: async (
    spaceId: string,
    params?: {
      q?: string;
      include_withdrawn?: boolean;
      include_superseded?: boolean;
      include_expired?: boolean;
      limit?: number;
    },
  ): Promise<SpaceMemoryPublication[]> => {
    const res = await callV2<{ publications?: SpaceMemoryPublication[] }>(
      `${spacePublicationsPath(spaceId)}${buildQuery(params)}`,
    );
    return res.publications ?? [];
  },
  searchSpacePublications: (
    spaceId: string,
    query: string,
    limit?: number,
  ): Promise<SpaceMemoryPublication[]> =>
    memoryV2API.listSpacePublications(spaceId, { q: query, limit }),
  publishSpaceMemory: (
    spaceId: string,
    input: PublishSpaceMemoryInput,
  ): Promise<SpaceMemoryPublication> =>
    callV2<SpaceMemoryPublication>(spacePublicationsPath(spaceId), "POST", input),
  correctSpaceMemory: (
    spaceId: string,
    pubId: string,
    input: CorrectSpaceMemoryInput,
  ): Promise<SpaceMemoryPublication> =>
    callV2<SpaceMemoryPublication>(spacePublicationsPath(spaceId, pubId), "PATCH", {
      supersede: true,
      ...input,
    }),
  withdrawSpaceMemory: (spaceId: string, pubId: string): Promise<SpaceMemoryPublication> =>
    callV2<SpaceMemoryPublication>(spacePublicationsPath(spaceId, pubId), "DELETE"),
};

/**
 * Non-destructive importer: reads local `.misty/memory/*.md` files via `workspaceMemoryAPI.list()`
 * and imports each into private owner memory with a stable `source_ref` for idempotent deduplication.
 * Original workspace Markdown files are never modified or deleted.
 */
export async function importWorkspaceMarkdownToPrivateMemory(
  options: ImportWorkspaceMarkdownOptions,
): Promise<ImportWorkspaceMarkdownResult> {
  const { workspaceId, workspaceFolder } = options;
  const files = await workspaceMemoryAPI.list(workspaceFolder);
  const existing = await memoryV2API.listPrivateMemory();
  const bySourceRef = new Map(
    existing.filter((item) => item.source_ref).map((item) => [item.source_ref, item]),
  );

  let imported = 0;
  let skipped = 0;
  const items: OwnerMemoryItem[] = [];
  const sourceRefs: string[] = [];

  for (const file of files) {
    const sourceRef = `workspace:${workspaceId}:${file.relativePath}`;
    sourceRefs.push(sourceRef);
    const already = bySourceRef.get(sourceRef);
    if (already || !file.content.trim()) {
      skipped += 1;
      if (already) items.push(already);
      continue;
    }

    const created = await memoryV2API.createPrivateMemory({
      title: file.name,
      body: file.content,
      source_ref: sourceRef,
    });
    bySourceRef.set(sourceRef, created);
    items.push(created);
    imported += 1;
  }

  return { imported, skipped, items, sourceRefs };
}
