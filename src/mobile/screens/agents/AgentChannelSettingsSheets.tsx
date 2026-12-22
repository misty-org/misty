import { useEffect, useState } from "react";
import {
  BottomSheet,
  BottomSheetBody,
  BottomSheetFooter,
  BottomSheetHeader,
  BottomSheetTitle,
  Button,
  Field,
  Input,
  PropertyList,
  RowGroupSection,
  RowGroupStack,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import { AgentAvatar, engineDisplayName, spaceAgentsAPI } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { errorText } from "@/shared/lib/format";

export function AgentSettingsSheet({
  open,
  onOpenChange,
  spaceId,
  agent,
  projectName,
  canEdit,
  onSaved,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  spaceId: string;
  agent: AgentProfile;
  projectName?: string;
  canEdit: boolean;
  onSaved: () => void;
}) {
  const [name, setName] = useState(agent.name);
  const [description, setDescription] = useState(agent.description);
  const [instructions, setInstructions] = useState(agent.instructions);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setName(agent.name);
    setDescription(agent.description);
    setInstructions(agent.instructions);
  }, [open, agent.name, agent.description, agent.instructions]);

  const engineLabel = agent.engine ? engineDisplayName(agent.engine) : "Default engine";

  const save = async () => {
    if (!name.trim() || saving) return;
    setSaving(true);
    try {
      await spaceAgentsAPI.put(spaceId, agent.id, {
        project_id: agent.project_id ?? "",
        name: name.trim(),
        role: agent.role ?? "",
        description: description.trim(),
        instructions: instructions.trim(),
        icon: agent.icon ?? "",
        avatar: agent.avatar ?? {},
        engine_id: agent.engine ?? "",
        engine_model: agent.engine_model ?? "",
        reasoning_effort: agent.reasoning_effort ?? "",
        origin: "misty",
        revision: (agent.version ?? 1) + 1,
        skills: agent.skills ?? [],
        plugins: agent.plugins ?? [],
        mcp_servers: agent.mcp_servers ?? [],
        connectors: agent.connectors ?? [],
      });
      notify({ message: "Agent settings saved" });
      onSaved();
      onOpenChange(false);
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  return (
    <BottomSheet open={open} onOpenChange={onOpenChange} detents={[0.6, 0.92]}>
      <BottomSheetHeader>
        <BottomSheetTitle>Agent settings</BottomSheetTitle>
      </BottomSheetHeader>
      <BottomSheetBody>
        <RowGroupStack>
          <div className="flex items-center gap-3 px-1">
            <AgentAvatar agent={agent} face size="default" />
            <div className="min-w-0 flex-1">
              <Text size="title" weight="semibold" tone="bright">
                {agent.name}
              </Text>
              <Text size="meta" tone="muted">
                {engineLabel}
              </Text>
            </div>
          </div>

          <PropertyList
            layout="grouped"
            items={[
              { label: "Engine", value: engineLabel },
              ...(projectName ? [{ label: "Project", value: projectName }] : []),
            ]}
          />

          <RowGroupSection title="Details">
            <div className="flex flex-col gap-3 p-3">
              <Field label="Name">
                <Input
                  value={name}
                  disabled={!canEdit || saving}
                  onChange={(event) => setName(event.target.value)}
                />
              </Field>
              <Field label="Description">
                <Input
                  value={description}
                  disabled={!canEdit || saving}
                  onChange={(event) => setDescription(event.target.value)}
                />
              </Field>
              <Field label="Instructions">
                <Textarea
                  rows={5}
                  value={instructions}
                  disabled={!canEdit || saving}
                  onChange={(event) => setInstructions(event.target.value)}
                />
              </Field>
            </div>
          </RowGroupSection>
        </RowGroupStack>
      </BottomSheetBody>
      {canEdit ? (
        <BottomSheetFooter>
          <Button variant="quiet" disabled={saving} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="primary" disabled={saving || !name.trim()} onClick={() => void save()}>
            Save
          </Button>
        </BottomSheetFooter>
      ) : null}
    </BottomSheet>
  );
}
