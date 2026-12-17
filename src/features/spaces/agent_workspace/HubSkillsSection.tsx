import { useEffect, useState } from "react";
import { Archive } from "lucide-react";
import {
  IconButton,
  ListRow,
  RowTools,
  SettingsRow,
  SettingsSection,
  Text,
  Textarea,
  TogglePills,
  notify,
} from "@misty/ui";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { skillOptions } from "./hub_options";
import { hubAPI, type SpaceHub, type SpaceHubPatch } from "./hub_api";

export function HubSkillsSection({
  spaceId,
  hub,
  skills,
  agentChannels,
  save,
  onConversationsChanged,
  onOpenChannel,
}: {
  spaceId: string;
  hub: SpaceHub;
  skills: string[];
  agentChannels: SpaceConversation[];
  save: (patch: SpaceHubPatch) => Promise<void>;
  onConversationsChanged: () => void;
  onOpenChannel: (channel: SpaceConversation) => void;
}) {
  const [contextText, setContextText] = useState(hub.context_text ?? "");

  useEffect(() => {
    setContextText(hub.context_text ?? "");
  }, [hub.context_text]);

  const toggleSkill = (value: string, next: boolean) => {
    const set = new Set(skills);
    if (next) set.add(value);
    else set.delete(value);
    void save({ skills: Array.from(set) });
  };

  const archive = async (channelId: string) => {
    try {
      await hubAPI.setArchived(spaceId, channelId, true);
      onConversationsChanged();
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not archive channel",
        tone: "error",
      });
    }
  };

  return (
    <>
      <SettingsSection title="Skills and context">
        <SettingsRow label="Skills" stacked>
          <TogglePills
            label="Equipped skills"
            options={skillOptions}
            selected={skills}
            onToggle={toggleSkill}
          />
        </SettingsRow>
        <SettingsRow label="Shared context" stacked>
          <Textarea
            aria-label="Shared Space context"
            rows={5}
            placeholder="Shared Space background"
            value={contextText}
            onChange={(event) => setContextText(event.target.value)}
            onBlur={() => {
              if (contextText.trim() !== (hub.context_text ?? "")) {
                void save({ context_text: contextText.trim() });
              }
            }}
          />
        </SettingsRow>
      </SettingsSection>

      <SettingsSection title="Agent channels">
        {agentChannels.length === 0 ? (
          <div className="px-3 py-2">
            <Text size="meta" tone="muted">
              No agent channels yet.
            </Text>
          </div>
        ) : (
          agentChannels.map((channel) => (
            <ListRow
              key={channel.id}
              label={channel.title}
              onOpen={() => onOpenChannel(channel)}
              trailing={
                <RowTools reveal="hover">
                  <IconButton
                    label="Archive channel"
                    variant="quiet"
                    onClick={(event) => {
                      event.stopPropagation();
                      void archive(channel.id);
                    }}
                  >
                    <Archive aria-hidden="true" />
                  </IconButton>
                </RowTools>
              }
            />
          ))
        )}
      </SettingsSection>
    </>
  );
}
