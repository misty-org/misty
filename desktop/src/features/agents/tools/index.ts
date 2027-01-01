import { watchAllRunEvents } from "@features/agents/runs/local-run/localRunEvents";
import { registerLocalTools } from "./host";

const ended = new Set(["invocation.completed", "invocation.failed", "invocation.canceled"]);

export function startLocalRunWork(): () => void {
  // The only tool that still runs in a window. The rest run in the background program or in the app itself.
  registerLocalTools({
    "agent.orchestration": async (request) =>
      (await import("./orchestration/host")).coordinate(request),
  });
  return watchAllRunEvents((runId, event) => {
    if (ended.has(event.type))
      void import("./delegationRuns")
        .then(({ cancelSubAgentsOf }) =>
          cancelSubAgentsOf(runId, event.type === "invocation.completed"),
        )
        .catch(() => undefined);
  });
}
export {
  DEFAULT_MODEL_SELECTION_GUIDE,
  mergeModelSelectionGuidesWithTeam,
  useModelSelectionGuideState,
} from "./orchestration/workerSelection";
