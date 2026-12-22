import { invoke } from "@tauri-apps/api/core";
import { hasTauriInternals } from "@/shared/platform/tauri";

export interface WorkspaceMemoryFile {
  name: string;
  relativePath: string;
  content: string;
  sizeBytes: number;
  modifiedAtMs: number;
}

export interface WorkspaceMemorySearchHit {
  file: string;
  title: string;
  snippet: string;
}

export const workspaceMemoryAPI = {
  list(workspaceFolder: string): Promise<WorkspaceMemoryFile[]> {
    if (!hasTauriInternals() || !workspaceFolder) return Promise.resolve([]);
    return invoke<WorkspaceMemoryFile[]>("workspace_memory_list", { workspaceFolder });
  },
  read(workspaceFolder: string, relativePath: string): Promise<WorkspaceMemoryFile> {
    return invoke<WorkspaceMemoryFile>("workspace_memory_read", {
      workspaceFolder,
      relativePath,
    });
  },
  write(
    workspaceId: string,
    workspaceFolder: string,
    relativePath: string,
    content: string,
  ): Promise<WorkspaceMemoryFile> {
    return invoke<WorkspaceMemoryFile>("workspace_memory_write", {
      workspaceId,
      workspaceFolder,
      relativePath,
      content,
    });
  },
  delete(workspaceId: string, workspaceFolder: string, relativePath: string): Promise<void> {
    return invoke("workspace_memory_delete", {
      workspaceId,
      workspaceFolder,
      relativePath,
    });
  },
  search(workspaceId: string, query: string, limit = 20): Promise<WorkspaceMemorySearchHit[]> {
    if (!hasTauriInternals()) return Promise.resolve([]);
    return invoke<WorkspaceMemorySearchHit[]>("workspace_memory_search", {
      workspaceId,
      query,
      limit,
    });
  },
  setGitTracking(workspaceFolder: string, trackInGit: boolean): Promise<boolean> {
    return invoke<boolean>("workspace_memory_set_git_tracking", {
      workspaceFolder,
      trackInGit,
    });
  },
};
