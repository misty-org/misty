import { useEffect, useState, type ReactElement } from "react";
import {
  Input,
  OptionSelect,
  Popover,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  SecretField,
  Switch,
  Textarea,
  notify,
} from "@misty/ui";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import type { HubLayerId } from "./hub_sprites";
import { HubMemorySection } from "./HubMemorySection";
import { HubSkillsSection } from "./HubSkillsSection";
import { HubToolsSection } from "./HubToolsSection";
import { ChannelHostingSection } from "@/features/agents/channel-threads/ChannelHostingSection";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { useDefaultEngine } from "@/features/agents/engines/default_engine";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { setHubEngine } from "./hub_channel";
import { voiceKeyAPI } from "./voice_tokens";
import {
  accessoryOptions,
  colorOptions,
  defaultHubVoiceId,
  eyeOptions,
  hubVoiceOptions,
  layerTitles,
  mouthOptions,
  shapeOptions,
  voiceTurnOptions,
} from "./hub_options";
import {
  hubAPI,
  type HubAccessory,
  type HubAppearance,
  type HubColorTheme,
  type HubEyeStyle,
  type HubMouthStyle,
  type HubShape,
  type SpaceHub,
  type SpaceHubMemory,
  type SpaceHubPatch,
} from "./hub_api";

export interface HubLayerPanelProps {
  spaceId: string;
  hub: SpaceHub;
  appearance: HubAppearance;
  skills: string[];
  agentChannels: SpaceConversation[];
  memories: SpaceHubMemory[];
  layer: HubLayerId;
  onUpdated: (next: SpaceHub) => void;
  onMemoriesChanged: () => void;
  onConversationsChanged: () => void;
  onOpenChannel: (channel: SpaceConversation) => void;
}

function HubLayerBody({
  spaceId,
  hub,
  appearance,
  skills,
  agentChannels,
  memories,
  layer,
  onUpdated,
  onMemoriesChanged,
  onConversationsChanged,
  onOpenChannel,
}: HubLayerPanelProps) {
  const [name, setName] = useState(hub.name);
  const [instructions, setInstructions] = useState(hub.instructions);
  const { choices: engines } = useDefaultEngine();
  const agentEngine = usePersonalAgentsStore(
    (state) => state.agents.find((item) => item.id === hub.agent_id)?.engine,
  );
  const administrator = useSpaceCan(spaceId, "administrator");
  const manages = useSpaceCan(spaceId, "channels.manage");

  const reload = async () => onUpdated(await hubAPI.get(spaceId));

  const changeEngine = async (engine: string) => {
    try {
      await setHubEngine(spaceId, hub, engine);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not change Hub's engine",
        tone: "error",
      });
    }
  };

  useEffect(() => {
    setName(hub.name);
    setInstructions(hub.instructions);
  }, [hub.name, hub.instructions]);

  const save = async (patch: SpaceHubPatch) => {
    try {
      const updated = await hubAPI.update(spaceId, patch);
      onUpdated(updated);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not save Hub settings",
        tone: "error",
      });
    }
  };

  const updateAppearance = (partial: Partial<HubAppearance>) => {
    void save({ appearance: { ...appearance, ...partial } });
  };

  return (
    <RowGroupStack>
      {layer === "character" ? (
        <SettingsSection>
          <SettingsRow label="Name" stacked>
            <Input
              aria-label="Name"
              value={name}
              onChange={(event) => setName(event.target.value)}
              onBlur={() => {
                const trimmed = name.trim();
                if (trimmed && trimmed !== hub.name) void save({ name: trimmed });
              }}
            />
          </SettingsRow>
          <SettingsRow compact label="Shape">
            <OptionSelect
              aria-label="Shape"
              value={appearance.shape ?? "cloud"}
              options={shapeOptions}
              onValueChange={(value) => updateAppearance({ shape: value as HubShape })}
            />
          </SettingsRow>
          <SettingsRow compact label="Eyes">
            <OptionSelect
              aria-label="Eyes"
              value={appearance.eyes}
              options={eyeOptions}
              onValueChange={(value) => updateAppearance({ eyes: value as HubEyeStyle })}
            />
          </SettingsRow>
          <SettingsRow compact label="Expression">
            <OptionSelect
              aria-label="Expression"
              value={appearance.mouth}
              options={mouthOptions}
              onValueChange={(value) => updateAppearance({ mouth: value as HubMouthStyle })}
            />
          </SettingsRow>
          <SettingsRow compact label="Color">
            <OptionSelect
              aria-label="Color"
              value={appearance.color}
              options={colorOptions}
              onValueChange={(value) => updateAppearance({ color: value as HubColorTheme })}
            />
          </SettingsRow>
          <SettingsRow compact label="Accessory">
            <OptionSelect
              aria-label="Accessory"
              value={appearance.accessory}
              options={accessoryOptions}
              onValueChange={(value) => updateAppearance({ accessory: value as HubAccessory })}
            />
          </SettingsRow>
        </SettingsSection>
      ) : null}

      {layer === "brain" ? (
        <SettingsSection>
          <SettingsRow compact label="Enabled">
            <Switch
              checked={hub.enabled}
              onCheckedChange={(checked) => void save({ enabled: checked })}
            />
          </SettingsRow>
          {hub.agent_id ? (
            <SettingsRow label="Engine" stacked>
              <OptionSelect
                aria-label="Engine"
                value={agentEngine ?? ""}
                options={engines.map((engine) => ({ value: engine.id, label: engine.name }))}
                onValueChange={(value) => void changeEngine(value)}
              />
            </SettingsRow>
          ) : null}
          <SettingsRow label="Instructions" stacked>
            <Textarea
              aria-label="Instructions"
              rows={4}
              value={instructions}
              onChange={(event) => setInstructions(event.target.value)}
              onBlur={() => {
                if (instructions.trim() !== hub.instructions) {
                  void save({ instructions: instructions.trim() });
                }
              }}
            />
          </SettingsRow>
        </SettingsSection>
      ) : null}

      {layer === "brain" && hub.conversation_id ? (
        <ChannelHostingSection
          spaceId={spaceId}
          channelId={hub.conversation_id}
          canManage={manages}
        />
      ) : null}

      {layer === "voice" ? (
        <SettingsSection>
          <SettingsRow
            label="ElevenLabs key"
            description="Needed to talk to Hub in calls. Everyone in the Space uses it."
            stacked
          >
            <SecretField
              label="ElevenLabs key"
              saved={Boolean(hub.voice_key_saved)}
              savedText="Saved for this Space"
              removeWhat="Nobody in this Space can talk to Hub until a new key is added."
              disabled={!administrator}
              onSave={async (key) => {
                await voiceKeyAPI.save(spaceId, key);
                await reload();
              }}
              onRemove={async () => {
                await voiceKeyAPI.remove(spaceId);
                await reload();
              }}
            />
          </SettingsRow>
          <SettingsRow
            label="Voice turns"
            description="How many times each member can talk to Hub in a day."
            stacked
          >
            <OptionSelect
              aria-label="Voice turns per member per day"
              value={String(hub.voice_turns_per_day ?? 50)}
              options={voiceTurnOptions}
              disabled={!administrator}
              onValueChange={(value) => void save({ voice_turns_per_day: Number(value) })}
            />
          </SettingsRow>
          <SettingsRow
            label="Voice"
            description="One voice per Space, used when speaking in voice calls."
            stacked
          >
            <OptionSelect
              aria-label="Voice"
              value={hub.voice_id || defaultHubVoiceId}
              options={hubVoiceOptions}
              onValueChange={(value) => void save({ voice_id: value })}
            />
          </SettingsRow>
        </SettingsSection>
      ) : null}

      {layer === "memory" ? (
        <HubMemorySection
          spaceId={spaceId}
          memories={memories}
          onMemoriesChanged={onMemoriesChanged}
        />
      ) : null}

      {layer === "skills" ? (
        <HubSkillsSection
          spaceId={spaceId}
          hub={hub}
          skills={skills}
          agentChannels={agentChannels}
          save={save}
          onConversationsChanged={onConversationsChanged}
          onOpenChannel={onOpenChannel}
        />
      ) : null}

      {layer === "skills" ? <HubToolsSection spaceId={spaceId} hub={hub} /> : null}
    </RowGroupStack>
  );
}

export function HubLayerPopover({
  open,
  onOpenChange,
  side = "right",
  align = "start",
  trigger,
  ...panelProps
}: HubLayerPanelProps & {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
  trigger: ReactElement;
}) {
  const detail =
    panelProps.layer === "memory" && panelProps.memories.length > 0
      ? String(panelProps.memories.length)
      : undefined;

  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent
        size="lg"
        side={side}
        align={align}
        sideOffset={10}
        collisionPadding={12}
        aria-label={layerTitles[panelProps.layer]}
      >
        <PopoverHeader title={layerTitles[panelProps.layer]} detail={detail} />
        <PopoverBody>
          <HubLayerBody {...panelProps} />
        </PopoverBody>
      </PopoverContent>
    </Popover>
  );
}
