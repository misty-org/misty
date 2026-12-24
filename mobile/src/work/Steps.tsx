import { looksLikePath, runSummary, stepArgs, stepTarget, toolParts, type ProgressStep } from "@misty/work/progress/progress_timeline";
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
import { argsText, commandOf, resultText } from "@misty/work/progress/tool_result";
import { usageLimitNotice } from "@misty/work/progress/usage_limits";
import type { AiProgressItem } from "@misty/work/runs/invocation_types";
import { stepChanges } from "@misty/work/turns/turn_review";
import { Button, DiffBlock, Text, ToolList, ToolOutput, ToolRow, TurnFold } from "@misty/ui-native";
import * as Clipboard from "expo-clipboard";
import { Copy } from "lucide-react-native";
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

function Step({ step }: { step: ProgressStep }) {
  const { verb, said, target, lines, end, failed, running } = stepView(step);
  const command = commandOf(step.args);
  const looked = exploring(step);
  const why = failed ? (usageLimitNotice(step.error) ?? (step.error || failureLine(step))) : "";
  const output = lines ? "" : (looked ? "" : (resultText(step.result)?.text ?? step.activity?.output ?? "")) || why;
  // A command is whole in its own row unless the agent described it instead.
  const printed = [said && command ? `$ ${command.command}` : "", output].filter(Boolean).join("\n\n");
  // The row already names what a command, a search or an edit was about.
  const given = command || looked || lines ? "" : argsText(step.args);
  const rows = step.activity?.rows ?? [];
  const changes = lines && !failed ? stepChanges(step.args) : [];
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
      ) : given || printed || rows.length || (lines && why) ? (
        <>
          {rows.map((row, index) => (
            <View key={index} className="flex-row gap-3">
              <Text size="meta" className="min-w-0 flex-1">{row.title}</Text>
              {row.meta ? <Text size="meta" tone="muted">{row.meta}</Text> : null}
            </View>
          ))}
          {given ? <Printed title="Parameters" text={given} /> : null}
          {given && printed ? <Printed title="Result" text={printed} /> : printed ? <ToolOutput text={printed} /> : null}
          {lines && why ? <ToolOutput plain text={why} /> : null}
          {command ? <Button size="sm" variant="quiet" icon={Copy} label="Copy command" className="-ml-2 self-start" onPress={() => void Clipboard.setStringAsync(command.command)} /> : null}
        </>
      ) : null}
    </ToolRow>
  );
}

const Printed = ({ title, text }: { title: string; text: string }) => (
  <View>
    <Text size="meta" weight="medium">{title}</Text>
    <ToolOutput text={text} />
  </View>
);
