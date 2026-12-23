import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  openWorkspaceAgent,
  useEnginesList,
  type InstalledTerminalAgent,
  type TerminalAgentId,
} from "@/features/agents";
import { parseRemoteFolder } from "@/shared/lib/remote_folder";
import { createLogicalSessionId, useSessionRegistry } from "@/features/sessions";
import { availableTerminalAgents, workspaceAgents } from "./workspace_agent_catalog";
import { readWorkspaceFolder } from "./workspace_folder";
import { rememberSession, sessionKey } from "./workspace_sessions";
import { showWorkspaceSession, stageWorkspacePrompt } from "./workspace_session_view";
import { updateLocalWorkspace } from "./catalog";

const AGENTS_ELSEWHERE =
  "Agents can’t start from here in a folder on another computer yet. Open a terminal and start one there.";

export function useWorkspaceAgentLauncher(
  account: string,
  scope: string,
  workspaceId: string,
  folder: string | undefined,
  workspaceName?: string,
) {
  const engines = useEnginesList();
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
      const owner = generation.current;
      setDiscovering(true);
      void availableTerminalAgents(scope).then((found) => {
        if (owner !== generation.current) return;
        setExtras(found);
        setDiscovering(false);
      });
    },
    [folder, scope],
  );

  const options = useMemo(
    () =>
      workspaceAgents(engines.data, extras)
        .filter((item) => item.installed && !item.unavailable)
        .map((item) => ({ value: item.id, label: item.name })),
    [engines.data, extras],
  );

  async function start(engine: TerminalAgentId, prompt = "") {
    if (pending.current) return false;
    if (!folder) throw new Error("Link a local folder to start an agent in this workspace.");
    if (parseRemoteFolder(folder)) throw new Error(AGENTS_ELSEWHERE);
    const selected = options.find((option) => option.value === engine);
    if (!selected) throw new Error("Choose an installed agent.");
    const owner = generation.current;
    const current = () => owner === generation.current;
    pending.current = true;
    setLaunching(true);
    try {
      const live = await readWorkspaceFolder(account, folder);
      if (!current()) return false;
      const id = await openWorkspaceAgent(scope, live.path, engine, current);
      if (!id) return false;
      rememberSession(sessionKey(scope, workspaceId), id);
      if (!current()) return false;
      const trimmed = prompt.trim();
      const reg = useSessionRegistry.getState();
      if (typeof reg?.findByRuntimeId === "function" && typeof reg?.upsertSession === "function") {
        const existing = reg.findByRuntimeId(id);
        const now = Date.now();
        const sessionId = existing?.sessionId ?? createLogicalSessionId();
        reg.upsertSession({
          sessionId,
          account: account || reg.account || "local",
          workspaceId,
          workspaceName: workspaceName || workspaceId,
          checkoutId: live.git?.branch || "default",
          checkoutLabel: live.git?.branch || "default",
          activeDeviceId: "local",
          activeDeviceName: "Local",
          agentName: selected.label,
          provider: engine,
          model: existing?.model ?? "",
          status: trimmed ? "working" : "idle",
          statusDetail: "",
          linkedTaskId: existing?.linkedTaskId ?? null,
          linkedSpaceId: existing?.linkedSpaceId ?? null,
          linkedTaskKey: existing?.linkedTaskKey ?? null,
          bindings: [
            ...(existing?.bindings ?? []).filter((b) => b.bindingId !== id),
            {
              bindingId: id,
              sessionId,
              deviceId: "local",
              kind: "agent_engine",
              ptyId: id,
              alive: true,
              updatedAt: now,
            },
          ],
        });
      }
      if (trimmed) stageWorkspacePrompt(id, trimmed);
      showWorkspaceSession(scope, workspaceId, {
        kind: "agent",
        title: selected.label,
        provider: engine,
        target: id,
        mode: "chat",
      });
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
    loading: engines.loading,
    error: engines.error,
  };
}

export type WorkspaceAgentLauncher = ReturnType<typeof useWorkspaceAgentLauncher>;
