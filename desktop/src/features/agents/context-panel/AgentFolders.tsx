import { CircleSlash } from "lucide-react";
import { MenuCheckItem, MenuItem, notify } from "@misty-ui/desktop";
import { useCachedResource, refreshWatchedCachedResources } from "@/api/cache/cachedResource";
import { pickPaths } from "@/shared/lib/filePick";
import { disk, type FolderGrant } from "@/features/file-access";
import { giveFolderTo } from "@/features/agents/grants/GiveFolderDialog";
export const folderGrantsKey = (agentId: string) => `agents/folder-grants:${agentId}`;

export function useFolderGrants(agentId: string) {
  return useCachedResource(agentId ? folderGrantsKey(agentId) : null, () =>
    disk.folderGrants(agentId),
  );
}

export const reloadFolderGrants = () => refreshWatchedCachedResources("agents/folder-grants:");

export async function addFolder(agentId: string) {
  const [path] = await pickPaths({ folders: true, title: "Add a folder" });
  if (path && (await giveFolderTo(agentId, path))) await reloadFolderGrants();
}

export function GrantMenu({ grant }: { grant: FolderGrant }) {
  const act = (work: Promise<unknown>, fallback: string) =>
    void work.then(reloadFolderGrants, (cause: unknown) =>
      notify({ message: cause instanceof Error ? cause.message : fallback, tone: "error" }),
    );
  return (
    <>
      <MenuCheckItem
        label="Read-only"
        checked={grant.caps === "read"}
        onCheckedChange={(readOnly) =>
          act(
            disk.giveFolder({ agentId: grant.agentId, path: grant.root, writes: !readOnly }),
            "The folder's access couldn't be changed.",
          )
        }
      />
      <MenuItem
        icon={CircleSlash}
        label="Revoke"
        onSelect={() => act(disk.removeFolderGrant(grant.id), "The folder couldn't be removed.")}
      />
    </>
  );
}
