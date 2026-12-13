import { useEffect, useState } from "react";
import {
  Input,
  OptionSelect,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetTitle,
  Switch,
  Textarea,
  notify,
} from "@misty/ui";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import type { CoreLayerId } from "./HomePlanetSvg";
import { CoreMemorySection } from "./HomeMemorySection";
import { CoreSkillsSection } from "./HomeSkillsSection";
import { useCoreChoices, useCoreModel, useCoreSpeechModel } from "./home_choices";
import {
  accessoryOptions,
  colorOptions,
  coreVoiceOptions,
  defaultCoreVoiceId,
  eyeOptions,
  layerTitles,
  modelOptionsFor,
  mouthOptions,
  shapeOptions,
  sttOptions,
} from "./home_options";
import {
  orchestratorAPI,
  type CoreAccessory,
  type CoreAppearance,
  type CoreColorTheme,
  type CoreEyeStyle,
  type CoreMouthStyle,
  type CoreShape,
  type SpaceCoreMemory,
  type SpaceOrchestrator,
  type SpaceOrchestratorPatch,
} from "./home_api";

export function CoreSettingsSheet({
  spaceId,
  core,
  appearance,
  skills,
  agentChannels,
  memories,
  openLayer,
  onOpenLayerChange,
  onUpdated,
  onMemoriesChanged,
  onConversationsChanged,
  onOpenChannel,
}: {
  spaceId: string;
  core: SpaceOrchestrator;
  appearance: CoreAppearance;
  skills: string[];
  agentChannels: SpaceConversation[];
  memories: SpaceCoreMemory[];
  openLayer: CoreLayerId | null;
  onOpenLayerChange: (layer: CoreLayerId | null) => void;
  onUpdated: (next: SpaceOrchestrator) => void;
  onMemoriesChanged: () => void;
  onConversationsChanged: () => void;
  onOpenChannel: (channel: SpaceConversation) => void;
}) {
  const [name, setName] = useState(core.name);
  const [instructions, setInstructions] = useState(core.instructions);
  const llmModel = useCoreModel(spaceId);
  const speechModel = useCoreSpeechModel(spaceId);
  const freeOnly = useCoreChoices((state) => state.freeOnly);
  const setModel = useCoreChoices((state) => state.setModel);
  const setSpeech = useCoreChoices((state) => state.setSpeech);

  useEffect(() => {
    setName(core.name);
    setInstructions(core.instructions);
  }, [core.name, core.instructions]);

  const save = async (patch: SpaceOrchestratorPatch) => {
    try {
      const updated = await orchestratorAPI.update(spaceId, patch);
      onUpdated(updated);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not save Core",
        tone: "error",
      });
    }
  };

  const updateAppearance = (partial: Partial<CoreAppearance>) => {
    void save({ appearance: { ...appearance, ...partial } });
  };

  return (
    <Sheet
      open={openLayer !== null}
      onOpenChange={(open) => {
        if (!open) onOpenLayerChange(null);
      }}
    >
      <SheetContent side="right" className="flex flex-col overflow-y-auto">
        <SheetTitle>{openLayer ? layerTitles[openLayer] : core.name}</SheetTitle>
        <SheetDescription className="sr-only">Customize this Core layer</SheetDescription>

        <RowGroupStack className="mt-2">
          {openLayer === "core" ? (
            <SettingsSection title="Identity and look">
              <SettingsRow label="Name" stacked>
                <Input
                  aria-label="Core name"
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                  onBlur={() => {
                    const trimmed = name.trim();
                    if (trimmed && trimmed !== core.name) void save({ name: trimmed });
                  }}
                />
              </SettingsRow>
              <SettingsRow label="Shape" stacked>
                <OptionSelect
                  aria-label="Core shape"
                  value={appearance.shape ?? "cloud"}
                  options={shapeOptions}
                  onValueChange={(value) => updateAppearance({ shape: value as CoreShape })}
                />
              </SettingsRow>
              <SettingsRow label="Eyes" stacked>
                <OptionSelect
                  aria-label="Core eyes"
                  value={appearance.eyes}
                  options={eyeOptions}
                  onValueChange={(value) => updateAppearance({ eyes: value as CoreEyeStyle })}
                />
              </SettingsRow>
              <SettingsRow label="Expression" stacked>
                <OptionSelect
                  aria-label="Core mouth"
                  value={appearance.mouth}
                  options={mouthOptions}
                  onValueChange={(value) => updateAppearance({ mouth: value as CoreMouthStyle })}
                />
              </SettingsRow>
              <SettingsRow label="Color" stacked>
                <OptionSelect
                  aria-label="Core color"
                  value={appearance.color}
                  options={colorOptions}
                  onValueChange={(value) => updateAppearance({ color: value as CoreColorTheme })}
                />
              </SettingsRow>
              <SettingsRow label="Accessory" stacked>
                <OptionSelect
                  aria-label="Core accessory"
                  value={appearance.accessory}
                  options={accessoryOptions}
                  onValueChange={(value) => updateAppearance({ accessory: value as CoreAccessory })}
                />
              </SettingsRow>
            </SettingsSection>
          ) : null}

          {openLayer === "brain" ? (
            <SettingsSection title="LLM brain">
              <SettingsRow label="Enabled">
                <Switch
                  checked={core.enabled}
                  onCheckedChange={(checked) => void save({ enabled: checked })}
                />
              </SettingsRow>
              <SettingsRow label="Model" stacked>
                <OptionSelect
                  aria-label="Core LLM model"
                  value={llmModel}
                  options={modelOptionsFor(freeOnly, llmModel)}
                  onValueChange={(value) => setModel(spaceId, value)}
                />
              </SettingsRow>
              <SettingsRow label="Instructions" stacked>
                <Textarea
                  aria-label="Core instructions"
                  rows={5}
                  value={instructions}
                  onChange={(event) => setInstructions(event.target.value)}
                  onBlur={() => {
                    if (instructions.trim() !== core.instructions) {
                      void save({ instructions: instructions.trim() });
                    }
                  }}
                />
              </SettingsRow>
            </SettingsSection>
          ) : null}

          {openLayer === "voice" ? (
            <SettingsSection title="Voice">
              <SettingsRow
                label="Core's voice"
                description="One voice per Space, used when Core speaks in voice calls."
                stacked
              >
                <OptionSelect
                  aria-label="Core voice"
                  value={core.voice_id || defaultCoreVoiceId}
                  options={coreVoiceOptions}
                  onValueChange={(value) => void save({ voice_id: value })}
                />
              </SettingsRow>
              <SettingsRow label="Speech to text" stacked>
                <OptionSelect
                  aria-label="Speech to text model"
                  value={speechModel}
                  options={sttOptions}
                  onValueChange={(value) => setSpeech(spaceId, value)}
                />
              </SettingsRow>
            </SettingsSection>
          ) : null}

          {openLayer === "memory" ? (
            <CoreMemorySection
              spaceId={spaceId}
              memories={memories}
              onMemoriesChanged={onMemoriesChanged}
            />
          ) : null}

          {openLayer === "skills" ? (
            <CoreSkillsSection
              spaceId={spaceId}
              core={core}
              skills={skills}
              agentChannels={agentChannels}
              save={save}
              onConversationsChanged={onConversationsChanged}
              onOpenChannel={onOpenChannel}
            />
          ) : null}
        </RowGroupStack>
      </SheetContent>
    </Sheet>
  );
}
