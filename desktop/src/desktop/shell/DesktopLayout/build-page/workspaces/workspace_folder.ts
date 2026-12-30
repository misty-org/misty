import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@/native/invoke";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { pickPaths } from "@/shared/lib/file_pick";
import { isAbsoluteFolder, parseRemoteFolder } from "@misty/work/project/remote_folder";
import {
  isOfflineError,
  resolveProjectTarget,
  useRemoteTargetHealth,
} from "@/features/remote-projects";
import { pickRemoteFolder } from "./remote_folder_pick";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import {
  placeFolder,
  useRepositoryRegistry,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";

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
export function useWorkspaceFolders(scope: string | undefined) {
  const kept = folders.useEntry(scope);
  const repositories = useRepositoryRegistry(scope);
  return useMemo(
    () => (kept && scope ? getWorkspaceFolders(scope) : undefined),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- both are what it reads
    [kept, repositories, scope],
  );
}
export function getWorkspaceFolders(scope: string) {
  const kept = folders.get(scope);
  return (
    kept &&
    Object.fromEntries(Object.entries(kept).map(([id, path]) => [id, placeFolder(scope, path)]))
  );
}
export const subscribeWorkspaceFolders = (listener: () => void) => folders.subscribe(listener);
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
  hostId = "local",
) {
  if (hostId !== "local") {
    const address = await pickRemoteFolder({ title, hostId, parent: true });
    return address && current() ? readWorkspaceFolder(account, address) : undefined;
  }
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
/** A folder on another computer the person picks here. It has to open before it is used. */
export async function pickFolderElsewhere(account: string, current: () => boolean) {
  const address = await pickRemoteFolder({ title: "Choose a folder on another computer" });
  return address && current() ? readWorkspaceFolder(account, address) : undefined;
}

/** What this computer's folders last read as, so a new chat in one doesn't open without it. */
const lastRead = new Map<string, WorkspaceFolder>();
const readKey = (account: string, path: string) => JSON.stringify([account, path]);

export function useVerifiedFolder(account: string, path?: string) {
  const [revision, setRevision] = useState(0);
  const refresh = useCallback(() => setRevision((v) => v + 1), []);
  // A computer that is back may have the folder again.
  const target = useMemo(
    () => (path && parseRemoteFolder(path) ? resolveProjectTarget(null, account, path) : undefined),
    [account, path],
  );
  const { online } = useRemoteTargetHealth(target);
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
        if (!parseRemoteFolder(path)) lastRead.set(readKey(account, path), folder);
        if (active) setSnapshot({ ...owner, folder });
      },
      (cause) => {
        lastRead.delete(readKey(account, path));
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
  // It is still being read again, so `busy` stays true until the answer is in.
  const known = result || !path ? undefined : lastRead.get(readKey(account, path));
  return {
    folder: result ? result.folder : known,
    error: result?.error,
    refresh,
    busy: Boolean(path && account && (!result || result.revision !== revision)),
  };
}
