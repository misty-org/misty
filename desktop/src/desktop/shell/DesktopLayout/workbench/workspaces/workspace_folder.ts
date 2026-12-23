import { useCallback, useEffect, useState } from "react";
import { invoke } from "@/native/invoke";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { pickPaths } from "@/shared/lib/file_pick";
import { isAbsoluteFolder, parseRemoteFolder } from "@/shared/lib/remote_folder";
import { isOfflineError, useRemoteOnline } from "@/features/editor";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";

// A path is only a local preference. It is never included in routes, Space
// projects, the catalog, or a new grant without a person's explicit action.
const folders = createDeviceSettingMap<Record<string, string>>({
  scope: "shell.workspace-folders.v1",
  keyOf: accountGlobalKey,
  normalize(raw) {
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return;
    return Object.fromEntries(
      Object.entries(raw).filter(
        ([id, path]) =>
          /^local-[a-f0-9-]{36}$/.test(id) && typeof path === "string" && isAbsoluteFolder(path),
      ),
    );
  },
});
export const useWorkspaceFolders = folders.useEntry;
export function getWorkspaceFolders(scope: string) {
  return folders.get(scope);
}
export function useWorkspaceFolder(scope: string, id?: string) {
  const map = folders.useEntry(id ? scope : undefined);
  return id && map && Object.hasOwn(map, id) ? map[id] : undefined;
}
export function bindWorkspaceFolder(scope: string, id: string, path: string | undefined) {
  if (path && !isAbsoluteFolder(path)) throw new Error("Choose an absolute folder path.");
  folders.set(scope, (previous = {}) => {
    const next = { ...previous };
    if (path) next[id] = path;
    else delete next[id];
    return next;
  });
}

export interface WorkspaceGit {
  repo_root: string;
  repo_name: string;
  branch: string | null;
  bare: boolean;
  linked_worktree: boolean;
  ahead: number | null;
  behind: number | null;
}
export interface WorkspaceFolder {
  path: string;
  git: WorkspaceGit | null;
}
export const lastSegment = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
export function folderSourceName(folder: WorkspaceFolder) {
  return (
    (folder.git?.linked_worktree && folder.git.branch?.replace(/^refs\/heads\//, "")) ||
    lastSegment(folder.path)
  );
}

// The host checks the account's live linked roots. A Git ancestor does not
// authorize access to siblings of a granted subfolder.
export async function readWorkspaceFolder(account: string, path: string): Promise<WorkspaceFolder> {
  if (!account || !isAbsoluteFolder(path)) throw new Error("Choose a folder.");
  const info = await invoke<WorkspaceGit | null>("host_git_info", { account, path });
  return { path, git: info?.repo_root === path && !info.bare ? info : null };
}
export async function pickWorkspaceFolder(
  account: string,
  spaceId: string | null,
  current: () => boolean,
  title = "Choose a workspace folder",
) {
  const [path] = await pickPaths({ folders: true, title });
  if (!path || !current()) return;
  try {
    const folder = await readWorkspaceFolder(account, path);
    return current() ? folder : undefined;
  } catch (error) {
    if (!current()) return;
    if (failureText(error) !== "That path isn't in a linked folder.") throw error;
  }
  const proposed = await invoke<string>("space_folder_grant_scope", { path });
  if (!current()) return;
  if (proposed !== path)
    throw new Error("Misty couldn't link only this folder. Choose an already linked folder.");
  const granted = await invoke<string | null>("space_folder_grant", {
    account,
    space: spaceId || "personal",
    path,
  });
  if (!current() || !granted) return;
  if (granted !== path) throw new Error("The linked folder changed. Select its real location.");
  const folder = await readWorkspaceFolder(account, granted);
  return current() ? folder : undefined;
}
export function useVerifiedFolder(account: string, path?: string) {
  const [revision, setRevision] = useState(0);
  const refresh = useCallback(() => setRevision((v) => v + 1), []);
  // A computer that is back may have the folder again.
  const online = useRemoteOnline(parseRemoteFolder(path)?.hostId);
  const [snapshot, setSnapshot] = useState<{
    account: string;
    path: string;
    revision: number;
    folder?: WorkspaceFolder;
    error?: string;
  }>();
  useEffect(() => {
    if (!account || !path) return;
    let active = true;
    const owner = { account, path, revision };
    void readWorkspaceFolder(account, path).then(
      (folder) => {
        if (active) setSnapshot({ ...owner, folder });
      },
      (cause) => {
        if (!active) return;
        // Work goes on with what was read while the folder's computer is away.
        setSnapshot((before) =>
          before?.folder?.path === path && before.account === account && isOfflineError(cause)
            ? { ...owner, folder: before.folder }
            : { ...owner, error: failureText(cause) },
        );
      },
    );
    return () => {
      active = false;
    };
  }, [account, path, revision, online]);
  const result = snapshot?.account === account && snapshot.path === path ? snapshot : undefined;
  return {
    folder: result?.folder,
    error: result?.error,
    refresh,
    busy: Boolean(path && account && (!result || result.revision !== revision)),
  };
}
