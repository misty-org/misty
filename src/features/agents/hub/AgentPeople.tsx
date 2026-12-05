import { AudioLines, Pencil, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { requestOpenRoute } from "@/shared/lib/open_route";
import type { AgentProfile } from "@/shared/schemas";
import {
  Button,
  ConfirmDeleteDialog,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  hasMark,
  Input,
  Mark,
  MenuItem,
  PersonRow,
  RenameItemDialog,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Skeleton,
} from "@misty/ui";
import type { EngineId } from "@/features/engine-config/channels";
import { GetReadyButton, useAgentReadiness } from "@/features/agents/kit/AgentReadiness";
import { EngineNextStep } from "@/features/agents/engines/EngineNextStep";
import {
  mistyEngine,
  useEnginesList,
  type EngineInfo,
} from "@/features/agents/engines/engines_api";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { personalAgentsAPI } from "@/features/agents/personal/personal_agents_api";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { freshAgentName } from "@/features/agents/personal/agent_names";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { homeSpaceOf } from "@/features/agents/personal/agent_home_space";
import { saveAgent, updateAgent } from "@/features/agents/personal/save_agent";
import { AgentVoicePicker } from "@/features/agents/personal/AgentVoicePicker";
import { openAgentsHub } from "./agents_hub_store";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

function useEngines() {
  const { data, loading } = useEnginesList();
  return useMemo(
    () =>
      data
        ? data
            .filter((item) => item.id !== mistyEngine)
            .sort((a, b) => Number(b.installed) - Number(a.installed))
        : loading
          ? null
          : [],
    [data, loading],
  );
}

function engineIcon(engine: EngineInfo) {
  return hasMark(`engine:${engine.id}`) ? (
    <Mark of={`engine:${engine.id}`} label={engine.name} size={14} aria-hidden />
  ) : undefined;
}

function NewAgentDialog({
  spaceId,
  onMade,
  onClose,
}: {
  spaceId: string;
  onMade(agent: AgentProfile): void;
  onClose(): void;
}) {
  const engines = useEngines();
  const agents = usePersonalAgentsStore((state) => state.agents);
  const suggested = useMemo(() => freshAgentName(agents.map((agent) => agent.name)), [agents]);
  const [engine, setEngine] = useState("");
  const [name, setName] = useState("");
  const [voice, setVoice] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!engine && engines) setEngine(engines.find((item) => item.installed)?.id ?? "");
  }, [engine, engines]);
  const picked = engines?.find((item) => item.id === engine);
  const create = async () => {
    if (busy || !picked) return;
    setBusy(true);
    setError("");
    try {
      const agent = await saveAgent(
        {
          name: name.trim() || suggested,
          role: "",
          description: "",
          instructions: "",
          icon: "",
          avatar: {},
          voice,
          reasoning_effort: "",
          enabled: true,
          engine: picked.id,
        },
        undefined,
        { spaceId },
      );
      onMade(agent);
      onClose();
    } catch (failure) {
      setError(message(failure));
    } finally {
      setBusy(false);
    }
  };
  const noneInstalled = engines !== null && !engines.some((item) => item.installed);
  return (
    <DialogContent size="sm">
      <DialogHeader>
        <DialogTitle>New agent</DialogTitle>
      </DialogHeader>
      <DialogBody className="grid gap-4">
        {engines === null ? (
          <Skeleton className="h-8 w-full rounded-md" />
        ) : noneInstalled ? (
          <Button onClick={() => openAgentsHub("clis")}>Install an engine</Button>
        ) : (
          <Field label="Engine">
            <Select value={engine} onValueChange={setEngine}>
              <SelectTrigger aria-label="Engine">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {engines.map((item) => (
                  <SelectItem
                    key={item.id}
                    value={item.id}
                    icon={engineIcon(item)}
                    label={item.name}
                    disabled={!item.installed}
                    reason={item.installed ? undefined : "Install it under Settings › Engines"}
                  />
                ))}
              </SelectContent>
            </Select>
          </Field>
        )}
        <Field label="Name">
          <Input
            placeholder={suggested}
            value={name}
            onChange={(event) => setName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void create();
            }}
          />
        </Field>
        <Field label="Voice">
          <AgentVoicePicker
            name={name.trim() || suggested}
            voice={voice}
            disabled={busy}
            onChange={setVoice}
          />
        </Field>
        <FieldError message={error} />
      </DialogBody>
      <DialogFooter>
        <Button size="lg" variant="quiet" onClick={onClose}>
          Cancel
        </Button>
        <Button
          size="lg"
          variant="primary"
          disabled={!picked?.installed || busy}
          onClick={() => void create()}
        >
          Create agent
        </Button>
      </DialogFooter>
    </DialogContent>
  );
}

function AgentVoiceDialog({ agent, onClose }: { agent: AgentProfile; onClose(): void }) {
  const [error, setError] = useState("");
  return (
    <DialogContent size="sm">
      <DialogHeader>
        <DialogTitle>{`${agent.name}’s voice`}</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <AgentVoicePicker
          name={agent.name}
          voice={agent.voice}
          onChange={(voice) => {
            setError("");
            void updateAgent(agent, { voice }).catch((failure) => setError(message(failure)));
          }}
        />
        <FieldError message={error} />
      </DialogBody>
      <DialogFooter>
        <Button size="lg" variant="primary" onClick={onClose}>
          Done
        </Button>
      </DialogFooter>
    </DialogContent>
  );
}

async function deleteAgent(agent: AgentProfile) {
  const store = useMistyStore.getState();
  for (const chat of store.conversations.filter((chat) => chat.agentId === agent.id))
    await store.deleteConversation(chat.id);
  await personalAgentsAPI.remove(agent.id);
  usePersonalAgentsStore.setState((state) => ({
    agents: state.agents.filter((known) => known.id !== agent.id),
    selected: state.selected.global === agent.id ? {} : state.selected,
  }));
}

function AgentPersonRow({
  agent,
  engineName,
  onOpen,
}: {
  agent: AgentProfile;
  engineName: string;
  onOpen?: () => void;
}) {
  const readiness = useAgentReadiness(agent);
  const { engine, view, state } = readiness;
  const held = readiness.engineHeld;
  const [renaming, setRenaming] = useState(false);
  const [voicing, setVoicing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const chatCount = useMistyStore(
    (state) => state.conversations.filter((chat) => chat.agentId === agent.id).length,
  );
  return (
    <>
      <PersonRow
        face={<AgentAvatar agent={agent} />}
        name={agent.name}
        line={
          held
            ? `${engineName} isn't ${state === "sign-in" ? "signed in" : "installed"}`
            : readiness.kitHeld
              ? readiness.kitLine
              : engineName
        }
        onOpen={() => {
          requestOpenRoute(`/agents?${new URLSearchParams({ agent: agent.id })}`);
          onOpen?.();
        }}
        actions={
          engine && held ? (
            <EngineNextStep engine={engine as EngineId} view={view} state={state} size="sm" />
          ) : readiness.kitHeld ? (
            <GetReadyButton missing={readiness.missing} engine={engine} size="sm" />
          ) : undefined
        }
        menu={
          agent.can_edit === false ? undefined : (
            <>
              <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(true)} />
              <MenuItem icon={AudioLines} label="Voice" onSelect={() => setVoicing(true)} />
              <MenuItem icon={Trash2} label="Delete" danger onSelect={() => setDeleting(true)} />
            </>
          )
        }
      />
      {renaming ? (
        <RenameItemDialog
          key={agent.id}
          title="Rename agent"
          initialName={agent.name}
          onConfirm={(name) => updateAgent(agent, { name })}
          onClose={() => setRenaming(false)}
        />
      ) : null}
      <Dialog open={voicing} onOpenChange={setVoicing}>
        {voicing ? <AgentVoiceDialog agent={agent} onClose={() => setVoicing(false)} /> : null}
      </Dialog>
      <ConfirmDeleteDialog
        open={deleting}
        onOpenChange={setDeleting}
        title={`Delete “${agent.name}”?`}
        what={
          chatCount
            ? `${agent.name} and its ${chatCount === 1 ? "chat" : `${chatCount} chats`} will be deleted from this computer. This can't be undone.`
            : `${agent.name} will be deleted from this computer. This can't be undone.`
        }
        onConfirm={() => deleteAgent(agent)}
      />
    </>
  );
}

export function useListedAgents(query = ""): AgentProfile[] {
  const agents = usePersonalAgentsStore((state) => state.agents);
  const needle = query.trim().toLowerCase();
  return useMemo(
    () =>
      agents.filter(
        (agent) =>
          agent.enabled &&
          !agent.system_managed &&
          (!needle || agent.name.toLowerCase().includes(needle)),
      ),
    [agents, needle],
  );
}

export function useSpaceAgents(spaceId: string): AgentProfile[] {
  const account = useAgentAccountId();
  const agents = usePersonalAgentsStore((state) => state.agents);
  useEffect(() => {
    if (account) void usePersonalAgentsStore.getState().load(account);
  }, [account]);
  return useMemo(
    () =>
      agents.filter(
        (agent) =>
          agent.enabled && !agent.system_managed && homeSpaceOf(account, agent) === spaceId,
      ),
    [agents, account, spaceId],
  );
}

export function AgentPersonRows({
  agents,
  onOpen,
}: {
  agents: AgentProfile[];
  onOpen?: () => void;
}) {
  const engines = useEngines();
  const engineName = (id?: string) => engines?.find((item) => item.id === id)?.name ?? "";
  return (
    <>
      {agents.map((agent) => (
        <AgentPersonRow
          key={agent.id}
          agent={agent}
          engineName={engineName(agent.engine)}
          onOpen={onOpen}
        />
      ))}
    </>
  );
}

export function NewAgentDialogOpen({
  open,
  onOpenChange,
  spaceId,
  onMade,
}: {
  open: boolean;
  onOpenChange(open: boolean): void;
  spaceId: string;
  onMade?: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? (
        <NewAgentDialog
          spaceId={spaceId}
          onMade={(agent) => {
            requestOpenRoute(`/agents?${new URLSearchParams({ agent: agent.id })}`);
            onMade?.();
          }}
          onClose={() => onOpenChange(false)}
        />
      ) : null}
    </Dialog>
  );
}
