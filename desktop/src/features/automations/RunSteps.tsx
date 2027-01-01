import { useEffect, useState } from "react";
import { ListRow, StateMark, Text } from "@misty-ui/desktop";
import type { BlockLog } from "@misty/agent-kit/workflows";
import { ApprovalCard } from "./ApprovalCard";
import { BlockIcon } from "./BlockIcon";
import { tookText, turnOf } from "./runWords";
import { ValueView } from "./ValueView";
import { askHost, type Question, type Run, type RunDetails } from "./workflowHost";

const marks = {
  running: "working",
  waiting: "waiting",
  done: "done",
  failed: "failed",
} as const;

/** What a run waits on the person for. Read again whenever it starts or stops waiting. */
export function useQuestions(run: Pick<Run, "id" | "status" | "asks"> | null): Question[] {
  const [questions, setQuestions] = useState<Question[]>([]);
  const id = run?.id;
  const waiting = run?.status === "waiting";
  // One more can come while it waits already.
  const asks = run?.asks ?? 0;
  useEffect(() => {
    if (!id || !waiting) {
      setQuestions([]);
      return;
    }
    let live = true;
    void askHost<RunDetails>("run.get", { run: id })
      .then((details) => live && setQuestions(details.questions))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [id, waiting, asks]);
  return questions;
}

/** Every block a run went through, one under the other. */
export function StepList({
  steps,
  selected,
  onSelect,
}: {
  steps: readonly BlockLog[];
  selected: string;
  onSelect(key: string): void;
}) {
  return steps.map((step) => {
    const { depth, turn } = turnOf(step);
    return (
      <div key={step.key} style={{ paddingInlineStart: `calc(var(--spacing) * ${depth * 4})` }}>
        <ListRow
          leading={<BlockIcon type={step.type} />}
          label={turn ? `${step.name}, ${turn.toLowerCase()}` : step.name}
          selected={selected === step.key}
          onOpen={() => onSelect(step.key)}
          trailing={
            <span className="flex items-center gap-2">
              <Text size="caption" tone="muted" className="tabular-nums">
                {step.status === "skipped" ? "Skipped" : tookText(step.startedAt, step.endedAt)}
              </Text>
              {step.status === "skipped" ? null : <StateMark kind={marks[step.status]} />}
            </span>
          }
        />
      </div>
    );
  });
}

export function StepDetails({ step }: { step: BlockLog }) {
  return (
    <div className="flex min-w-0 flex-col gap-3">
      {step.error ? (
        <Text size="control" tone="danger" wrap className="whitespace-pre-wrap">
          {step.error}
        </Text>
      ) : null}
      <ValueView label="Output" value={step.output} />
      <ValueView label="What it logged" value={step.logs?.join("\n")} />
      <ValueView label="Input" value={step.input} />
    </div>
  );
}

/** The approvals a run waits for. */
export function RunQuestions({ run }: { run: Pick<Run, "id" | "status" | "asks"> | null }) {
  const questions = useQuestions(run);
  if (!run) return null;
  return questions.map((question) => (
    <ApprovalCard key={question.key} run={run.id} question={question} />
  ));
}
