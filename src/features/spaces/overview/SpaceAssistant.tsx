import { useEffect } from "react";
import { PaneLoading } from "@misty/ui";
import { SpaceChatEntry } from "@/features/spaces/chat/SpaceChatEntry";
import { syncHubAgent } from "@/features/spaces/agent_workspace/hub_channel";
import { useSpaceHub } from "@/features/spaces/agent_workspace/hub_resources";

export default function SpaceAssistant(props: {
  spaceId: string;
  spaceName: string;
  workspaceTabId?: string;
}) {
  const { spaceId } = props;
  const { data, error, reload } = useSpaceHub(spaceId);
  useEffect(() => {
    if (data?.agent_id) void syncHubAgent(spaceId, data).catch(() => undefined);
  }, [spaceId, data]);
  if (!data?.conversation_id)
    return (
      <PaneLoading
        label="Opening main"
        error={error || data ? "Couldn’t open main." : null}
        onRetry={() => void reload()}
      />
    );
  return <SpaceChatEntry {...props} assistantChannel={data.conversation_id} />;
}
