import { useCallback, useEffect, useState } from "react";
import { useStore } from "zustand";
import { MessageCircle, Square, Waypoints, Workflow as WorkflowIcon } from "lucide-react";
import {
  Badge,
  Button,
  CopyButton,
  EmptyState,
  IconButton,
  PaneLoading,
  SearchField,
  Text,
} from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import {
  atText,
  runState,
  tookText,
  triggerWords,
} from "@/desktop/shell/DesktopLayout/workflows/runWords";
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
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import type { Editor } from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";
import { openChat, openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";

/** Picks the step of the block that is selected on the canvas beside it. */
function FollowCanvas({ canvas, onPick }: { canvas: Editor; onPick(block: string): void }) {
  const block = useStore(canvas.store, (state) => state.selected.at(-1) ?? "");
  useEffect(() => {
    if (block) onPick(block);
  }, [block, onPick]);
  return null;
}

/** One run: what it was given, every block and what came out. */
export function RunDetailsPane({
  id,
  canvas,
  onCanvas,
}: {
  id: string;
  /** The workflow as it ran, while it is shown beside this. */
  canvas?: Editor | null;
  onCanvas(run: RunDetails): void;
}) {
  const [run, setRun] = useState<RunDetails>();
  const [problem, setProblem] = useState("");
  const [picked, setPicked] = useState("");
  const [search, setSearch] = useState("");
  const pickBlock = useCallback(
    (block: string) => {
      const step = run?.steps.findLast((each) => each.blockId === block);
      if (step) setPicked(step.key);
    },
    [run],
  );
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
  const word = search.trim().toLowerCase();
  const steps = word
    ? run.steps.filter(({ name, error }) => `${name} ${error ?? ""}`.toLowerCase().includes(word))
    : run.steps;
  return (
    <div className="misty-scrollbar-rounded flex h-full flex-col gap-4 overflow-y-auto p-4">
      {canvas ? <FollowCanvas canvas={canvas} onPick={pickBlock} /> : null}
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
        {run.snapshot && !canvas ? (
          <Button variant="secondary" icon={Waypoints} onClick={() => onCanvas(run)}>
            Show how it ran
          </Button>
        ) : null}
      </div>
      {run.error ? (
        <div className="flex items-start gap-2">
          <Text size="control" tone="danger" wrap className="flex-1 whitespace-pre-wrap">
            {run.error}
          </Text>
          <CopyButton value={run.error} label="Copy the error" />
        </div>
      ) : null}
      <RunQuestions run={run} />
      <section aria-label="Blocks" className="flex flex-col gap-0.5">
        <Text size="caption" tone="muted" className="pb-1">
          Blocks
        </Text>
        {run.steps.length > 8 ? (
          <SearchField
            wide
            aria-label="Search the blocks"
            placeholder="Search the blocks"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        ) : null}
        <StepList
          steps={steps}
          selected={picked}
          onSelect={(key) => {
            setPicked(key === picked ? "" : key);
            const block = run.steps.find((each) => each.key === key)?.blockId;
            if (canvas && block) canvas.select([block]);
          }}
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
