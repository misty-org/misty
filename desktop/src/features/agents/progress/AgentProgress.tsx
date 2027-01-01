import { useContext, useId, useState, type ReactNode } from "react";
import { MistyMarkdown } from "@features/agents/runs/markdown/MistyMarkdown";
import type { AiProgressItem } from "@misty/agent-kit/runs/invocationTypes";
import {
  CodeText,
  Text,
  ToolBody,
  ToolLines,
  ToolList,
  ToolPath,
  ToolRow,
  TurnFold,
  TurnPictures,
  type TurnPicture,
} from "@misty-ui/desktop";
import { Fold } from "./WorkGroup";
import {
  EngineThinking,
  ThinkingStep,
} from "@features/agents/conversations/view/engine/EngineThinking";
import {
  runSummary,
  settleProgress,
  toolLabel,
  type ProgressStep,
  type ProgressTool,
} from "@misty/agent-kit/progress/progressTimeline";
import {
  failureLine,
  LATEST_STEPS,
  progressParts,
  runningStep,
  stepNotFinished,
  stepView,
  type NoteEntry,
  type StepEntry,
} from "@misty/agent-kit/progress/stepView";
import { usageLimitNotice, usageLimitNotices } from "@misty/agent-kit/progress/usageLimits";
import { ProjectFolder } from "./projectFolder";
import { hasToolPayload, ToolPayloadViewer } from "./payload/ToolPayloadViewer";
import { safeTauriAssetUrl } from "@shared/platform/tauri";
import { useStepFold } from "@features/agents/conversations/view/allSteps";
import { ImageGenerationCard } from "./ImageGenerationCard";
import { isImageGenerationTool } from "./imageGeneration";

type Thinking = { text: string; answering: boolean };

type ImageEntry = { type: "image"; key: string; step: ProgressTool };
type TimelinePart = NoteEntry | [StepEntry, ...StepEntry[]] | ImageEntry;

function timelineParts(items: AiProgressItem[], live: boolean): TimelinePart[] {
  const settled = live ? items : (settleProgress(items) ?? items);
  const hasImage = settled.some((item) => item.type === "tool" && isImageGenerationTool(item.name));
  if (!hasImage) return progressParts(items, live);

  const parts: TimelinePart[] = [];
  let chunk: AiProgressItem[] = [];
  const flushChunk = () => {
    if (!chunk.length) return;
    parts.push(...progressParts(chunk, live));
    chunk = [];
  };

  settled.forEach((item, index) => {
    if (item.type === "tool" && isImageGenerationTool(item.name)) {
      flushChunk();
      parts.push({
        type: "image",
        key: item.id ? `image:${item.id}` : `image:${index}`,
        step: item,
      });
    } else {
      chunk.push(item);
    }
  });
  flushChunk();
  return parts;
}

export function AgentProgress({
  items,
  live = true,
  thinking,
}: {
  items: AiProgressItem[];
  live?: boolean;
  thinking?: Thinking;
}) {
  if (!items.length)
    return thinking ? <EngineThinking text={thinking.text} answering={thinking.answering} /> : null;

  const parts = timelineParts(items, live);
  const limits = usageLimitNotices(items).map((text) => (
    <Text key={text} as="p" bare size="control" tone="default" className="w-full leading-[1.6]">
      {text}
    </Text>
  ));
  const firstRun = parts.findIndex((part) => Array.isArray(part));
  const lastPart = parts.length - 1;
  const thought = thinking?.text.trim() ? (
    <ThinkingStep text={thinking.text} answering={thinking.answering} />
  ) : null;

  return (
    <div className="flex min-w-0 flex-col gap-2.5">
      {firstRun < 0 && thinking ? (
        <EngineThinking text={thinking.text} answering={thinking.answering} />
      ) : null}
      {parts.map((part, index) => {
        if (Array.isArray(part)) {
          return (
            <Run
              key={part[0].key}
              steps={part}
              working={live && index === lastPart}
              lead={index === firstRun ? thought : null}
            />
          );
        }
        if (part.type === "image") {
          return <ImageGenerationCard key={part.key} step={part.step} live={live} />;
        }
        return (
          <Text key={part.key} as="div" bare tone="default" className="w-full">
            <MistyMarkdown size="body">{part.text}</MistyMarkdown>
          </Text>
        );
      })}
      {limits}
    </div>
  );
}

const MOST_PICTURES = 4;

function picturesOf(steps: ProgressTool[]): TurnPicture[] {
  return steps
    .flatMap((step) =>
      (step.pictures ?? []).map((path) => ({
        src: safeTauriAssetUrl(path),
        label: path.split(/[\\/]/).filter(Boolean).pop() || toolLabel(step.name, false, step.args),
      })),
    )
    .slice(-MOST_PICTURES);
}

export function runningOutput(items: AiProgressItem[] | undefined): ReactNode {
  const running = runningStep(items);
  if (!running || isImageGenerationTool(running.name)) return null;
  return stepOutput(running);
}

function Run({ steps, working, lead }: { steps: StepEntry[]; working: boolean; lead?: ReactNode }) {
  const stepsId = useId();
  const pictures = picturesOf(steps.map((entry) => entry.step));
  const crowded = working && steps.length > LATEST_STEPS;
  const { all, chosen, open, setOpen } = useStepFold(working && !crowded);
  const earlier = crowded && !all && chosen === undefined ? steps.length - LATEST_STEPS : 0;
  // One step says all its fold would say.
  const alone = steps.length === 1 && !lead;
  const rows = (shown: StepEntry[]) => (
    <ToolList label="Steps" plain={alone}>
      {shown.length === steps.length ? lead : null}
      {shown.map((entry) => (
        <Step key={entry.key} step={entry.step} />
      ))}
    </ToolList>
  );
  if (alone)
    return (
      <div className="grid grid-cols-1">
        {rows(steps)}
        {pictures.length ? <TurnPictures pictures={pictures} /> : null}
      </div>
    );
  return (
    <div className="grid grid-cols-1">
      <TurnFold
        summary={runSummary(steps.map((entry) => entry.step))}
        open={open}
        more={earlier}
        onToggle={() => setOpen(!open)}
        controls={stepsId}
        pictures={pictures.length ? pictures : undefined}
      />
      <Fold id={stepsId} open={open || earlier > 0} onReveal={() => setOpen(true)}>
        {rows(steps.slice(earlier))}
      </Fold>
    </div>
  );
}

function Step({ step }: { step: ProgressStep }) {
  // What a step printed can be long, so it is drawn once it is first opened.
  const [asked, setAsked] = useState(false);
  const outputId = useId();
  const view = stepView(step, useContext(ProjectFolder));
  const { kind, verb, said, target, path, lines, end, running, failed, stopped } = view;
  const opens = hasStepOutput(step);
  const { open, setOpen } = useStepFold(false);
  const showBody = asked || open;
  const show = (next: boolean) => {
    if (next) setAsked(true);
    setOpen(next);
  };
  const meta =
    lines || end ? (
      <>
        {lines ? <ToolLines added={lines.additions} removed={lines.deletions} /> : null}
        {end ? <span>{end}</span> : null}
      </>
    ) : undefined;
  return (
    <li>
      <ToolRow
        kind={kind}
        name={verb}
        said={said || undefined}
        target={path ? <ToolPath path={target} /> : target || undefined}
        meta={meta}
        state={running ? "running" : failed ? "failed" : "done"}
        under={failed || stopped ? failureLine(step) : undefined}
        open={opens ? open : undefined}
        onToggle={opens ? () => show(!open) : undefined}
        controls={opens ? outputId : undefined}
      />
      {opens ? (
        <Fold id={outputId} open={open} onReveal={() => show(true)}>
          {showBody ? <ToolBody>{stepOutput(step)}</ToolBody> : null}
        </Fold>
      ) : null}
    </li>
  );
}

const hasStepOutput = (step: ProgressStep) =>
  step.state === "failed" ||
  Boolean(step.activity?.rows?.length || step.activity?.output) ||
  hasToolPayload(step.args, step.result);

function stepOutput(step: ProgressStep): ReactNode {
  const { activity, error, state } = step;
  const parts: ReactNode[] = [];
  if (state === "failed")
    parts.push(
      <Text key="why" wrap tone="muted">
        {usageLimitNotice(error) ?? (error || (step.stopped ? failureLine(step) : stepNotFinished))}
      </Text>,
    );
  if (activity?.rows?.length)
    parts.push(
      <table key="rows" className="w-full border-collapse">
        <tbody className="[&>tr+tr>td]:border-t">
          {activity.rows.map((row, index) => (
            <tr key={index}>
              <Text as="td" bare tone="default" className="py-1 pr-3 align-top">
                {row.title}
              </Text>
              <Text
                as="td"
                bare
                tone="muted"
                className="py-1 text-right align-top whitespace-nowrap"
              >
                {row.meta}
              </Text>
            </tr>
          ))}
        </tbody>
      </table>,
    );
  if (hasToolPayload(step.args, step.result))
    parts.push(
      <ToolPayloadViewer
        key="payload"
        toolName={step.name}
        path={step.path}
        args={step.args}
        result={step.result}
      />,
    );
  else if (activity?.output)
    parts.push(
      <CodeText key="output" tone="muted" className="max-h-[46vh] overflow-auto leading-[1.6]">
        {activity.output}
      </CodeText>,
    );
  return parts.length ? parts : null;
}
