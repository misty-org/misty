import { CircleSlash, FolderPlus } from "lucide-react";
import { ActivityRow, MenuCheckItem, MenuItem, PaneLoading, Text, notify } from "@misty/ui";
import { useCachedResource, refreshWatchedCachedResources } from "@/api/cache/cached_resource";
import { pickPaths } from "@/shared/lib/file_pick";
import { disk, FileNameIcon, type FolderGrant } from "@/features/files";
import { giveFolderTo } from "@/features/agents/grants/GiveFolderDialog";
import { hasTauriInternals } from "@/shared/platform/tauri";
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

export function AgentFolders({
  agentId,
  editable = true,
  onOpen,
}: {
  agentId: string;
  editable?: boolean;
  onOpen?(): void;
}) {
  const native = hasTauriInternals();
  const grants = useFolderGrants(native ? agentId : "");
  if (!native)
    return (
      <Text wrap tone="muted">
        Open Misty on your device to manage folder access.
      </Text>
    );
  return (
    <div className="flex flex-col">
      <Text size="meta" tone="muted" wrap>
        Folder access applies to this agent on this device.
      </Text>
      {grants.loading || grants.error != null ? (
        <PaneLoading
          inline
          label="Folders"
          what="folders"
          error={grants.error != null ? "Folders couldn’t load." : undefined}
          onRetry={() => void grants.reload()}
        />
      ) : null}
      {(grants.data ?? []).map((grant) => (
        <ActivityRow
          key={grant.id}
          leading={
            <FileNameIcon name={grant.root.split(/[\\/]/).pop() || grant.root} kind="folder" />
          }
          label={grant.root}
          value={grant.caps === "read" ? "Read-only" : "Editable"}
          onOpen={onOpen}
          menuLabel={`${grant.root.split(/[\\/]/).pop() || grant.root} actions`}
          menu={editable ? <GrantMenu grant={grant} /> : undefined}
        />
      ))}
      {editable && (
        <ActivityRow icon={FolderPlus} label="Add" onOpen={() => void addFolder(agentId)} />
      )}
    </div>
  );
}
