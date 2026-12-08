import { useEffect, useState } from "react";
import { FolderPlus } from "lucide-react";
import { Button, PaneLoading, useNotice } from "@misty/ui";
import { refreshWatchedCachedResources, useCachedResource } from "@/api/cache/cached_resource";
import { GiveFolderDialog } from "@/features/agents/grants/GiveFolderDialog";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { disk, type FolderGrant } from "@/features/files";
import { DesktopSettingsRow as Row, useSettingsSectionAction } from "@/features/settings";
import { pickPaths } from "@/shared/lib/file_pick";
import { hasTauriInternals } from "@/shared/platform/tauri";

const nameOf = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

function grantLine(grant: FolderGrant, agent: string) {
  return grant.caps === "read_write" ? `${agent} can read and change it` : `${agent} can read it`;
}

export function FoldersSection() {
  const native = hasTauriInternals();
  const listing = useCachedResource(native ? "agents/folder-grants:all" : null, () =>
    disk.folderGrants(),
  );
  const accountId = useAgentAccountId();
  const agents = usePersonalAgentsStore((state) => state.agents);
  useEffect(() => {
    if (accountId && !usePersonalAgentsStore.getState().agents.length)
      void usePersonalAgentsStore.getState().load(accountId);
  }, [accountId]);
  const [adding, setAdding] = useState<string | null>(null);
  const [working, setWorking] = useState("");
  const [error, setError] = useState("");
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const reload = () => refreshWatchedCachedResources("agents/folder-grants:");
  const add = async () => {
    try {
      const [path] = await pickPaths({ folders: true, title: "Add a folder" });
      if (path) setAdding(path);
    } catch {
      setError("The folder couldn't be picked. Try again.");
    }
  };
  useSettingsSectionAction(
    native
      ? { label: "Add folder", icon: FolderPlus, showLabel: true, onSelect: () => void add() }
      : undefined,
  );
  if (!native) return null;
  if (listing.loading && !listing.data) return <PaneLoading label="Folders" inline />;
  const grants = listing.data ?? [];
  const remove = async (grant: FolderGrant) => {
    setWorking(grant.id);
    try {
      await disk.removeFolderGrant(grant.id);
      await reload();
    } catch {
      setError("The folder couldn't be removed. Try again.");
    } finally {
      setWorking("");
    }
  };
  return (
    <>
      {grants.length ? null : <Row label="No folders yet">{null}</Row>}
      {grants.map((grant) => (
        <Row
          key={grant.id}
          label={nameOf(grant.root)}
          description={grantLine(
            grant,
            agents.find((agent) => agent.id === grant.agentId)?.name ?? "An agent",
          )}
        >
          <Button disabled={Boolean(working)} onClick={() => void remove(grant)}>
            Remove
          </Button>
        </Row>
      ))}
      {adding ? (
        <GiveFolderDialog
          path={adding}
          onClose={() => setAdding(null)}
          onGiven={() => void reload()}
        />
      ) : null}
    </>
  );
}
