import { agentThreadPath } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { HubAutomation } from "./HubAutomation";
import { Clock, History, Workflow } from "lucide-react";
import { useState } from "react";
import { Button } from "@misty/ui";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
type TabId = "workflows" | "schedules" | "runs";

export function HubWorkflowsPanel({
  spaceId,
  channels,
}: {
  spaceId: string;
  channels: SpaceConversation[];
}) {
  const [tab, setTab] = useState<TabId>("workflows");
  return (
    <div
      className="flex flex-col gap-3"
      onClick={(event) => event.stopPropagation()}
      aria-label="Workflows and automation"
    >
      <div className="flex items-center gap-1 overflow-x-auto pb-2">
        {(
          [
            { id: "workflows", label: "Workflows", icon: Workflow },
            { id: "schedules", label: "Schedules", icon: Clock },
            { id: "runs", label: "Runs", icon: History },
          ] as const
        ).map((item) => {
          const active = tab === item.id;
          return (
            <Button
              key={item.id}
              size="sm"
              variant={active ? "secondary" : "quiet"}
              aria-pressed={active}
              icon={item.icon}
              onClick={() => setTab(item.id)}
            >
              {item.label}
            </Button>
          );
        })}
      </div>

      <HubAutomation
        mode={tab}
        spaceId={spaceId}
        channels={channels}
        openThread={(channel, thread) =>
          requestOpenRoute(agentThreadPath(spaceId, channel, thread), true)
        }
      />
    </div>
  );
}
