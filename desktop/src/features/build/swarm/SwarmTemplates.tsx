import { Trash2 } from "lucide-react";
import { IconButton, Input, RowItem, RowTools, SettingsSection, Text } from "@misty-ui/desktop";
import {
  removeSwarmTemplate,
  restoreSwarmTemplate,
  saveSwarmTemplate,
  swarmTemplates,
  type SwarmTemplate,
} from "@misty/agent-kit/build/swarms";
import { counted } from "./swarmWords";
import { useSavedText, useSwarmAction, useSwarmRead } from "./useSwarms";

/** The templates on a computer, read again when one changes. */
export const useSwarmTemplates = (host: string | null, on: boolean) =>
  useSwarmRead({ host, swarm: "" }, on ? "templates" : null, () => swarmTemplates(host));

function TemplateRow({
  template,
  busy,
  onRename,
  onRemove,
}: {
  template: SwarmTemplate;
  busy: boolean;
  onRename(name: string, before: string): void;
  onRemove(): void;
}) {
  const name = useSavedText(template.name, (next, before) => {
    if (next.trim()) onRename(next.trim(), before);
  });
  return (
    <RowItem>
      <Input
        variant="quiet"
        aria-label="Template name"
        maxLength={60}
        className="min-w-0 flex-1"
        {...name}
      />
      <Text size="meta" tone="muted" className="shrink-0">
        {template.parts.length ? counted(template.parts.length, "chat") : "No plan"}
      </Text>
      <RowTools reveal="hover">
        <IconButton label="Remove" disabled={busy} onClick={onRemove}>
          <Trash2 />
        </IconButton>
      </RowTools>
    </RowItem>
  );
}

/** Keeps this swarm's plan, rules and settings for the next one, and shows the templates kept before. */
export function SwarmTemplates({
  host,
  swarm,
  title,
  live,
}: {
  host: string | null;
  swarm: string;
  title: string;
  live: boolean;
}) {
  const { data, refresh } = useSwarmTemplates(host, live);
  const { busy, act } = useSwarmAction(host, refresh);
  const own = (data ?? []).filter((template) => template.own);
  const keep = async () => {
    let made = "";
    await act(
      async () => {
        made = (await saveSwarmTemplate({ name: title, swarm }, host)).id;
      },
      {
        message: "Kept as a template",
        undo: () => removeSwarmTemplate({ id: made }, host),
      },
    );
  };
  return (
    <SettingsSection
      title="Templates"
      description="A template keeps the plan, the rules and the settings for the next swarm."
      action={{ label: "Keep this one", disabled: busy, onSelect: () => void keep() }}
    >
      {own.length ? (
        own.map((template) => (
          <TemplateRow
            key={template.id}
            template={template}
            busy={busy}
            onRename={(name, before) =>
              void act(() => saveSwarmTemplate({ id: template.id, name }, host), {
                message: "Template renamed",
                undo: () => saveSwarmTemplate({ id: template.id, name: before }, host),
              })
            }
            onRemove={() =>
              void act(() => removeSwarmTemplate({ id: template.id }, host), {
                message: "Template removed",
                undo: () => restoreSwarmTemplate({ id: template.id }, host),
              })
            }
          />
        ))
      ) : (
        <RowItem>
          <Text size="meta" tone="muted">
            None of your own yet
          </Text>
        </RowItem>
      )}
    </SettingsSection>
  );
}
