import { runSummary, stepArgs, stepTarget, toolParts, type ProgressStep } from "@misty/work/progress/progress_timeline";
import {
  exploreGroups,
  exploreSummary,
  exploring,
  failureLine,
  plainLine,
  progressParts,
  stepView,
  type StepEntry,
} from "@misty/work/progress/step_view";
import { commandOf, resultText } from "@misty/work/progress/tool_result";
import { usageLimitNotice } from "@misty/work/progress/usage_limits";
import type { AiProgressItem } from "@misty/work/runs/invocation_types";
import { stepChanges } from "@misty/work/turns/turn_review";
import { DiffBlock, Text, ToolList, ToolOutput, ToolRow, TurnFold } from "@misty/ui-native";
import { View } from "react-native";

export type Thinking = { text: string; answering: boolean };

/** What the agent thought, in one quiet line that opens to all of it. */
export function ThinkingRow({ text, answering }: Thinking) {
  return (
    <ToolRow name={answering ? "Thought" : "Thinking"} target={answering ? plainLine(text) : ""} state={answering ? "done" : "running"}>
      <ToolOutput plain text={text.trim()} />
    </ToolRow>
  );
}

/** Each run of an agent's steps behind one line that says what they did. */
export function Steps({ items, live, thinking }: { items: AiProgressItem[]; live: boolean; thinking?: Thinking }) {
  // A segment holds steps alone: what the agent wrote between them has segments of its own.
  const runs = progressParts(items, live).filter((part): part is [StepEntry, ...StepEntry[]] => Array.isArray(part));
  if (!runs.length) return thinking ? <ToolList><ThinkingRow {...thinking} /></ToolList> : null;
  return runs.map((run, index) => (
    <TurnFold key={run[0].key} summary={runSummary(run.map((entry) => entry.step))} working={live && index === runs.length - 1}>
      <ToolList>
        {index === 0 && thinking ? <ThinkingRow {...thinking} /> : null}
        {exploreGroups(run).map((item) => (item.type === "explore" ? <Explored key={item.key} steps={item.steps} /> : <Step key={item.key} step={item.step} />))}
      </ToolList>
    </TurnFold>
  ));
}

function Explored({ steps }: { steps: ProgressStep[] }) {
  return (
    <ToolRow name="Explored" target={exploreSummary(steps)}>
      <View className="gap-1">
        {steps.map((step, index) => (
          <Text key={step.id || index} size="meta" tone="muted">
            {toolParts(step.name, false, stepArgs(step)).verb} <Text size="meta">{stepTarget(step)}</Text>
          </Text>
        ))}
      </View>
    </ToolRow>
  );
}

const looksLikePath = (text: string) => /[\\/]/.test(text) && !/\s/.test(text) && !/^https?:/.test(text);

function Step({ step }: { step: ProgressStep }) {
  const { verb, said, target, lines, end, failed, running } = stepView(step);
  const command = commandOf(step.args);
  // A command is whole in its own row unless the agent described it instead.
  const shown = [said && command ? `$ ${command.command}` : "", exploring(step) || lines ? "" : (resultText(step.result)?.text ?? step.activity?.output ?? "")]
    .filter(Boolean)
    .join("\n\n");
  const why = failed ? (usageLimitNotice(step.error) ?? (step.error || failureLine(step))) : "";
  const changes = lines && !failed ? stepChanges(step.args) : [];
  const body = shown || why;
  return (
    <ToolRow
      name={verb}
      said={said || undefined}
      target={target}
      path={looksLikePath(target)}
      lines={lines}
      end={end || undefined}
      state={running ? "running" : failed ? "failed" : "done"}
      under={failed ? failureLine(step) : undefined}
    >
      {changes.length ? (
        <View className="gap-2">{changes.map((input, index) => <DiffBlock key={index} input={input} />)}</View>
      ) : body ? (
        <ToolOutput text={body} />
      ) : null}
    </ToolRow>
  );
}
