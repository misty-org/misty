import { invoke } from "@/native/invoke";
import type {
  AgentSubagent,
  AiCitation,
  AiInvocationCreated,
  AiProgressItem,
} from "@misty/work/runs/invocation_types";
import type { AiInvocationRequest } from "./invocation_request";

export * from "./ai_settings_types";
export { subscribeToAiInvocation } from "./invocation_subscription";
import { changeAgentSettings, readAgentSettings } from "./local_ai_settings";
import { localRunProgress } from "@/features/agents/runs/local-run/run_state";
import { startLocalRun } from "@/features/agents/runs/local-run/start_run";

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
    const { cancelSubAgentsOf } = await import("@/features/agents/tools/delegation_tools");
    await cancelSubAgentsOf(invocationId).catch(() => undefined);
    return { state: "canceled" };
  },
  pauseInvocation: (invocationId: string) =>
    invoke<boolean>("agent_run_pause", { runId: invocationId, paused: true }),
  resumeInvocation: (invocationId: string) =>
    invoke<boolean>("agent_run_pause", { runId: invocationId, paused: false }),
};
