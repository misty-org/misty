import { ArchivedThreads, EmptyState } from "@misty/ui";
import { usePersonalAgentsStore } from "@/features/agents";
import { useHubThreads } from "./hub_live";
import {
  useArchiveActions,
  useArchiveScope,
  usePersonalArchive,
  type ArchiveScope,
} from "./thread_archive";

export function ArchivedThreadsSection() {
  const scope = useArchiveScope();
  if (!scope) return <EmptyState inline title="Select a Space to view its archived threads" />;
  return <ScopedArchive key={scope.key} scope={scope} />;
}

function ScopedArchive({ scope }: { scope: ArchiveScope }) {
  const shared = useHubThreads(scope.personal ? "" : scope.spaceId, true);
  const local = usePersonalArchive(scope);
  const reload = scope.personal ? local.reload : shared.reload;
  const actions = useArchiveActions(scope, reload);
  const profiles = usePersonalAgentsStore((state) =>
    state.accountId === scope.account ? state.agents : undefined,
  );
  const agents = new Map(
    (profiles ?? [])
      .filter((agent) => agent.space_id === scope.spaceId)
      .map((agent) => [agent.id, agent.name]),
  );
  const entries = (scope.personal ? local.rows : shared.threads) ?? [];
  return (
    <ArchivedThreads
      scopeLabel={
        scope.personal
          ? "Archived in Personal on this device."
          : "Your archived threads in " + scope.name + "."
      }
      onRefresh={() => void reload()}
      error={scope.personal ? local.error : shared.error}
      loading={
        scope.personal
          ? !local.rows && !local.error
          : shared.loading || (!shared.threads && !shared.error)
      }
      entries={entries.flatMap((row) => {
        if (!row.archived_at || !Number.isFinite(Date.parse(row.archived_at))) return [];
        const agent = row.agent_id ? agents.get(row.agent_id) : undefined;
        return [
          {
            key: JSON.stringify([row.conversation_id, row.id]),
            title: row.title || "Untitled thread",
            group: row.group_name || agent || scope.name,
            agent,
            archivedAt: row.archived_at,
            pending: actions.busy(row),
            restore: () => void actions.update(row, false),
          },
        ];
      })}
    />
  );
}
