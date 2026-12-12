import { invoke } from "@/shared/platform/native_invoke";
import { safeTauriAssetUrl } from "@/shared/platform/tauri";

export interface FileVersion {
  id: number;
  size: number;
  atMs: number;
  who: "person" | "agent" | "files" | string;
}

export interface FolderGrant {
  id: string;
  agentId: string;
  root: string;
  caps: "read" | "read_write";
  label: string;
  createdAt: number;
  revokedAt: number | null;
}

export interface RecentFolder {
  path: string;
  name: string;
}

export const disk = {
  readBytes: (path: string) => invoke<ArrayBuffer>("files_read_bytes", { path }),
  giveFolder: (request: { agentId: string; path: string; writes?: boolean; label?: string }) =>
    invoke<FolderGrant>("agent_file_grant_create", { request }),
  folderGrants: (agentId?: string) =>
    invoke<FolderGrant[]>("agent_file_grants_list", { agentId: agentId ?? null }),
  removeFolderGrant: (id: string) => invoke<void>("agent_file_grant_revoke", { id }),
  recentFolders: () => invoke<RecentFolder[]>("agent_recent_folders"),
  versions: (path: string) => invoke<FileVersion[]>("files_versions", { path }),
  restoreVersion: (path: string, id: number) => invoke<void>("files_version_restore", { path, id }),
  versionCopy: (path: string, id: number) => invoke<string>("files_version_copy", { path, id }),
  setVersionsLimit: (bytes: number | null) => invoke<void>("files_set_versions_limit", { bytes }),
  agentDeleteOn: () => invoke<boolean>("files_agent_delete_status"),
  allowAgentDelete: () => invoke<boolean>("files_agent_delete_allow"),
  stopAgentDelete: () => invoke<void>("files_agent_delete_stop"),
};

export function fileUrl(path: string, modifiedMs: number): string {
  const query = new URLSearchParams({ kind: "file", v: String(modifiedMs) });
  return `${safeTauriAssetUrl(path, "misty-disk")}?${query.toString()}`;
}
