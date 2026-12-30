import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import { cancelSubAgentsOf } from "./delegation_runs";
import { registerLocalTools } from "./host";

const ended = new Set(["invocation.completed", "invocation.failed", "invocation.canceled"]);

export function startLocalRunWork(): () => void {
  // The only tool that still runs in a window. The rest run in the background program or in the app itself.
  registerLocalTools({
    "agent.orchestration": async (request) =>
      (await import("./orchestration/host")).coordinate(request),
  });
  const stop = watchAllRunEvents((runId, event) => {
    if (ended.has(event.type))
      void cancelSubAgentsOf(runId, undefined, event.type === "invocation.completed").catch(
        () => undefined,
      );
  });
  return stop;
}
export {
  DEFAULT_MODEL_SELECTION_GUIDE,
  mergeModelSelectionGuidesWithTeam,
  useModelSelectionGuideState,
} from "./orchestration/worker_selection";
