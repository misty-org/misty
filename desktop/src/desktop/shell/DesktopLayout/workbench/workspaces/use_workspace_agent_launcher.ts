import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  openWorkspaceAgent,
  useEnginesList,
  type EngineRunFile,
  type InstalledTerminalAgent,
  type TerminalAgentId,
} from "@/features/agents";
import { hasChat } from "@misty/work/engines/engine_names";
import { hostLabel } from "@/features/editor";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { createLogicalSessionId, useSessionRegistry } from "@/features/sessions";
import { useAgentsOn } from "./elsewhere/agents_elsewhere";
import { availableTerminalAgents, workspaceAgents } from "./workspace_agent_catalog";
import { readWorkspaceFolder } from "./workspace_folder";
import { rememberSession, sessionKey } from "./workspace_sessions";
import { showAgentTerminal } from "./agent_terminal";
import { showWorkspaceSession, stageWorkspacePrompt } from "./workspace_session_view";
import { updateLocalWorkspace } from "./catalog";

export function useWorkspaceAgentLauncher(
  account: string,
  scope: string,
  workspaceId: string,
  folder: string | undefined,
  workspaceName?: string,
  /** The linked folder before it was opened. It already tells which computer the agents are on. */
  linked = folder,
) {
  const engines = useEnginesList();
  const hostId = parseRemoteFolder(folder ?? linked)?.hostId;
  const there = useAgentsOn(hostId);
  const { refresh } = there;
  const [extras, setExtras] = useState<InstalledTerminalAgent[]>([]);
  const [discovering, setDiscovering] = useState(false);
  const [launching, setLaunching] = useState(false);
  const generation = useRef(0);
  const pending = useRef(false);
  useLayoutEffect(() => {
    const owner = generation;
    setExtras([]);
    setDiscovering(false);
    setLaunching(false);
    pending.current = false;
    return () => {
      owner.current++;
    };
  }, [account, scope, workspaceId, folder]);

  const discover = useCallback(
    (open: boolean) => {
      if (!open || !folder || !scope) return;
      if (hostId) return refresh();
      const owner = generation.current;
      setDiscovering(true);
      void availableTerminalAgents(scope).then((found) => {
        if (owner !== generation.current) return;
        setExtras(found);
        setDiscovering(false);
      });
    },
    [folder, hostId, refresh, scope],
  );

  const options = useMemo(
    () =>
      hostId
        ? (there.agents ?? [])
            // An agent on another computer has only its chat to work through.
            .filter((agent) => hasChat(agent.id))
            .map((agent) => ({ value: agent.id, label: agent.name }))
        : workspaceAgents(engines.data, extras)
            .filter((item) => item.installed && !item.unavailable)
            .map((item) => ({ value: item.id, label: item.name })),
    [engines.data, extras, hostId, there.agents],
  );

  async function start(engine: TerminalAgentId, prompt = "", files?: EngineRunFile[]) {
    if (pending.current) return false;
    if (!folder) throw new Error("Link a local folder to start an agent in this workspace.");
    const selected = options.find((option) => option.value === engine);
    if (!selected) throw new Error("Choose an installed agent.");
    const inTerminal = !hasChat(engine);
    if (inTerminal && files?.length)
      throw new Error(
        `${selected.label} works in its terminal, which can’t take attached files. Remove them to start.`,
      );
    const owner = generation.current;
    const current = () => owner === generation.current;
    pending.current = true;
    setLaunching(true);
    try {
      const live = await readWorkspaceFolder(account, folder);
      if (!current()) return false;
      // An agent on another computer has no terminal here. Its chat stands for it.
      const chat = hostId ? createLogicalSessionId() : undefined;
      const id = chat ?? (await openWorkspaceAgent(scope, live.path, engine, current));
      if (!id) return false;
      rememberSession(sessionKey(scope, workspaceId), id);
      if (!current()) return false;
      const trimmed = prompt.trim();
      const reg = useSessionRegistry.getState();
      if (typeof reg?.findByRuntimeId === "function" && typeof reg?.upsertSession === "function") {
        const existing = reg.findByRuntimeId(id);
        const now = Date.now();
        const sessionId = chat ?? existing?.sessionId ?? createLogicalSessionId();
        reg.upsertSession({
          sessionId,
          account: account || reg.account || "local",
          workspaceId,
          workspaceName: workspaceName || workspaceId,
          checkoutId: live.git?.branch || "default",
          checkoutLabel: live.git?.branch || "default",
          activeDeviceId: hostId ?? "local",
          activeDeviceName: hostId ? hostLabel(hostId) : "Local",
          agentName: selected.label,
          provider: engine,
          model: existing?.model ?? "",
          status: trimmed && !inTerminal ? "working" : "idle",
          statusDetail: "",
          linkedTaskId: existing?.linkedTaskId ?? null,
          linkedSpaceId: existing?.linkedSpaceId ?? null,
          linkedTaskKey: existing?.linkedTaskKey ?? null,
          bindings: chat
            ? []
            : [
                ...(existing?.bindings ?? []).filter((b) => b.bindingId !== id),
                {
                  bindingId: id,
                  sessionId,
                  deviceId: "local",
                  kind: inTerminal ? "terminal_pty" : "agent_engine",
                  ptyId: id,
                  alive: true,
                  updatedAt: now,
                },
              ],
        });
      }
      if (trimmed) stageWorkspacePrompt(id, trimmed, files);
      showWorkspaceSession(scope, workspaceId, {
        kind: "agent",
        title: selected.label,
        provider: engine,
        target: id,
        mode: inTerminal ? "terminal" : "chat",
      });
      if (inTerminal) showAgentTerminal();
      updateLocalWorkspace(scope, workspaceId, { lastActivityAt: Date.now() });
      return true;
    } finally {
      if (current()) {
        pending.current = false;
        setLaunching(false);
      }
    }
  }
  return {
    options,
    discover,
    discovering,
    launching,
    start,
    loading: hostId ? !there.agents && !there.error : engines.loading,
    error: hostId ? !there.agents && Boolean(there.error) : engines.error,
    /** The other computer the agents are on, and why it can't say which ones it has. */
    elsewhere: hostId
      ? { hostId, name: hostLabel(hostId), problem: there.agents ? undefined : there.error }
      : undefined,
  };
}

export type WorkspaceAgentLauncher = ReturnType<typeof useWorkspaceAgentLauncher>;
