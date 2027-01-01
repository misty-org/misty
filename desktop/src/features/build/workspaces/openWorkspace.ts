import { Refused } from "@misty/agent-kit/host/refused";
import { isElsewhere } from "@misty/core/project/remoteFolder";
import { isOfflineError } from "@features/agents/remote-projects";
import { useProjectRepositoryStore } from "@features/spaces";
import { getWorkspaceCatalog } from "./catalog";
import { getWorkspaceFolders, readWorkspaceFolder } from "./workspaceFolder";

/** Whose app this is: the account, and the Space or profile its workspaces belong to. */
export interface Owner {
  account: string;
  scope: string;
}

/** A workspace another device named, with its folder. An agent never works in another folder when its own can't be opened. */
export async function openWorkspace(scope: string, account: string, id: string) {
  const workspace = getWorkspaceCatalog(scope).items.find((item) => item.id === id);
  if (!workspace) throw new Refused("That computer doesn't have this workspace anymore.");
  const { name, projectId } = workspace;
  const folder =
    getWorkspaceFolders(scope)?.[id] ??
    (projectId ? useProjectRepositoryStore.getState().byProjectId[projectId] : undefined);
  if (projectId && !folder)
    throw new Refused("That computer doesn't know this workspace's folder. Open it there once.");
  // A server is reached through this computer. Another computer is asked by itself.
  if (isElsewhere(folder))
    throw new Refused("This workspace is on another computer. Open it from there.");
  if (folder)
    await readWorkspaceFolder(account, folder).catch((error: unknown) => {
      if (isOfflineError(error)) throw error;
      throw new Refused("That computer can't open this workspace's folder.");
    });
  return { name, folder };
}
