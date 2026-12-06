import { useMemo } from "react";
import { EmptyState, RowGroupStack, SectionHeading } from "@misty/ui";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { MemoryFolders } from "./MemoryFolders";

export function ProjectMemory({ projectId }: { spaceId: string; projectId: string }) {
  const agents = usePersonalAgentsStore((state) => state.agents);
  const mine = useMemo(
    () => agents.filter((agent) => agent.project_id === projectId && !agent.system_managed),
    [agents, projectId],
  );
  if (!mine.length) return <EmptyState title="No agents in this project yet" />;
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <RowGroupStack className="p-4">
        <section className="grid gap-2">
          <SectionHeading title="Project memory" />
          <MemoryFolders place={{ projectId }} />
        </section>
        {mine.map((agent) => (
          <section key={agent.id} className="grid gap-2">
            <SectionHeading title={agent.name} />
            <MemoryFolders place={{ projectId, agentId: agent.id }} />
          </section>
        ))}
      </RowGroupStack>
    </div>
  );
}
