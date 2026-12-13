import { useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { useTouch } from "@misty/ui";
import { conversationPath, type SpaceConversation } from "@/features/spaces";
import { CorePlanetSvg, type CoreLayerId } from "./HomePlanetSvg";
import { CoreFloatingComposer } from "./HomeFloatingComposer";
import { CoreSettingsSheet } from "./HomeSettingsSheet";
import { useCoreModel, useCoreSpeechModel } from "./home_choices";
import { sttOptions } from "./home_options";
import {
  normalizeCoreAppearance,
  type SpaceCoreMemory,
  type SpaceOrchestrator,
} from "./home_api";

const defaultSkills = ["docs", "sheets", "slides", "research", "channels"];

export function CoreDiagramCanvas({
  spaceId,
  core,
  conversations,
  memories,
  onUpdated,
  onMemoriesChanged,
  onConversationsChanged,
}: {
  spaceId: string;
  core: SpaceOrchestrator;
  conversations: SpaceConversation[];
  memories: SpaceCoreMemory[];
  onUpdated: (next: SpaceOrchestrator) => void;
  onMemoriesChanged: () => void;
  onConversationsChanged: () => void;
}) {
  const navigate = useNavigate();
  const touch = useTouch();
  const appearance = useMemo(() => normalizeCoreAppearance(core.appearance), [core.appearance]);
  const skills = core.skills ?? defaultSkills;
  const [openLayer, setOpenLayer] = useState<CoreLayerId | null>(null);
  const llmModel = useCoreModel(spaceId);
  const speechModel = useCoreSpeechModel(spaceId);
  const speechLabel =
    sttOptions.find((option) => option.value === speechModel)?.label ?? speechModel;

  const openChannel = (id: string) => navigate(conversationPath(spaceId, { id }));

  const agentChannels = conversations.filter(
    (c) => c.kind === "agent" && !c.is_orchestrator && !c.archived_at,
  );

  return (
    <div className="relative flex h-full min-h-0 flex-1 flex-col overflow-hidden">
      <div
        className={`relative flex min-h-0 flex-1 items-center justify-center overflow-hidden ${
          touch ? "pb-[calc(var(--composer-dock-h,0px)+1rem)]" : ""
        }`}
      >
        <CorePlanetSvg
          appearance={appearance}
          coreName={core.name}
          llmModel={llmModel}
          speechLabel={speechLabel}
          memoryCount={memories.length}
          skillCount={skills.length}
          agentChannels={agentChannels}
          onSelectLayer={setOpenLayer}
          onOpenChannel={openChannel}
        />
      </div>

      <CoreFloatingComposer
        spaceId={spaceId}
        core={core}
        memories={memories}
        onOpenBrain={() => setOpenLayer("brain")}
        onOpenChannel={openChannel}
        onOpenMemory={() => setOpenLayer("memory")}
        onMutated={() => {
          onMemoriesChanged();
          onConversationsChanged();
        }}
      />

      <CoreSettingsSheet
        spaceId={spaceId}
        core={core}
        appearance={appearance}
        skills={skills}
        agentChannels={agentChannels}
        memories={memories}
        openLayer={openLayer}
        onOpenLayerChange={setOpenLayer}
        onUpdated={onUpdated}
        onMemoriesChanged={onMemoriesChanged}
        onConversationsChanged={onConversationsChanged}
        onOpenChannel={(channel) => navigate(conversationPath(spaceId, channel))}
      />
    </div>
  );
}
