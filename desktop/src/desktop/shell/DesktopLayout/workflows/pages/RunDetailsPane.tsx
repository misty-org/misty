import { useEffect, useState } from "react";
import { MessageCircle, Square, Workflow as WorkflowIcon } from "lucide-react";
import { Badge, Button, EmptyState, IconButton, PaneLoading, Text } from "@misty/ui";
import { errorText } from "@/shared/lib/format";
import {
  atText,
  runState,
  tookText,
  triggerWords,
} from "@/desktop/shell/DesktopLayout/workflows/run_words";
import {
  RunQuestions,
  StepDetails,
  StepList,
} from "@/desktop/shell/DesktopLayout/workflows/RunSteps";
import { ValueView } from "@/desktop/shell/DesktopLayout/workflows/ValueView";
import {
  askHost,
  attempt,
  onWorkflowEvent,
  type RunDetails,
} from "@/desktop/shell/DesktopLayout/workflows/workflow_host";
import { openChat, openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflow_paths";

/** One run: what it was given, every block and what came out. */
export function RunDetailsPane({ id }: { id: string }) {
  const [run, setRun] = useState<RunDetails>();
  const [problem, setProblem] = useState("");
  const [picked, setPicked] = useState("");
  useEffect(() => {
    let live = true;
    const read = () =>
      askHost<RunDetails>("run.get", { run: id })
        .then((got) => live && setRun(got))
        .catch((error: unknown) => live && setProblem(errorText(error)));
    void read();
    const stop = onWorkflowEvent((event) => {
      if (event.kind === "run" && event.run.id === id) void read();
      else if (event.kind === "step" && event.run === id)
        setRun((now) => {
          if (!now) return now;
          const at = now.steps.findIndex(({ key }) => key === event.step.key);
          const steps = at < 0 ? [...now.steps, event.step] : now.steps.with(at, event.step);
          return { ...now, steps };
        });
    });
    return () => {
      live = false;
      stop();
    };
  }, [id]);
  if (!run)
    return problem ? <EmptyState title={problem} /> : <PaneLoading label="Opening the run" />;
  const step = run.steps.find(({ key }) => key === picked);
  return (
    <div className="misty-scrollbar-rounded flex h-full flex-col gap-4 overflow-y-auto p-4">
      <div className="flex items-center gap-2">
        <Text size="body" weight="medium" className="min-w-0 flex-1">
          {run.workflowName}
        </Text>
        <Badge tone={runState(run).tone}>{runState(run).words}</Badge>
        {run.endedAt ? null : (
          <IconButton
            label="Stop"
            onClick={() => void attempt(() => askHost("cancel", { run: run.id }))}
          >
            <Square />
          </IconButton>
        )}
      </div>
      <div className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
        {[
          ["Started", atText(run.startedAt)],
          ["Took", tookText(run.startedAt, run.endedAt)],
          ["Trigger", triggerWords[run.trigger]],
          ["Started by", run.event ?? ""],
          ["Version", run.version ? String(run.version) : "Draft"],
        ].map(([label, value]) =>
          value ? (
            <div key={label} className="contents">
              <Text size="meta" tone="muted">
                {label}
              </Text>
              <Text size="meta">{value}</Text>
            </div>
          ) : null,
        )}
      </div>
      <div className="flex flex-wrap gap-2">
        {run.chats.map((chat, index) => (
          <Button
            key={chat}
            variant="secondary"
            icon={MessageCircle}
            onClick={() => openChat(chat)}
          >
            {run.chats.length > 1 ? `Open chat ${index + 1}` : "Open chat"}
          </Button>
        ))}
        <Button
          variant="secondary"
          icon={WorkflowIcon}
          onClick={() => openPlace({ view: "workflow", id: run.workflowId })}
        >
          Open workflow
        </Button>
      </div>
      {run.error ? (
        <Text size="control" tone="danger" wrap className="whitespace-pre-wrap">
          {run.error}
        </Text>
      ) : null}
      <RunQuestions run={run} />
      <section aria-label="Blocks" className="flex flex-col gap-0.5">
        <Text size="caption" tone="muted" className="pb-1">
          Blocks
        </Text>
        <StepList
          steps={run.steps}
          selected={picked}
          onSelect={(key) => setPicked(key === picked ? "" : key)}
        />
      </section>
      {step ? (
        <StepDetails step={step} />
      ) : (
        <>
          <ValueView label="Output" value={run.output} />
          <ValueView label="Input" value={run.input} />
        </>
      )}
    </div>
  );
}
