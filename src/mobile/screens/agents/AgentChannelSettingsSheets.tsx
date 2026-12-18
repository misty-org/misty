import { useEffect, useState } from "react";
import { Plus } from "lucide-react";
import {
  BottomSheet,
  BottomSheetBody,
  BottomSheetFooter,
  BottomSheetHeader,
  BottomSheetTitle,
  Button,
  EmptyState,
  ErrorState,
  Field,
  Input,
  ListRow,
  PaneLoading,
  PropertyList,
  RowGroup,
  RowGroupSection,
  RowGroupStack,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import { AgentAvatar, engineDisplayName, spaceAgentsAPI } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { errorText } from "@/shared/lib/format";
import {
  deleteMobileChannelMemory,
  listMobileChannelMemory,
  saveMobileChannelMemory,
  type MobileChannelMemoryFile,
} from "./mobile_agent_threads";

export function ChannelMemorySheet({
  open,
  onOpenChange,
  spaceId,
  channelId,
  ownerHandle,
  canWrite,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  spaceId: string;
  channelId: string;
  ownerHandle: string;
  canWrite: boolean;
}) {
  const [files, setFiles] = useState<MobileChannelMemoryFile[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<MobileChannelMemoryFile | null>(null);
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [content, setContent] = useState("");
  const [saving, setSaving] = useState(false);

  const load = async () => {
    setLoading(true);
    setError("");
    try {
      const next = await listMobileChannelMemory(spaceId, channelId);
      setFiles(next);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    setSelected(null);
    setCreating(false);
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, spaceId, channelId]);

  const save = async () => {
    const trimmedName = (creating ? name : (selected?.name ?? "")).trim();
    if (!trimmedName || saving) return;
    setSaving(true);
    try {
      const saved = await saveMobileChannelMemory(spaceId, channelId, {
        owner_handle: creating ? ownerHandle || "shared" : selected?.owner_handle || ownerHandle,
        name: trimmedName,
        content,
        ...(selected ? { expected_version: selected.version } : {}),
      });
      notify({ message: "Memory saved" });
      setCreating(false);
      setSelected(saved);
      await load();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const remove = async (file: MobileChannelMemoryFile) => {
    setSaving(true);
    try {
      await deleteMobileChannelMemory(spaceId, channelId, file.owner_handle, file.name);
      notify({ message: "Memory deleted" });
      setSelected(null);
      await load();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const editing = Boolean(selected || creating);

  return (
    <BottomSheet open={open} onOpenChange={onOpenChange} detents={[0.6, 0.92]}>
      <BottomSheetHeader>
        <BottomSheetTitle>
          {creating ? "New memory note" : selected ? selected.name : "Channel memory"}
        </BottomSheetTitle>
      </BottomSheetHeader>
      <BottomSheetBody>
        {loading && !files.length ? (
          <PaneLoading inline label="Loading memory" />
        ) : error ? (
          <ErrorState
            title="Memory couldn't load"
            line={error}
            action={{ label: "Try again", onClick: () => void load() }}
          />
        ) : editing ? (
          <RowGroupStack>
            {creating ? (
              <Field label="Name">
                <Input
                  value={name}
                  disabled={saving}
                  placeholder="notes.md"
                  onChange={(event) => setName(event.target.value)}
                />
              </Field>
            ) : null}
            <Field label="Content">
              <Textarea
                rows={8}
                value={content}
                disabled={saving || !canWrite}
                onChange={(event) => setContent(event.target.value)}
              />
            </Field>
          </RowGroupStack>
        ) : files.length === 0 ? (
          <EmptyState
            title="No channel memory yet"
            line="Notes saved here guide the agent in this channel."
          />
        ) : (
          <RowGroup>
            {files.map((file) => (
              <ListRow
                key={file.id}
                label={file.name}
                description={file.owner_handle || file.updated_by_name}
                onClick={() => {
                  setSelected(file);
                  setContent(file.content);
                }}
              />
            ))}
          </RowGroup>
        )}
      </BottomSheetBody>
      <BottomSheetFooter>
        {editing ? (
          <>
            <Button
              variant="quiet"
              disabled={saving}
              onClick={() => {
                setSelected(null);
                setCreating(false);
              }}
            >
              Back
            </Button>
            {selected && canWrite ? (
              <Button variant="danger" disabled={saving} onClick={() => void remove(selected)}>
                Delete
              </Button>
            ) : null}
            {canWrite ? (
              <Button
                variant="primary"
                disabled={saving || (creating && !name.trim())}
                onClick={() => void save()}
              >
                Save
              </Button>
            ) : null}
          </>
        ) : canWrite ? (
          <Button
            variant="primary"
            icon={Plus}
            onClick={() => {
              setCreating(true);
              setName("");
              setContent("");
            }}
          >
            New note
          </Button>
        ) : null}
      </BottomSheetFooter>
    </BottomSheet>
  );
}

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
