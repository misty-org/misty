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

/** What an agent may do in a folder: `ask` reads and asks before it changes something. */
export type FolderAllowed = "change" | "ask" | "read" | "never_change" | "nothing";

export interface FolderAccess {
  agentId: string;
  path: string;
  allowed: FolderAllowed;
}

export type FolderAnswer = "allow" | "once" | "deny";

export interface FolderQuestion {
  id: string;
  agentId: string;
  place: string;
  path: string;
  change: boolean;
  once: boolean;
}

/** Folders agents may use, and the versions kept of files they changed. */
export const disk = {
  readBytes: (path: string) => invoke<ArrayBuffer>("files_read_bytes", { path }),

  giveFolder: (request: { agentId: string; path: string; writes?: boolean; label?: string }) =>
    invoke<FolderGrant>("agent_file_grant_create", { request }),
  folderGrants: (agentId?: string) =>
    invoke<FolderGrant[]>("agent_file_grants_list", { agentId: agentId ?? null }),
  removeFolderGrant: (id: string) => invoke<void>("agent_file_grant_revoke", { id }),
  folderAccess: () => invoke<FolderAccess[]>("agent_folder_access_list", { agentId: null }),
  setFolderAccess: ({ agentId, path }: FolderAccess, allowed: FolderAllowed) =>
    invoke<void>("agent_folder_access_set", { agentId, path, allowed }),
  removeFolderAccess: ({ agentId, path }: FolderAccess) =>
    invoke<void>("agent_folder_access_remove", { agentId, path }),
  folderQuestion: () => invoke<FolderQuestion | null>("agent_folder_question"),
  answerFolderQuestion: (id: string, said: FolderAnswer) =>
    invoke<void>("agent_folder_answer", { id, said }),

  versions: (path: string) => invoke<FileVersion[]>("files_versions", { path }),
  restoreVersion: (path: string, id: number) => invoke<void>("files_version_restore", { path, id }),
  versionCopy: (path: string, id: number) => invoke<string>("files_version_copy", { path, id }),
};

export function fileUrl(path: string, modifiedMs: number): string {
  const query = new URLSearchParams({ kind: "file", v: String(modifiedMs) });
  return `${safeTauriAssetUrl(path, "misty-disk")}?${query.toString()}`;
}
