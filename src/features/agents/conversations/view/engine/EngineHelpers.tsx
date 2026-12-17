import { ToolList, ToolRow, ToolRunLabel } from "@misty/ui";
import type { AgentSubagent } from "@/features/agents/runs/invocations/invocation_types";
import type { TurnHelper } from "@/features/agents/turns/turn_items";
import { engineDisplayName } from "@/features/agents/personal/engine_display_name";

export type ChatHelper = TurnHelper & {
  delegated?: boolean;
  engine?: string;
  model?: string;
};

const verbs: Record<TurnHelper["state"], string> = {
  working: "Working",
  waiting: "Waiting",
  done: "Done",
  failed: "Didn’t finish",
  stopped: "Stopped",
};

const rowStates: Record<TurnHelper["state"], "running" | "done" | "failed" | "waiting"> = {
  working: "running",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
};

export function helperName(helper: TurnHelper) {
  return helper.title || (helper.kind === "task" ? "Background task" : "Helper");
}

export function helperTarget({ engine, model }: ChatHelper): string {
  const id = engine?.trim();
  return [id ? engineDisplayName(id) : "", model?.trim()].filter(Boolean).join(" / ");
}

export function mistyHelper(subagent: AgentSubagent): ChatHelper {
  const state: TurnHelper["state"] =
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
    delegated: true,
    engine: subagent.engine,
    model: subagent.model,
    title: subagent.goal,
    state,
    summary: subagent.summary,
    steps: [],
    told: true,
  };
}

/** A turn may run provider-native and delegated tasks together. Native rows
 * keep their step history and read-only controls, even on an id collision. */
export function helpersForRun(
  native: readonly TurnHelper[] = [],
  delegated: readonly AgentSubagent[] = [],
): ChatHelper[] {
  const combined = new Map<string, ChatHelper>(native.map((helper) => [helper.id, helper]));
  for (const item of delegated) {
    const previous = combined.get(item.invocationId);
    if (previous && !previous.delegated) continue;
    combined.set(item.invocationId, mistyHelper(item));
  }
  return [...combined.values()];
}

export function EngineHelpers(props: {
  helpers: ChatHelper[];
  openId?: string;
  onOpen(helper: ChatHelper, alternate?: boolean): void;
}) {
  if (!props.helpers.length) return null;
  return (
    <div className="my-3">
      <ToolList label="Helpers">
        {props.helpers.map((helper) => {
          const steps = helper.steps.length;
          const target = helperTarget(helper);
          return (
            <li key={helper.id}>
              <ToolRow
                name={verbs[helper.state]}
                target={helperName(helper)}
                meta={
                  target ? (
                    <ToolRunLabel>{target}</ToolRunLabel>
                  ) : steps ? (
                    steps === 1 ? (
                      "1 step"
                    ) : (
                      `${steps} steps`
                    )
                  ) : undefined
                }
                state={rowStates[helper.state]}
                open={props.openId === helper.id}
                onToggle={() => props.onOpen(helper)}
                onAlternateToggle={() => props.onOpen(helper, true)}
              />
            </li>
          );
        })}
      </ToolList>
    </div>
  );
}
