import { useState } from "react";
import { Button, EmptyState, RowGroupSection, RowGroupStack } from "@misty/ui";
import { AgentPersonRows, NewAgentDialogOpen, useSpaceAgents } from "@/features/agents";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import { SpaceSettingsFrame, type SpaceSettingsNav } from "./SpaceSettingsFrame";

export function AgentsPage({ nav }: { nav: SpaceSettingsNav }) {
  const agents = useSpaceAgents(nav.space.id);
  const [making, setMaking] = useState(false);
  const canMake = nav.space.is_default || spaceCan(nav.space, "agents.make");
  return (
    <SpaceSettingsFrame
      nav={nav}
      title="Agents"
      actions={
        agents.length && canMake ? (
          <Button variant="primary" onClick={() => setMaking(true)}>
            New agent
          </Button>
        ) : null
      }
    >
      {agents.length ? (
        <RowGroupStack>
          <RowGroupSection title="Agents" count={agents.length}>
            <AgentPersonRows agents={agents} onOpen={nav.onClose} />
          </RowGroupSection>
        </RowGroupStack>
      ) : (
        <EmptyState
          title="No agents yet"
          action={canMake ? { label: "New agent", onClick: () => setMaking(true) } : undefined}
        />
      )}
      <NewAgentDialogOpen
        open={making}
        onOpenChange={setMaking}
        spaceId={nav.space.id}
        onMade={nav.onClose}
      />
    </SpaceSettingsFrame>
  );
}
