import { browserAvailable } from "@/shared/platform/os";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import { finishWithProposal } from "@/features/agents/runs/local-run/local_run_parts";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { appsTools } from "./apps_tools";
import { cancelSubAgentsOf, delegationTools } from "./delegation_tools";
import { deviceTools } from "./device_tools";
import { registerLocalTools, type LocalToolHandler } from "./host";
import { runStateTools } from "./run_state_tools";
import { spaceTools } from "./space_tools";

const allLocalTools: Record<string, LocalToolHandler> = {
  ...deviceTools,
  ...runStateTools,
  ...appsTools,
  ...spaceTools,
  ...delegationTools,
  "agent.orchestration": async (request) =>
    (await import("./orchestration/host")).coordinate(request),
};

const ended = new Set(["invocation.completed", "invocation.failed", "invocation.canceled"]);

const needsBrowser = (name: string) =>
  name.startsWith("browser.") || name === "screen.open" || name === "screen.close";

/** The tools an agent on this computer can call. */
export function offeredTools(): Record<string, LocalToolHandler> {
  if (browserAvailable()) return allLocalTools;
  return Object.fromEntries(Object.entries(allLocalTools).filter(([name]) => !needsBrowser(name)));
}

export function startLocalRunWork(): () => void {
  registerLocalTools(offeredTools());
  const stop = watchAllRunEvents((runId, event) => {
    if (event.type === "local.artifact_answer")
      void finishWithProposal(runId, event.text, agentAccountId());
    if (ended.has(event.type))
      void cancelSubAgentsOf(runId, undefined, event.type === "invocation.completed").catch(
        () => undefined,
      );
  });
  return stop;
}
