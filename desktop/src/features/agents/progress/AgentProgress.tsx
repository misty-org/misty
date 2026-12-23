import { useId, useState, type ReactNode } from "react";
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
  type TurnPicture,
} from "@misty/ui";
import { Fold } from "./WorkGroup";
import {
  EngineThinking,
  ThinkingStep,
} from "@/features/agents/conversations/view/engine/EngineThinking";
import {
  runSummary,
  stepArgs,
  stepTarget,
  toolParts,
  toolLabel,
  type ProgressStep,
  type ProgressTool,
} from "@misty/work/progress/progress_timeline";
import {
  exploreGroups,
  exploreSummary,
  exploring,
  failureLine,
  progressParts,
  runningStep,
  stepNotFinished,
  stepView,
  type StepEntry,
} from "@misty/work/progress/step_view";
import { usageLimitNotice, usageLimitNotices } from "@misty/work/progress/usage_limits";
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
    <div className="grid gap-2 py-1">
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
  const open = chosen ?? working;
  const setOpen = (next: boolean) => setChosen(next);
  const stepsId = useId();
  const pictures = picturesOf(steps.map((entry) => entry.step));
  return (
    <div className="grid">
      <TurnFold
        summary={runSummary(steps.map((entry) => entry.step))}
        open={open}
        onToggle={() => setOpen(!open)}
        controls={stepsId}
        pictures={pictures.length ? pictures : undefined}
      />
      <Fold id={stepsId} open={open} onReveal={() => setOpen(true)}>
        <ToolList label="Steps">
          {lead}
          {exploreGroups(steps).map((item) =>
            item.type === "explore" ? (
              <Explore key={item.key} steps={item.steps} />
            ) : (
              <Step key={item.key} step={item.step} />
            ),
          )}
        </ToolList>
      </Fold>
    </div>
  );
}

function Explore({ steps }: { steps: ProgressStep[] }) {
  const [open, setOpen] = useState(false);
  const bodyId = useId();
  return (
    <li>
      <ToolRow
        name="Explored"
        target={exploreSummary(steps)}
        open={open}
        onToggle={() => setOpen(!open)}
        controls={bodyId}
      />
      <Fold id={bodyId} open={open} onReveal={() => setOpen(true)}>
        <ToolBody>
          {steps.map((step, index) => (
            <Text key={step.id || index} size="meta" tone="muted">
              {toolParts(step.name, false, stepArgs(step)).verb}{" "}
              <Text as="span" bare size="meta" tone="default">
                {stepTarget(step)}
              </Text>
            </Text>
          ))}
        </ToolBody>
      </Fold>
    </li>
  );
}

const looksLikePath = (text: string) =>
  /[\\/]/.test(text) && !/\s/.test(text) && !/^https?:/.test(text);

function Step({ step }: { step: ProgressStep }) {
  const [open, setOpen] = useState(false);
  const outputId = useId();
  const { verb, said, target, lines, end, running, failed } = stepView(step);
  const output = exploring(step) ? null : stepOutput(step);
  const appView = hasConnectedAppView(step);
  const opens = Boolean(output) || appView;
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
        name={verb}
        said={said || undefined}
        target={target ? looksLikePath(target) ? <ToolPath path={target} /> : target : undefined}
        meta={meta}
        state={running ? "running" : failed ? "failed" : "done"}
        open={opens ? open : undefined}
        onToggle={opens ? () => setOpen(!open) : undefined}
        controls={opens ? outputId : undefined}
      />
      {failed && !open ? (
        <ToolBody>
          <Text size="meta" tone="muted">
            {failureLine(step)}
          </Text>
        </ToolBody>
      ) : null}
      {opens ? (
        <Fold id={outputId} open={open} onReveal={() => setOpen(true)}>
          <ToolBody>
            {appView && open ? <ConnectedAppView args={step.args} result={step.result} /> : null}
            {output}
          </ToolBody>
        </Fold>
      ) : null}
    </li>
  );
}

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
