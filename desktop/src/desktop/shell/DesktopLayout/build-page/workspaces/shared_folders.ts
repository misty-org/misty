import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { useProjectRepositoryStore } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import {
  getLocalRepositories,
  subscribeLocalRepositories,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { getWorkspaceCatalog, subscribeWorkspaceCatalog } from "./catalog";
import type { Owner } from "./open_workspace";
import { getWorkspaceFolders, subscribeWorkspaceFolders } from "./workspace_folder";

/** The folder each open workspace works in, by the workspace's ID. */
function openWorkspaces(scope: string): Record<string, string> {
  const folders = getWorkspaceFolders(scope);
  const projects = useProjectRepositoryStore.getState().byProjectId;
  return Object.fromEntries(
    getWorkspaceCatalog(scope).items.flatMap(({ id, projectId, archived }) => {
      const path = folders?.[id] ?? (projectId ? projects[projectId] : undefined);
      return archived || !path ? [] : [[id, path]];
    }),
  );
}

/** What the background program is told: the folders on SSH servers that are open here, and where each workspace is. */
function toShare(scope: string) {
  const opened = Object.entries(openWorkspaces(scope));
  const servers = [
    ...getLocalRepositories(scope).flatMap(({ path, hidden }) => (hidden ? [] : [path])),
    ...opened.map(([, path]) => path),
  ].filter((path) => parseRemoteFolder(path)?.kind === "ssh");
  return {
    ssh: [...new Set(servers)].sort(),
    workspaces: Object.fromEntries(opened.filter(([, path]) => !parseRemoteFolder(path)).sort()),
  };
}

/** Tells the background program which folders the owner's other devices may open, also while Misty is closed. */
export const shareFolders = ({ account, scope }: Owner) =>
  invoke<void>("space_folders_share", { account, ...toShare(scope) });

/** Keeps that list up to date. A folder here is linked by the app's native side, which shares it by itself. */
export function followSharedFolders(owner: Owner): () => void {
  let shared: string | undefined;
  const update = () => {
    const now = JSON.stringify(toShare(owner.scope));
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
