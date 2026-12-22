import { apiRequest } from "@/api/client/request";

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

export async function listWorkspaceThreads(
  workspaceId: string,
  includeArchived = false,
): Promise<OwnerWorkspaceThread[]> {
  const qs = includeArchived ? "?include_archived=1" : "";
  const res = await apiRequest<{ threads: OwnerWorkspaceThread[] }>(
    `/me/workspaces/${encodeURIComponent(workspaceId)}/threads${qs}`,
  );
  return res.threads ?? [];
}

export async function upsertWorkspaceThread(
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
  return apiRequest(`/me/workspaces/${encodeURIComponent(workspaceId)}/threads`, {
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
  workspaceId: string,
  threadId: string,
): Promise<void> {
  await apiRequest(
    `/me/workspaces/${encodeURIComponent(workspaceId)}/threads/${encodeURIComponent(threadId)}`,
    { method: "DELETE" },
  );
}

export async function syncConversationSession(input: {
  id: string;
  workspaceId: string;
  threadId?: string | null;
  deviceId: string;
  engineId: string;
  title: string;
  status?: string;
  activeRunId?: string | null;
  archived?: boolean;
  expectedRevision?: number;
}): Promise<{ id: string; revision: number }> {
  return apiRequest("/me/agent-sessions", {
    method: "PUT",
    body: JSON.stringify({
      id: input.id,
      workspace_id: input.workspaceId,
      thread_id: input.threadId ?? undefined,
      device_id: input.deviceId,
      engine_id: input.engineId,
      title: input.title,
      status: input.status ?? "idle",
      active_run_id: input.activeRunId ?? undefined,
      archived: input.archived,
      expected_revision: input.expectedRevision ?? 0,
    }),
  });
}

export async function deleteConversationSession(sessionId: string): Promise<void> {
  await apiRequest(`/me/agent-sessions/${encodeURIComponent(sessionId)}`, {
    method: "DELETE",
  });
}
