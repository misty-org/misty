import type { ServerRequest } from "../conversation/conversations_api";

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

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

function buildQuery(params: Record<string, string | number | boolean | undefined> = {}): string {
  const said = Object.entries(params).filter(
    ([, value]) => value !== undefined && value !== "" && value !== false,
  );
  return said.length
    ? `?${said.map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`).join("&")}`
    : "";
}

function spacePublicationsPath(spaceId: string, pubId?: string): string {
  const base = `/spaces/${encodeURIComponent(spaceId)}/memory-publications`;
  return pubId ? `${base}/${encodeURIComponent(pubId)}` : base;
}

/** What the owner wrote down for their agents, and what a Space keeps for everyone in it. */
export const createMemoryApi = (request: ServerRequest) => ({
  // Owner private memory (/v1/me/memory)
  listPrivateMemory: async (params?: {
    source_ref?: string;
    include_deleted?: boolean;
    include_superseded?: boolean;
    include_expired?: boolean;
  }): Promise<OwnerMemoryItem[]> => {
    const res = await request<{ items?: OwnerMemoryItem[] }>(`/me/memory${buildQuery(params)}`);
    return res.items ?? [];
  },
  createPrivateMemory: (input: CreatePrivateMemoryInput): Promise<OwnerMemoryItem> =>
    request<OwnerMemoryItem>("/me/memory", send("POST", input)),
  updatePrivateMemory: (
    memoryId: string,
    input: UpdatePrivateMemoryInput,
  ): Promise<OwnerMemoryItem> =>
    request<OwnerMemoryItem>(`/me/memory/${encodeURIComponent(memoryId)}`, send("PATCH", input)),
  deletePrivateMemory: (memoryId: string): Promise<OwnerMemoryItem> =>
    request<OwnerMemoryItem>(`/me/memory/${encodeURIComponent(memoryId)}`, { method: "DELETE" }),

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
    const res = await request<{ publications?: SpaceMemoryPublication[] }>(
      `${spacePublicationsPath(spaceId)}${buildQuery(params)}`,
    );
    return res.publications ?? [];
  },
  publishSpaceMemory: (
    spaceId: string,
    input: PublishSpaceMemoryInput,
  ): Promise<SpaceMemoryPublication> =>
    request<SpaceMemoryPublication>(spacePublicationsPath(spaceId), send("POST", input)),
  correctSpaceMemory: (
    spaceId: string,
    pubId: string,
    input: CorrectSpaceMemoryInput,
  ): Promise<SpaceMemoryPublication> =>
    request<SpaceMemoryPublication>(
      spacePublicationsPath(spaceId, pubId),
      send("PATCH", { supersede: true, ...input }),
    ),
  withdrawSpaceMemory: (spaceId: string, pubId: string): Promise<SpaceMemoryPublication> =>
    request<SpaceMemoryPublication>(spacePublicationsPath(spaceId, pubId), { method: "DELETE" }),
});

export type MemoryApi = ReturnType<typeof createMemoryApi>;

/** Something remembered: the owner's own, or a Space's. */
export type MemoryEntry =
  | { scope: "private"; item: OwnerMemoryItem }
  | { scope: "space"; spaceId: string; item: SpaceMemoryPublication };

export const memoryScopeLine = {
  private: "Only you and your Bots can read it.",
  space: "Everyone in this Space and every Bot here can read it.",
};
export const memoryDeleteLine = {
  private: "Your Bots stop seeing it. This can't be undone.",
  space: "Everyone in this Space and its Bots stop seeing it. This can't be undone.",
};

/** What the owner can read: their own, and what these Spaces keep. */
export async function listMemory(
  api: MemoryApi,
  spaceIds: readonly string[],
): Promise<MemoryEntry[]> {
  const [mine, ...shared] = await Promise.all([
    api.listPrivateMemory(),
    ...spaceIds.map((id) => api.listSpacePublications(id)),
  ]);
  return [
    ...mine.map((item): MemoryEntry => ({ scope: "private", item })),
    ...shared.flatMap((items, at) =>
      items.map((item): MemoryEntry => ({ scope: "space", spaceId: spaceIds[at]!, item })),
    ),
  ];
}

/** Saves new or changed text. A change is refused when someone else changed it after it was read. */
export async function saveMemory(
  api: MemoryApi,
  { title, body, spaceId }: { title: string; body: string; spaceId?: string },
  before?: MemoryEntry,
): Promise<MemoryEntry> {
  const text = { title: title.trim(), body: body.trim() };
  const change = { ...text, expected_revision: before?.item.revision };
  if (!spaceId)
    return {
      scope: "private",
      item: before
        ? await api.updatePrivateMemory(before.item.id, change)
        : await api.createPrivateMemory(text),
    };
  return {
    scope: "space",
    spaceId,
    item: before
      ? await api.correctSpaceMemory(spaceId, before.item.id, change)
      : await api.publishSpaceMemory(spaceId, text),
  };
}

/** The list with a saved entry first. A Space keeps a corrected version as a new entry, so the old one goes. */
export const withSavedMemory = (
  entries: readonly MemoryEntry[],
  saved: MemoryEntry,
  beforeId?: string,
): MemoryEntry[] => [
  saved,
  ...entries.filter(({ item }) => item.id !== saved.item.id && item.id !== beforeId),
];

export const deleteMemory = (api: MemoryApi, entry: MemoryEntry): Promise<unknown> =>
  entry.scope === "space"
    ? api.withdrawSpaceMemory(entry.spaceId, entry.item.id)
    : api.deletePrivateMemory(entry.item.id);
