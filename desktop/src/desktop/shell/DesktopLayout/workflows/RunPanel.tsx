import { useState } from "react";
import { ChevronDown, ChevronUp, ScrollText, Square } from "lucide-react";
import { Badge, FramedBar, IconButton, Pressable, Text } from "@misty/ui";
import { statusTones, statusWords, tookText } from "./run_words";
import { RunQuestions, StepDetails, StepList } from "./RunSteps";
import { ValueView } from "./ValueView";
import { useEditorState } from "./workflow_editor";
import { askHost, attempt } from "./workflow_host";
import { openPlace } from "./workflow_paths";

/** The bar under the canvas with the newest run, and its blocks when it is open. */
export function RunBar({ open, onOpen }: { open: boolean; onOpen(open: boolean): void }) {
  const run = useEditorState((state) => state.run);
  const id = useEditorState((state) => state.id);
  const going = run && !run.endedAt;
  return (
    <FramedBar
      size="tools"
      aria-label="Logs"
      start={
        <Pressable
          wash="text"
          aria-expanded={open}
          className="flex h-full min-w-0 flex-1 items-center gap-2"
          onClick={() => onOpen(!open)}
        >
          <Text size="control">Logs</Text>
          {run ? (
            <>
              <Badge tone={statusTones[run.status]}>{statusWords[run.status]}</Badge>
              <Text size="meta" tone="muted">
                {run.error ?? tookText(run.startedAt, run.endedAt)}
              </Text>
            </>
          ) : null}
        </Pressable>
      }
    >
      {going ? (
        <IconButton
          label="Stop"
          onClick={() => void attempt(() => askHost("cancel", { run: run.id }))}
        >
          <Square />
        </IconButton>
      ) : null}
      <IconButton
        label="Every run"
        onClick={() => openPlace({ view: "logs", id: `workflow:${id}` })}
      >
        <ScrollText />
      </IconButton>
      <IconButton label={open ? "Hide" : "Show"} onClick={() => onOpen(!open)}>
        {open ? <ChevronDown /> : <ChevronUp />}
      </IconButton>
    </FramedBar>
  );
}

export function RunPanel() {
  const run = useEditorState((state) => state.run);
  const steps = useEditorState((state) => state.steps);
  const [picked, setPicked] = useState("");
  const step =
    steps.find((each) => each.key === picked) ??
    steps.find((each) => each.status === "failed") ??
    steps.at(-1);
  if (!run)
    return (
      <Text size="meta" tone="muted" className="p-4">
        Run the workflow to see what each block does.
      </Text>
    );
  return (
    <div className="flex h-full min-h-0">
      <div className="misty-scrollbar-rounded flex w-72 shrink-0 flex-col overflow-y-auto border-r p-1.5">
        <StepList steps={steps} selected={step?.key ?? ""} onSelect={setPicked} />
      </div>
      <div className="misty-scrollbar-rounded flex min-w-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
        <RunQuestions run={run} />
        {step ? <StepDetails step={step} /> : <ValueView label="Why it failed" value={run.error} />}
      </div>
    </div>
  );
}
