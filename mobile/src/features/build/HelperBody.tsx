import { helperEnded, type TurnHelper } from "@misty/agent-kit/turns/turnItems";
import { Markdown, Text, ToolList, ToolRow } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";

const stepStates = { running: "running", completed: "done", failed: "failed" } as const;

/** What one of the agent's helpers did, and what it reported back. */
export function HelperBody({ helper }: { helper: TurnHelper }) {
  const summary = helper.summary?.trim();
  if (!helper.steps.length && !summary)
    return (
      <Text size="meta" tone="muted">
        {helperEnded(helper.state) ? "It reported nothing back." : "Waiting for it"}
      </Text>
    );
  return (
    <>
      {helper.steps.length ? (
        <ToolList>
          {helper.steps.map((step) => (
            <ToolRow
              key={step.id}
              kind={step.kind}
              name={step.name}
              target={step.detail}
              state={stepStates[step.state]}
            />
          ))}
        </ToolList>
      ) : null}
      {summary ? (
        <Markdown text={summary} onCopy={(code) => void Clipboard.setStringAsync(code)} />
      ) : null}
    </>
  );
}
