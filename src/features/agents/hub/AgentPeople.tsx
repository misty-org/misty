import { useEffect, useMemo, useState } from "react";
import { requestOpenRoute } from "@/shared/lib/open_route";
import type { AgentProfile } from "@/shared/schemas";
import {
  Button,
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
  PaneLoading,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@misty/ui";
import {
  mistyEngine,
  useEnginesList,
  type EngineInfo,
} from "@/features/agents/engines/engines_api";
import { freshAgentName } from "@/features/agents/personal/agent_names";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { homeSpaceOf } from "@/features/agents/personal/agent_home_space";
import { saveAgent } from "@/features/agents/personal/save_agent";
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
