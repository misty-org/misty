import { appPageScope, LocalToolRejected, registerAppPage } from "@/features/agents";
import { agentOfRun, noteAppAgent } from "./app_agents";
import { useAppControl, type AgentInApp } from "./app_screen";

export interface AppPageView {
  mount: string;
  onPoint(listener: (spot: { agent: string; x: number; y: number }) => void): () => void;
}

export function watchAppPage(options: {
  page: AppPageView;
  instance: string;
  appId: string;
  appName: string;
}) {
  const { page, instance, appName } = options;
  const callers = new Map<string, Omit<AgentInApp, "x" | "y">>();
  let last: Omit<AgentInApp, "x" | "y"> | undefined;
  const unregister = registerAppPage({
    scopeId: appPageScope(page.mount),
    appId: options.appId,
    appName,
    async beforeCall(runId) {
      if (useAppControl.getState().held[instance])
        throw new LocalToolRejected(
          "person_has_control",
          `The person is using ${appName} now and took control back. Wait for them to hand it back, or ask them in the chat.`,
        );
      const agent = await agentOfRun(runId);
      noteAppAgent(instance, agent);
      last = { agentId: agent.id, name: agent.name, runId };
      callers.set(agent.id, last);
    },
  });
  const unpoint = page.onPoint((spot) => {
    const caller = callers.get(spot.agent) ?? last;
    if (caller) useAppControl.getState().point(instance, { ...caller, x: spot.x, y: spot.y });
  });
  return () => {
    unregister();
    unpoint();
  };
}
