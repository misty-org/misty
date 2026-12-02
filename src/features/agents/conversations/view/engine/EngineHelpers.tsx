import { ToolList, ToolRow } from "@misty/ui";
import type { AgentSubagent } from "@/features/agents/runs/invocations/invocation_types";
import type { EngineHelper } from "./engine_turn_store";

const verbs: Record<EngineHelper["state"], string> = {
  working: "Working",
  waiting: "Waiting",
  done: "Done",
  failed: "Didn’t finish",
  stopped: "Stopped",
};

const rowStates: Record<EngineHelper["state"], "running" | "done" | "failed" | "waiting"> = {
  working: "running",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
};

export function helperName(helper: EngineHelper) {
  return helper.title || (helper.kind === "task" ? "Background task" : "Helper");
}

export function mistyHelper(subagent: AgentSubagent): EngineHelper {
  const state: EngineHelper["state"] =
    subagent.state === "completed"
      ? "done"
      : subagent.state === "failed"
        ? "failed"
        : subagent.state === "canceled"
          ? "stopped"
          : subagent.state.startsWith("awaiting")
            ? "waiting"
            : "working";
  return {
    id: subagent.invocationId,
    kind: "agent",
    title: subagent.goal,
    state,
    summary: subagent.summary,
    steps: [],
    told: true,
  };
}

export function EngineHelpers(props: {
  helpers: EngineHelper[];
  openId?: string;
  onOpen(helper: EngineHelper): void;
}) {
  if (!props.helpers.length) return null;
  return (
    <div className="my-3">
      <ToolList label="Helpers">
        {props.helpers.map((helper) => {
          const steps = helper.steps.length;
          return (
            <li key={helper.id}>
              <ToolRow
                name={verbs[helper.state]}
                target={helperName(helper)}
                meta={steps ? (steps === 1 ? "1 step" : `${steps} steps`) : undefined}
                state={rowStates[helper.state]}
                open={props.openId === helper.id}
                onToggle={() => props.onOpen(helper)}
              />
            </li>
          );
        })}
      </ToolList>
    </div>
  );
}
