import { invoke } from "@api/native/invoke";
import type {
  AgentSubagent,
  AiCitation,
  AiInvocationCreated,
  AiProgressItem,
} from "@misty/agent-kit/runs/invocationTypes";
import type { AiInvocationRequest } from "./invocationRequest";

export * from "./aiSettingsTypes";
export { subscribeToAiInvocation } from "./invocationSubscription";
import { changeAgentSettings, readAgentSettings } from "./localAiSettings";
import { localRunProgress } from "@features/agents/runs/local-run/runState";
import { startLocalRun } from "@features/agents/runs/local-run/startRun";

export const aiSurfaceAPI = {
  settings: async () => ({ settings: await readAgentSettings() }),
  updateAgentSites: (change: { blocked_sites: string[] }) =>
    changeAgentSettings({ agent_blocked_sites: change.blocked_sites }),
  updatePaymentsAsk: (paymentsAsk: boolean) => changeAgentSettings({ payments_ask: paymentsAsk }),
  updateAppActionsAsk: (appActionsAsk: boolean) =>
    changeAgentSettings({ app_actions_ask: appActionsAsk }),
  updateKeepAwake: (keepAwake: boolean) =>
    changeAgentSettings({ keep_awake_for_agents: keepAwake }),
  createInvocation: (input: AiInvocationRequest): Promise<AiInvocationCreated> =>
    startLocalRun(input),
  invocationProgress: (
    invocationId: string,
  ): Promise<{
    items: AiProgressItem[];
    citations?: AiCitation[];
    subagents?: AgentSubagent[];
  }> => localRunProgress(invocationId),
  cancelInvocation: async (invocationId: string) => {
    await invoke("agent_run_cancel", { runId: invocationId });
    const { cancelSubAgentsOf } = await import("@features/agents/tools/delegationTools");
    await cancelSubAgentsOf(invocationId).catch(() => undefined);
    return { state: "canceled" };
  },
  pauseInvocation: (invocationId: string) =>
    invoke<boolean>("agent_run_pause", { runId: invocationId, paused: true }),
  resumeInvocation: (invocationId: string) =>
    invoke<boolean>("agent_run_pause", { runId: invocationId, paused: false }),
};
