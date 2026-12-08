import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useMemo, useRef } from "react";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useThreadStore } from "@/features/agents/channel-threads/thread_store";
import { threadTitleOf } from "@/features/agents/channel-threads/thread_actions";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { notify } from "@misty/ui";

export interface TrayChat {
  id: string;
  agentId: string;
  title: string;
  agentName: string;
  status: "working" | "needs-you";
}

const MOST_CHATS = 6;

const LIVE = new Set(["running", "queued", "awaiting_approval", "awaiting_intervention"]);

async function stopAllAgents() {
  const { entries } = await aiSurfaceAPI.activity("");
  const runs = entries.filter((entry) => !entry.parent_run_id && LIVE.has(entry.state));
  const stopped = await Promise.all(
    runs.map((entry) =>
      aiSurfaceAPI.cancelInvocation(entry.run_id || entry.id).then(
        () => true,
        () => false,
      ),
    ),
  );
  const failed = stopped.filter((ok) => !ok).length;
  if (failed) notify({ message: "Some agents couldn't be stopped.", tone: "error" });
  else if (stopped.length)
    notify({
      message: stopped.length === 1 ? "Stopped 1 agent" : `Stopped ${stopped.length} agents`,
    });
}

interface TrayActions {
  onOpenChat(agentId: string, chatId: string): void;
}

function useTrayAgents(actions: TrayActions): void {
  const channels = useThreadStore((state) => state.channels);
  const agents = usePersonalAgentsStore((state) => state.agents);
  const latest = useRef(actions);
  latest.current = actions;
  const available = hasTauriInternals();

  const chats = useMemo<TrayChat[]>(() => {
    const working = Object.values(channels).flatMap((channel) =>
      channel.threads
        .filter((thread) => thread.lease_user_id)
        .map((thread) => ({ channel, thread })),
    );
    working.sort((a, b) => b.thread.updated_at.localeCompare(a.thread.updated_at));
    const busy: TrayChat[] = [];
    for (const { channel, thread } of working) {
      const agent = agents.find((item) => item.id === channel.place.agentId);
      if (!agent) continue;
      busy.push({
        id: thread.id,
        agentId: agent.id,
        title: threadTitleOf(channel.titles[thread.id], thread.main) || agent.name,
        agentName: agent.name,
        status: "working",
      });
      if (busy.length === MOST_CHATS) break;
    }
    return busy;
  }, [agents, channels]);

  const key = JSON.stringify(chats);
  useEffect(() => {
    if (!available) return;
    void invoke("tray_agents", { chats: JSON.parse(key) as TrayChat[] }).catch(() => undefined);
  }, [available, key]);

  useEffect(() => {
    if (!available) return;
    const current = getCurrentWindow();
    const removes = [
      current.listen<TrayChat>("misty://tray-open-chat", ({ payload }) =>
        latest.current.onOpenChat(payload.agentId, payload.id),
      ),
      current.listen(
        "misty://tray-stop-agents",
        () =>
          void stopAllAgents().catch(() =>
            notify({ message: "Couldn't stop the agents. Try again.", tone: "error" }),
          ),
      ),
    ];
    return () => removes.forEach((remove) => void remove.then((stop) => stop()));
  }, [available]);
}

export function TrayAgentsSync(props: TrayActions): null {
  useTrayAgents(props);
  return null;
}
