import { useState } from "react";
import { ChevronDown, ChevronUp, Eraser, ScrollText, Square } from "lucide-react";
import { Badge, FramedBar, IconButton, Pressable, SearchField, Text } from "@misty-ui/desktop";
import { runState, tookText } from "./runWords";
import { RunQuestions, StepDetails, StepList } from "./RunSteps";
import { ValueView } from "./ValueView";
import { useEditor, useEditorState } from "./workflowEditor";
import { openPlace } from "./workflowPaths";

/** The bar under the canvas with the newest run, and its blocks when it is open. */
export function RunBar({ open, onOpen }: { open: boolean; onOpen(open: boolean): void }) {
  const editor = useEditor();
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
              <Badge tone={runState(run).tone}>{runState(run).words}</Badge>
              <Text size="meta" tone="muted">
                {run.error ?? tookText(run.startedAt, run.endedAt)}
              </Text>
            </>
          ) : null}
        </Pressable>
      }
    >
      {going ? (
        <IconButton label="Stop" shortcut="⌘↩" onClick={() => void editor.cancelRun()}>
          <Square />
        </IconButton>
      ) : run ? (
        <IconButton label="Clear" onClick={editor.clearRun}>
          <Eraser />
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
  const editor = useEditor();
  const run = useEditorState((state) => state.run);
  const steps = useEditorState((state) => state.steps);
  const [picked, setPicked] = useState("");
  const [search, setSearch] = useState("");
  const word = search.trim().toLowerCase();
  const shown = word ? steps.filter(({ name }) => name.toLowerCase().includes(word)) : steps;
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
        {steps.length > 8 ? (
          <SearchField
            wide
            aria-label="Search the blocks"
            placeholder="Search the blocks"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        ) : null}
        <StepList
          steps={shown}
          selected={step?.key ?? ""}
          onSelect={(key) => {
            setPicked(key);
            const block = steps.find((each) => each.key === key)?.blockId;
            if (block) editor.select([block]);
          }}
        />
      </div>
      <div className="misty-scrollbar-rounded flex min-w-0 flex-1 flex-col gap-3 overflow-y-auto p-3">
        <RunQuestions run={run} />
        {step ? <StepDetails step={step} /> : <ValueView label="Why it failed" value={run.error} />}
      </div>
    </div>
  );
}
