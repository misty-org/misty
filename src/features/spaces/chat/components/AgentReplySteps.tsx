import { useId, useState } from "react";
import { ToolList, ToolRow, TurnFold } from "@misty/ui";

function summaryOf(steps: string[]) {
  const failed = steps.filter((step) => step.endsWith("(failed)")).length;
  const counted = `${steps.length} ${steps.length === 1 ? "step" : "steps"}`;
  return failed ? `${counted}, ${failed} failed` : counted;
}

export function AgentReplySteps({ steps, model }: { steps: string[]; model?: string }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  if (!steps.length && !model) return null;
  return (
    <div className="grid gap-1 pb-1">
      <TurnFold
        summary={steps.length ? summaryOf(steps) : "No steps"}
        meta={model || undefined}
        open={open}
        controls={id}
        onToggle={() => setOpen((current) => !current)}
      />
      {open && steps.length ? (
        <div id={id}>
          <ToolList label="Steps">
            {steps.map((step, index) => {
              const failed = step.endsWith("(failed)");
              const said = failed ? step.slice(0, -" (failed)".length) : step;
              return (
                <li key={`${index}:${step}`}>
                  <ToolRow name={said} said={said} state={failed ? "failed" : "done"} />
                </li>
              );
            })}
          </ToolList>
        </div>
      ) : null}
    </div>
  );
}
