import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { useProjectRepositoryStore } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import {
  getLocalRepositories,
  subscribeLocalRepositories,
} from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import { getWorkspaceCatalog, subscribeWorkspaceCatalog } from "./catalog";
import type { Owner } from "./open_workspace";
import { getWorkspaceFolders, subscribeWorkspaceFolders } from "./workspace_folder";

/** The folders on SSH servers that are open here now, as addresses. */
function onServers(scope: string): string[] {
  const folders = getWorkspaceFolders(scope);
  const projects = useProjectRepositoryStore.getState().byProjectId;
  const open = [
    ...getLocalRepositories(scope).flatMap(({ path, hidden }) => (hidden ? [] : [path])),
    ...getWorkspaceCatalog(scope).items.flatMap(({ id, projectId, archived }) =>
      archived ? [] : [folders?.[id] ?? (projectId ? projects[projectId] : undefined)],
    ),
  ];
  const addresses = open.filter((path) => parseRemoteFolder(path)?.kind === "ssh");
  return [...new Set(addresses as string[])].sort();
}

/** Tells the background program which folders the owner's other devices may open, also while Misty is closed. */
export const shareFolders = ({ account, scope }: Owner) =>
  invoke<void>("space_folders_share", { account, ssh: onServers(scope) });

/** Keeps that list up to date. A folder here is linked by the app's native side, which shares it by itself. */
export function followSharedFolders(owner: Owner): () => void {
  let shared: string | undefined;
  const update = () => {
    const now = onServers(owner.scope).join("\n");
    if (now === shared) return;
    shared = now;
    shareFolders(owner).catch((error: unknown) => {
      shared = undefined;
      console.warn("Your other devices don't have the current list of linked folders.", error);
    });
  };
  update();
  const stops = [
    subscribeWorkspaceCatalog(update),
    subscribeWorkspaceFolders(update),
    subscribeLocalRepositories(update),
    useProjectRepositoryStore.subscribe(update),
  ];
  return () => {
    for (const stop of stops) stop();
  };
}
