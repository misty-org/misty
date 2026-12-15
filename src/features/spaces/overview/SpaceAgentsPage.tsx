import { useSearchParams } from "react-router-dom";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { AgentWorkspace } from "./AgentWorkspace";

export function SpaceAgentsPage({ spaceId }: { spaceId: string }) {
  const [params] = useSearchParams();
  const canCreate = useSpaceCan(spaceId, "agents.make");
  return (
    <AgentWorkspace
      key={spaceId}
      initialAgent={params.get("agent")}
      spaceId={spaceId}
      canCreate={canCreate}
    />
  );
}
