import { useContext, useId, useState, type ReactNode } from "react";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import type { AiProgressItem } from "@misty/work/runs/invocation_types";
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
} from "@misty/ui";
import { Fold } from "./WorkGroup";
import {
  EngineThinking,
  ThinkingStep,
} from "@/features/agents/conversations/view/engine/EngineThinking";
import {
  runSummary,
  toolLabel,
  type ProgressStep,
  type ProgressTool,
} from "@misty/work/progress/progress_timeline";
import {
  failureLine,
  LATEST_STEPS,
  progressParts,
  runningStep,
  stepNotFinished,
  stepView,
  type StepEntry,
} from "@misty/work/progress/step_view";
import { usageLimitNotice, usageLimitNotices } from "@misty/work/progress/usage_limits";
import { ProjectFolder } from "./project_folder";
import { hasToolPayload, ToolPayloadViewer } from "./payload/ToolPayloadViewer";
import { safeTauriAssetUrl } from "@/shared/platform/tauri";
import {
  ConnectedAppView,
  hasConnectedAppView,
} from "@/features/agents/connected-apps/ConnectedAppView";

type Thinking = { text: string; answering: boolean };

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
  const parts = progressParts(items, live);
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
      {parts.map((part, index) =>
        Array.isArray(part) ? (
          <Run
            key={part[0].key}
            steps={part}
            working={live && index === lastPart}
            lead={index === firstRun ? thought : null}
          />
        ) : (
          <Text key={part.key} as="div" bare tone="default" className="w-full">
            <MistyMarkdown size="body">{part.text}</MistyMarkdown>
          </Text>
        ),
      )}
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
  return running ? stepOutput(running) : null;
}

function Run({ steps, working, lead }: { steps: StepEntry[]; working: boolean; lead?: ReactNode }) {
  const [chosen, setChosen] = useState<boolean>();
  const stepsId = useId();
  const pictures = picturesOf(steps.map((entry) => entry.step));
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
  const earlier = working && chosen === undefined ? Math.max(0, steps.length - LATEST_STEPS) : 0;
  const open = chosen ?? (working && !earlier);
  return (
    <div className="grid grid-cols-1">
      <TurnFold
        summary={runSummary(steps.map((entry) => entry.step))}
        open={open}
        more={earlier}
        onToggle={() => setChosen(!open)}
        controls={stepsId}
        pictures={pictures.length ? pictures : undefined}
      />
      <Fold id={stepsId} open={open || earlier > 0} onReveal={() => setChosen(true)}>
        {rows(steps.slice(earlier))}
      </Fold>
    </div>
  );
}

function Step({ step }: { step: ProgressStep }) {
  const [open, setOpen] = useState(false);
  // What a step printed can be long, so it is drawn once someone asks for it.
  const [asked, setAsked] = useState(false);
  const outputId = useId();
  const view = stepView(step, useContext(ProjectFolder));
  const { kind, verb, said, target, path, lines, end, running, failed } = view;
  const appView = hasConnectedAppView(step);
  const opens = hasStepOutput(step) || appView;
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
        under={failed ? failureLine(step) : undefined}
        open={opens ? open : undefined}
        onToggle={opens ? () => show(!open) : undefined}
        controls={opens ? outputId : undefined}
      />
      {opens ? (
        <Fold id={outputId} open={open} onReveal={() => show(true)}>
          {asked ? (
            <ToolBody>
              {appView ? <ConnectedAppView args={step.args} result={step.result} /> : null}
              {stepOutput(step)}
            </ToolBody>
          ) : null}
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
        {usageLimitNotice(error) ?? (error || stepNotFinished)}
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
