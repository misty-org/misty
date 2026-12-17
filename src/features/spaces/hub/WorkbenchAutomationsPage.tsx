import { useState, useEffect } from "react";
import { ChoiceGroup, ErrorState, PaneLoading, Text } from "@misty/ui";
import { agentThreadPath } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useSpaceConversationList } from "@/features/spaces/chat/space_conversations_resource";
import { HubAutomation } from "./HubAutomation";
import type { AutomationMode } from "./hub_automation";

// This surface never targets Human Chats. A run opens its own private agent thread.
export function WorkbenchAutomationsPage({
  spaceId,
  mode: requested,
  onModeChange,
  onEditingChange,
}: {
  spaceId: string;
  mode?: AutomationMode;
  onModeChange?: (mode: AutomationMode) => void;
  onEditingChange?: (editing: boolean) => void;
}) {
  const [current, setMode] = useState<AutomationMode>(requested ?? "schedules");
  const [editing, setEditing] = useState(false);
  // Keep the open editor mounted if history or a command changes the section.
  const mode = editing ? current : (requested ?? current);
  if (mode !== current) setMode(mode);
  useEffect(() => {
    onEditingChange?.(editing);
    return () => onEditingChange?.(false);
  }, [editing, onEditingChange]);
  const { data, error, reload } = useSpaceConversationList(spaceId);
  const channels = (data ?? []).filter(
    (channel) =>
      channel.space_id === spaceId &&
      channel.kind === "agent" &&
      channel.audience === "single" &&
      channel.readable !== false &&
      !channel.archived_at,
  );
  return (
    <main
      aria-label="Automations"
      className="@container/automations flex min-h-0 min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-4"
    >
      <div className="flex min-w-0 flex-col gap-2 @md/automations:flex-row @md/automations:items-center @md/automations:justify-between">
        <Text size="page" weight="semibold">
          Automations
        </Text>
        <ChoiceGroup
          label="Automation type"
          value={mode}
          disabled={editing}
          onChange={onModeChange ?? setMode}
          options={[
            { value: "schedules", label: "Schedules" },
            { value: "events", label: "Events" },
            { value: "runs", label: "Runs" },
            { value: "workflows", label: "Workflows" },
          ]}
        />
      </div>
      <Text size="meta" tone="muted" wrap>
        Runs use the local CLI on the selected computer. Results stay in a private agent thread.
      </Text>
      {error ? (
        <ErrorState
          title="Couldn’t load agent channels"
          action={{ label: "Retry", onClick: () => void reload({ force: true }) }}
        />
      ) : !data ? (
        <PaneLoading label="Loading agent channels" />
      ) : null}
      {mode === "workflows" || (data && !error) ? (
        <HubAutomation
          mode={mode}
          onEditingChange={setEditing}
          spaceId={spaceId}
          channels={error ? [] : channels}
          openThread={(channel, thread) =>
            requestOpenRoute(agentThreadPath(spaceId, channel, thread), true)
          }
        />
      ) : null}
    </main>
  );
}
