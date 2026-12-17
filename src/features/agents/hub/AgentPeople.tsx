import { Pencil, Trash2 } from "lucide-react";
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
  glyphSize,
  hasMark,
  Input,
  Mark,
  MenuItem,
  PaneLoading,
  PersonRow,
  RenameItemDialog,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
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
import { AgentProjectField } from "@/features/agents/personal/AgentProjectField";
import { openAgentsHub } from "./agents_hub_store";
import { openAgentThread } from "@/features/agents/threads/open_agent_thread";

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
    <Mark of={`engine:${engine.id}`} label={engine.name} size={glyphSize.compact} aria-hidden />
  ) : undefined;
}

function NewAgentDialog({
  spaceId,
  projectId,
  onMade,
  onClose,
}: {
  spaceId: string;
  projectId?: string;
  onMade(agent: AgentProfile): void;
  onClose(): void;
}) {
  const engines = useEngines();
  const agents = usePersonalAgentsStore((state) => state.agents);
  const suggested = useMemo(() => freshAgentName(agents.map((agent) => agent.name)), [agents]);
  const [engine, setEngine] = useState("");
  const [name, setName] = useState("");
  const [project, setProject] = useState(projectId ?? "");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!engine && engines) setEngine(engines.find((item) => item.installed)?.id ?? "");
  }, [engine, engines]);
  const picked = engines?.find((item) => item.id === engine);
  const create = async () => {
    if (busy || !picked?.installed || !spaceId) return;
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
          reasoning_effort: "",
          enabled: true,
          engine: picked.id,
          project_id: project,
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
          <PaneLoading label="Loading engines" row />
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
                    reason={item.installed ? undefined : "Install it under Settings › Agents"}
                  />
                ))}
              </SelectContent>
            </Select>
          </Field>
        )}
        {projectId ? null : (
          <AgentProjectField
            spaceId={spaceId}
            value={project}
            onChange={setProject}
            onNewProject={onClose}
          />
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
        <FieldError message={error} />
      </DialogBody>
      <DialogFooter>
        <Button size="lg" variant="quiet" onClick={onClose}>
          Cancel
        </Button>
        <Button
          size="lg"
          variant="primary"
          disabled={!picked?.installed || !spaceId || busy}
          onClick={() => void create()}
        >
          Create agent
        </Button>
      </DialogFooter>
    </DialogContent>
  );
}

async function deleteAgent(agent: AgentProfile) {
  await personalAgentsAPI.remove(agent.id);
  setTimeout(() => void forgetAgent(agent), 0);
}

async function forgetAgent(agent: AgentProfile) {
  usePersonalAgentsStore.setState((state) => ({
    agents: state.agents.filter((known) => known.id !== agent.id),
    selected: state.selected.global === agent.id ? {} : state.selected,
  }));
  const store = useMistyStore.getState();
  for (const chat of store.conversations.filter((chat) => chat.agentId === agent.id))
    await store.deleteConversation(chat.id).catch(() => undefined);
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
          openAgentThread(agent.id, undefined, (route) => requestOpenRoute(route));
          onOpen?.();
        }}
        actions={
          engine && held ? (
            <EngineNextStep engine={engine as EngineId} view={view} state={state} size="sm" />
          ) : readiness.kitHeld ? (
            <GetReadyButton missing={readiness.missing} size="sm" />
          ) : undefined
        }
        menu={
          agent.can_edit === false ? undefined : (
            <>
              <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(true)} />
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
      <ConfirmDeleteDialog
        open={deleting}
        onOpenChange={setDeleting}
        title={`Delete “${agent.name}”?`}
        what={
          chatCount
            ? `${agent.name} and its ${chatCount === 1 ? "chat" : `${chatCount} chats`} will be deleted from this device. This can't be undone.`
            : `${agent.name} will be deleted from this device. This can't be undone.`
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
        (agent) => agent.enabled && !agent.system_managed && homeSpaceOf(agent) === spaceId,
      ),
    [agents, spaceId],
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
  projectId,
  onMade,
}: {
  open: boolean;
  onOpenChange(open: boolean): void;
  spaceId: string;
  projectId?: string;
  onMade?: (agent: AgentProfile) => void;
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? (
        <NewAgentDialog
          key={JSON.stringify([spaceId, projectId])}
          spaceId={spaceId}
          projectId={projectId}
          onMade={(agent) => {
            if (onMade) onMade(agent);
            else openAgentThread(agent.id, undefined, (route) => requestOpenRoute(route));
          }}
          onClose={() => onOpenChange(false)}
        />
      ) : null}
    </Dialog>
  );
}
