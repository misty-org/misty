import { runSummary, type ProgressStep } from "@misty/agent-kit/progress/progressTimeline";
import {
  failureLine,
  plainLine,
  progressParts,
  stepView,
  type StepEntry,
} from "@misty/agent-kit/progress/stepView";
import { argsText, commandOf, resultText } from "@misty/agent-kit/progress/toolResult";
import { usageLimitNotice } from "@misty/agent-kit/progress/usageLimits";
import type { AiProgressItem } from "@misty/agent-kit/runs/invocationTypes";
import { stepChanges } from "@misty/agent-kit/turns/turnReview";
import { Button, DiffBlock, Text, ToolList, ToolOutput, ToolRow, TurnFold } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Copy } from "lucide-react-native";
import { View } from "react-native";

export type Thinking = { text: string; answering: boolean };

/** What the agent thought, in one quiet line that opens to all of it. */
export function ThinkingRow({ text, answering }: Thinking) {
  return (
    <ToolRow
      kind="thought"
      name={answering ? "Thought" : "Thinking"}
      said={answering ? plainLine(text) : undefined}
      state={answering ? "done" : "running"}
    >
      <ToolOutput plain text={text.trim()} />
    </ToolRow>
  );
}

/** Each run of an agent's steps behind one line that says what they did. A step on its own is its own line. */
export function Steps({
  items,
  live,
  thinking,
}: {
  items: AiProgressItem[];
  live: boolean;
  thinking?: Thinking;
}) {
  // A segment holds steps alone: what the agent wrote between them has segments of its own.
  const runs = progressParts(items, live).filter((part): part is [StepEntry, ...StepEntry[]] =>
    Array.isArray(part),
  );
  if (!runs.length)
    return thinking ? (
      <ToolList plain>
        <ThinkingRow {...thinking} />
      </ToolList>
    ) : null;
  return runs.map((run, index) => {
    const thought = index === 0 && thinking;
    const alone = run.length === 1 && !thought;
    const steps = (
      <ToolList key={run[0].key} plain={alone}>
        {thought ? <ThinkingRow {...thinking} /> : null}
        {run.map((item) => (
          <Step key={item.key} step={item.step} />
        ))}
      </ToolList>
    );
    if (alone) return steps;
    return (
      <TurnFold
        key={run[0].key}
        summary={runSummary(run.map((entry) => entry.step))}
        working={live && index === runs.length - 1}
      >
        {steps}
      </TurnFold>
    );
  });
}

function Step({ step }: { step: ProgressStep }) {
  const { kind, verb, said, target, path, lines, end, failed, stopped, running } = stepView(step);
  const command = commandOf(step.args);
  const looked = ["read", "search", "web"].includes(kind) && Boolean(target);
  const why = failed ? (usageLimitNotice(step.error) ?? (step.error || failureLine(step))) : "";
  const output = lines ? "" : (resultText(step.result)?.text ?? step.activity?.output ?? "") || why;
  // A command is whole in its own row unless the agent described it instead.
  const printed = [said && command ? `$ ${command.command}` : "", output]
    .filter(Boolean)
    .join("\n\n");
  // The row already names what a command, a search or an edit was about.
  const given = command || looked || lines ? "" : argsText(step.args);
  const rows = step.activity?.rows ?? [];
  const changes = lines && !failed ? stepChanges(step.args) : [];
  return (
    <ToolRow
      kind={kind}
      name={verb}
      said={said || undefined}
      target={target}
      path={Boolean(path)}
      lines={lines}
      end={end || undefined}
      state={running ? "running" : failed ? "failed" : "done"}
      under={failed || stopped ? failureLine(step) : undefined}
    >
      {changes.length ? (
        <View className="gap-2">
          {changes.map((input, index) => (
            <DiffBlock key={index} input={input} />
          ))}
        </View>
      ) : given || printed || rows.length || (lines && why) ? (
        <>
          {rows.map((row, index) => (
            <View key={index} className="flex-row gap-3">
              <Text size="meta" className="min-w-0 flex-1">
                {row.title}
              </Text>
              {row.meta ? (
                <Text size="meta" tone="muted">
                  {row.meta}
                </Text>
              ) : null}
            </View>
          ))}
          {given ? <Printed title="Parameters" text={given} /> : null}
          {given && printed ? (
            <Printed title="Result" text={printed} />
          ) : printed ? (
            <ToolOutput text={printed} />
          ) : null}
          {lines && why ? <ToolOutput plain text={why} /> : null}
          {command ? (
            <Button
              size="sm"
              variant="quiet"
              icon={Copy}
              label="Copy command"
              className="-ml-2 self-start"
              onPress={() => void Clipboard.setStringAsync(command.command)}
            />
          ) : null}
        </>
      ) : null}
    </ToolRow>
  );
}

const Printed = ({ title, text }: { title: string; text: string }) => (
  <View>
    <Text size="meta" weight="medium">
      {title}
    </Text>
    <ToolOutput text={text} />
  </View>
);
