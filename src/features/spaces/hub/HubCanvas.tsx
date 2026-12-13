import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { notify, RowGroupStack } from "@misty/ui";
import { conversationPath, type SpaceConversation } from "@/features/spaces";
import { useChannelDevicesStore } from "@/features/agents/channel-threads/channel_hosting";
import { useDefaultEngine } from "@/features/agents/engines/default_engine";
import { setUpHub } from "./hub_channel";
import { HubFlowCanvas } from "./HubFlowCanvas";
import type { HubLayerId } from "./hub_sprites";
import { HubLayerPopover } from "./HubSettingsSheet";
import { HubTaskList } from "./HubTaskList";
import { collectHubTasks } from "./hub_tasks";
import { hubVoiceOptions, defaultHubVoiceId } from "./hub_options";
import {
  hubAPI,
  normalizeHubAppearance,
  type SpaceHub,
  type SpaceHubMemory,
  type SpaceHubMessage,
} from "./hub_api";

const defaultSkills = ["docs", "sheets", "slides", "research", "channels"];

function voiceLabelFor(voiceId?: string): string {
  const id = voiceId || defaultHubVoiceId;
  const found = hubVoiceOptions.find((v) => v.value === id);
  return found ? found.label.split(" (")[0]! : "Default";
}

export function HubCanvas({
  spaceId,
  hub,
  conversations,
  memories,
  messages = [],
  onUpdated,
  onMemoriesChanged,
  onConversationsChanged,
  onMessagesChanged,
}: {
  spaceId: string;
  hub: SpaceHub;
  conversations: SpaceConversation[];
  memories: SpaceHubMemory[];
  messages?: SpaceHubMessage[];
  onUpdated: (next: SpaceHub) => void;
  onMemoriesChanged: () => void;
  onConversationsChanged: () => void;
  onMessagesChanged?: () => void;
}) {
  const navigate = useNavigate();
  const { engine } = useDefaultEngine();
  const appearance = useMemo(() => normalizeHubAppearance(hub.appearance), [hub.appearance]);
  const skills = hub.skills ?? defaultSkills;
  const [openLayer, setOpenLayer] = useState<HubLayerId | null>(null);
  const [enabling, setEnabling] = useState(false);
  const devicesByChannel = useChannelDevicesStore((s) => s.byChannel);
  const loadDevices = useChannelDevicesStore((s) => s.load);

  const openChannel = (id: string) => navigate(conversationPath(spaceId, { id }));

  const agentChannels = useMemo(
    () => conversations.filter((c) => c.kind === "agent" && !c.is_orchestrator && !c.archived_at),
    [conversations],
  );

  useEffect(() => {
    for (const channel of agentChannels) {
      if (!devicesByChannel[channel.id]) {
        void loadDevices(spaceId, channel.id).catch(() => undefined);
      }
    }
  }, [spaceId, agentChannels, devicesByChannel, loadDevices]);

  const activeChannelIds = useMemo(() => {
    const tasks = collectHubTasks(messages);
    const active = new Set<string>();
    for (const t of tasks) {
      if (t.state === "started" || t.state === "queued") active.add(t.channelId);
    }
    return active;
  }, [messages]);

  const turnOnHub = async () => {
    if (!hub.conversation_id && !engine) {
      notify({ message: "Set up an engine in Settings first.", tone: "error" });
      return;
    }
    setEnabling(true);
    try {
      const updated = hub.conversation_id
        ? await hubAPI.update(spaceId, { enabled: true })
        : await setUpHub(spaceId, hub, engine!.id);
      onUpdated(updated);
      onConversationsChanged();
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not turn on Hub",
        tone: "error",
      });
    } finally {
      setEnabling(false);
    }
  };

  return (
    <div className="relative flex h-full min-h-0 flex-1 flex-col overflow-hidden">
      <div className="flex min-h-0 flex-1 flex-col overflow-auto">
        <HubFlowCanvas
          appearance={appearance}
          name={hub.name}
          enabled={hub.enabled && Boolean(hub.conversation_id)}
          enabling={enabling}
          onTurnOn={() => void turnOnHub()}
          llmLabel={engine?.name ?? "No engine"}
          voiceLabel={voiceLabelFor(hub.voice_id)}
          memoryCount={memories.length}
          skillCount={skills.length}
          agentChannels={agentChannels}
          devicesByChannel={devicesByChannel}
          activeChannelIds={activeChannelIds}
          openLayer={openLayer}
          renderLayerPopover={(layer, trigger, placement) => (
            <HubLayerPopover
              spaceId={spaceId}
              hub={hub}
              appearance={appearance}
              skills={skills}
              agentChannels={agentChannels}
              memories={memories}
              layer={layer}
              open={openLayer === layer}
              onOpenChange={(next) => {
                if (next) setOpenLayer(layer);
                else if (openLayer === layer) setOpenLayer(null);
              }}
              side={placement?.side}
              align={placement?.align}
              trigger={trigger}
              onUpdated={onUpdated}
              onMemoriesChanged={onMemoriesChanged}
              onConversationsChanged={onConversationsChanged}
              onOpenChannel={(channel) => {
                setOpenLayer(null);
                navigate(conversationPath(spaceId, channel));
              }}
            />
          )}
          onOpenChannel={openChannel}
        />

        <div className="mx-auto w-full max-w-3xl px-5 pb-6">
          <RowGroupStack>
            <HubTaskList
              spaceId={spaceId}
              messages={messages}
              conversations={conversations}
              onOpenChannel={openChannel}
              onMutated={() => {
                onConversationsChanged();
                onMessagesChanged?.();
              }}
            />
          </RowGroupStack>
        </div>
      </div>
    </div>
  );
}
