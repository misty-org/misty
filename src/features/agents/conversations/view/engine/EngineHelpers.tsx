import { ToolList, ToolRow } from "@misty/ui";
import type { TurnHelper } from "@/features/agents/turns/turn_items";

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

export function EngineHelpers(props: {
  helpers: TurnHelper[];
  openId?: string;
  onOpen(helper: TurnHelper, alternate?: boolean): void;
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
                onAlternateToggle={() => props.onOpen(helper, true)}
              />
            </li>
          );
        })}
      </ToolList>
    </div>
  );
}
