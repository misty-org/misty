import { ToolList, ToolRow } from "@misty/ui";
import { helperName, helperSteps, helperWords } from "@misty/work/turns/turn_body";
import type { TurnHelper } from "@misty/work/turns/turn_items";

const rowStates: Record<TurnHelper["state"], "running" | "done" | "failed" | "waiting"> = {
  working: "running",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
};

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
          return (
            <li key={helper.id}>
              <ToolRow
                kind="agent"
                name={helperWords[helper.state]}
                target={helperName(helper)}
                meta={helperSteps(helper)}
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
