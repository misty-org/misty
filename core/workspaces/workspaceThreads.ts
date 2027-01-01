import type { ServerRequest } from "@misty/live/conversation/conversationsApi";

export interface OwnerWorkspaceThread {
  id: string;
  server_id: string;
  owner_user_id: string;
  workspace_id: string;
  name: string;
  git_branch?: string;
  worktree_path?: string;
  is_default: boolean;
  revision: number;
  archived_at?: string;
  created_at: string;
  updated_at: string;
}

/** A part of a workspace's work that its conversations are grouped under. */
export interface WorkspaceThread {
  id: string;
  workspaceId: string;
  name: string;
  gitBranch?: string;
  worktreePath?: string;
  isDefault: boolean;
  revision: number;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
}

export function threadFromApi(row: OwnerWorkspaceThread): WorkspaceThread {
  return {
    id: row.id,
    workspaceId: row.workspace_id,
    name: row.name,
    gitBranch: row.git_branch,
    worktreePath: row.worktree_path,
    isDefault: row.is_default,
    revision: row.revision,
    archivedAt: row.archived_at,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
  };
}

/** The thread every workspace starts with, until the server has one. */
export function defaultThreadFor(workspaceId: string): WorkspaceThread {
  const now = new Date().toISOString();
  return {
    id: `thr_default_${workspaceId}`,
    workspaceId,
    name: "General",
    isDefault: true,
    revision: 0,
    createdAt: now,
    updatedAt: now,
  };
}

/** The name as it is saved. It throws words to show when the name can't be used. */
export function threadName(
  threads: readonly WorkspaceThread[],
  name: string,
  /** The thread that gets the name, when it is there already. */
  own?: string,
): string {
  const trimmed = name.trim();
  if (!trimmed) throw new Error("Enter a unique thread name.");
  if (
    threads.some(
      (thread) =>
        thread.id !== own &&
        !thread.archivedAt &&
        thread.name.toLowerCase() === trimmed.toLowerCase(),
    )
  )
    throw new Error(`A thread named "${trimmed}" already exists in this workspace.`);
  return trimmed;
}

/** The thread a conversation shows under. One that was never put in a thread is in the default one. */
export function threadOf(
  threads: readonly WorkspaceThread[],
  mapped: string | undefined,
): WorkspaceThread | undefined {
  return (
    threads.find((thread) => thread.id === mapped) ??
    threads.find((thread) => thread.isDefault) ??
    threads[0]
  );
}

const pathOf = (workspaceId: string) => `/me/workspaces/${encodeURIComponent(workspaceId)}/threads`;

export async function listWorkspaceThreads(
  request: ServerRequest,
  workspaceId: string,
  includeArchived = false,
): Promise<OwnerWorkspaceThread[]> {
  const query = includeArchived ? "?include_archived=1" : "";
  const res = await request<{ threads: OwnerWorkspaceThread[] }>(pathOf(workspaceId) + query);
  return res.threads ?? [];
}

export function upsertWorkspaceThread(
  request: ServerRequest,
  workspaceId: string,
  input: {
    id?: string;
    name: string;
    gitBranch?: string | null;
    worktreePath?: string | null;
    isDefault?: boolean;
    archived?: boolean;
    expectedRevision?: number;
  },
): Promise<OwnerWorkspaceThread> {
  return request(pathOf(workspaceId), {
    method: "PUT",
    body: JSON.stringify({
      id: input.id ?? "",
      name: input.name,
      git_branch: input.gitBranch ?? undefined,
      worktree_path: input.worktreePath ?? undefined,
      is_default: input.isDefault,
      archived: input.archived,
      expected_revision: input.expectedRevision ?? 0,
    }),
  });
}

export async function deleteWorkspaceThread(
  request: ServerRequest,
  workspaceId: string,
  threadId: string,
): Promise<void> {
  await request(`${pathOf(workspaceId)}/${encodeURIComponent(threadId)}`, { method: "DELETE" });
}
