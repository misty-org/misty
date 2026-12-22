import { invoke } from "@tauri-apps/api/core";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { memoryAPI } from "./memory_api";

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
  search(
    workspaceId: string,
    query: string,
    limit = 20,
  ): Promise<WorkspaceMemorySearchHit[]> {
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

/**
 * Non-destructive migration helper: exports legacy server-backed Space/Channel memory
 * files into `<workspace-root>/.misty/memory/imported/<name>` without deleting server data.
 */
export async function exportLegacyMemoriesToWorkspace(
  spaceId: string,
  channelId: string,
  workspaceId: string,
  workspaceFolder: string,
): Promise<{ exported: number; files: string[] }> {
  const legacy = await memoryAPI.list(spaceId, channelId);
  const exportedFiles: string[] = [];
  for (const file of legacy) {
    const safeName = file.name.replace(/[^a-zA-Z0-9._-]/g, "-");
    const relPath = `imported/${safeName.endsWith(".md") ? safeName : `${safeName}.md`}`;
    await workspaceMemoryAPI.write(workspaceId, workspaceFolder, relPath, file.content);
    exportedFiles.push(relPath);
  }
  return { exported: exportedFiles.length, files: exportedFiles };
}
