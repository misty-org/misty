import { spacesAPI } from "@/features/spaces/api/api";
import { SystemErrorNotice } from "@/shared/platform/system_errors";
import type { ChannelKind, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { NewAgentDialogOpen, usePersonalAgentsStore } from "@/features/agents";
import {
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ChoiceGroup,
  Field,
  Input,
  OptionSelect,
  SearchablePicker,
  spaceIcons,
  Switch,
} from "@misty/ui";
import { Plus } from "lucide-react";
import { useSpaceRoles } from "@/features/spaces/roles/use_space_roles";
import { withPrivate } from "@/features/spaces/roles/channel_access";
import { useAuth } from "@/features/account";
import { isPrivateChannel } from "./conversation_groups";
import { channelLayout, channelsIn } from "./channel_layout";
import { useSpaceConversations } from "./use_space_conversations";
import { useEffect, useMemo, useState, type FormEvent } from "react";

export function CreateEditConversationDialog({
  spaceId,
  open,
  onOpenChange,
  conversation,
  categoryId: startCategory = null,
  onSaved,
}: {
  spaceId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  conversation?: SpaceConversation | null;
  categoryId?: string | null;
  onSaved: (conversation: SpaceConversation) => void;
}) {
  const [title, setTitle] = useState("");
  const [kind, setKind] = useState<ChannelKind>("text");
  const [agentId, setAgentId] = useState("");
  const [agentError, setAgentError] = useState("");
  const [makingAgent, setMakingAgent] = useState(false);
  const allAgents = usePersonalAgentsStore((state) => state.agents);
  const agents = useMemo(
    () =>
      allAgents
        .filter(
          (agent) =>
            agent.space_id === spaceId &&
            agent.project_id &&
            agent.enabled &&
            !agent.system_managed,
        )
        .sort((a, b) => a.name.localeCompare(b.name)),
    [allAgents, spaceId],
  );
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [nameError, setNameError] = useState("");
  const roles = useSpaceRoles(spaceId);
  const defaultRoleId = roles?.find((role) => role.is_default)?.id ?? "";
  const { user } = useAuth();
  const [isPrivate, setPrivate] = useState(false);
  const { conversations, categories } = useSpaceConversations(spaceId);
  const [category, setCategory] = useState("");

  useEffect(() => {
    if (!open) return;
    setError("");
    setNameError("");
    setAgentError("");
    setTitle(conversation?.title ?? "");
    setKind("text");
    setAgentId("");
    setPrivate(Boolean(conversation && isPrivateChannel(conversation, defaultRoleId)));
    setCategory((conversation ? conversation.category_id : startCategory) ?? "");
  }, [open, conversation, defaultRoleId, startCategory]);

  const canSave = !saving;

  const close = () => {
    if (saving) return;
    onOpenChange(false);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!canSave) return;
    if (!conversation && kind === "agent" && !agentId) {
      setAgentError("Pick the channel's agent.");
      return;
    }
    if (!title.trim()) {
      setNameError("Give the channel a name.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      const name = title.trim().slice(0, 80);
      const known = categories.some((item) => item.id === category) ? category : "";
      let saved = conversation
        ? await spacesAPI.updateConversation(spaceId, conversation.id, name)
        : await spacesAPI.createConversation(spaceId, name, {
            kind,
            agentId: kind === "agent" ? agentId : undefined,
            categoryId: known || null,
          });
      if (conversation && known !== (conversation.category_id ?? "")) {
        const target = channelsIn(channelLayout(conversations, categories), known).filter(
          (item) => item.id !== conversation.id,
        );
        saved = await spacesAPI.placeConversation(
          spaceId,
          conversation.id,
          known || null,
          target.at(-1)?.id ?? null,
        );
      }
      const wasPrivate = Boolean(conversation && isPrivateChannel(conversation, defaultRoleId));
      if (defaultRoleId && isPrivate !== wasPrivate)
        saved = await spacesAPI.setChannelOverwrites(
          spaceId,
          saved.id,
          withPrivate(saved.overwrites, defaultRoleId, isPrivate, user?.id),
        );
      onSaved(saved);
      onOpenChange(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "The channel could not be saved.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? onOpenChange(true) : close())}>
      <DialogContent aria-describedby={undefined} size="sm">
        <form onSubmit={(event) => void submit(event)} className="grid gap-5">
          <DialogHeader>
            <DialogTitle>{conversation ? "Edit channel" : "New channel"}</DialogTitle>
          </DialogHeader>
          {conversation ? null : (
            <ChoiceGroup
              label="Channel type"
              fill
              value={kind}
              onChange={(value) => {
                setKind(value);
                setAgentError("");
              }}
              options={[
                { value: "text", label: "Text", icon: spaceIcons.channel },
                { value: "voice", label: "Voice", icon: spaceIcons.voice },
                { value: "agent", label: "Agent", icon: spaceIcons.agents },
              ]}
            />
          )}
          {!conversation && kind === "agent" ? (
            <Field label="Agent" error={agentError}>
              <SearchablePicker
                label="Agent"
                variant="field"
                placeholder="Pick an agent"
                options={agents.map((agent) => ({ value: agent.id, label: agent.name }))}
                value={agentId}
                searchLabel="Search agents"
                emptyLabel="No agents match"
                onPick={(picked) => {
                  setAgentId(picked);
                  setAgentError("");
                  const chosen = agents.find((agent) => agent.id === picked);
                  if (chosen && !title.trim()) setTitle(chosen.name.slice(0, 80));
                }}
                actions={[{ icon: Plus, label: "New agent", onSelect: () => setMakingAgent(true) }]}
              />
            </Field>
          ) : null}
          <Field label="Name" error={nameError}>
            <Input
              autoFocus={Boolean(conversation)}
              maxLength={80}
              value={title}
              onChange={(event) => {
                setTitle(event.target.value);
                setNameError("");
              }}
            />
          </Field>
          {categories.length ? (
            <Field label="Category">
              <OptionSelect
                value={categories.some((item) => item.id === category) ? category : ""}
                onValueChange={setCategory}
                options={[
                  { value: "", label: "No category" },
                  ...categories.map((item) => ({ value: item.id, label: item.name })),
                ]}
              />
            </Field>
          ) : null}
          {defaultRoleId ? (
            <Field label="Private" layout="inline">
              <Switch checked={isPrivate} onCheckedChange={setPrivate} />
            </Field>
          ) : null}
          {error ? (
            <SystemErrorNotice
              error={error}
              scope={`social:conversation:${spaceId}`}
              title="Channel could not be saved"
            />
          ) : null}
          <DialogFooter>
            <Button variant="quiet" type="button" disabled={saving} onClick={close}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" disabled={!canSave}>
              {conversation ? "Save" : "Create"}
            </Button>
          </DialogFooter>
        </form>
        <NewAgentDialogOpen
          open={makingAgent}
          onOpenChange={setMakingAgent}
          spaceId={spaceId}
          onMade={(agent) => {
            setAgentId(agent.id);
            setAgentError("");
            if (!title.trim()) setTitle(agent.name.slice(0, 80));
          }}
        />
      </DialogContent>
    </Dialog>
  );
}
