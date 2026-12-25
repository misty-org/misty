import { useId, useState } from "react";
import { Text, ToolBody, ToolList, ToolRow } from "@misty/ui";
import { plainLine } from "@misty/work/progress/step_view";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { Fold } from "@/features/agents/progress/WorkGroup";

/** What an agent thought, on its own while its turn has no steps. */
export function EngineThinking(props: { text: string; answering: boolean }) {
  if (!props.text.trim()) return null;
  return (
    <ToolList label="Thinking" plain>
      <ThinkingStep {...props} />
    </ToolList>
  );
}

/** What an agent thought, as one quiet line that opens to all of it. */
export function ThinkingStep({ text, answering }: { text: string; answering: boolean }) {
  const [open, setOpen] = useState(false);
  const bodyId = useId();
  const trimmed = text.trim();
  if (!trimmed) return null;
  const name = answering ? "Thought" : "Thinking";
  return (
    <li>
      <ToolRow
        kind="thought"
        name={name}
        said={open ? undefined : plainLine(trimmed)}
        state={answering ? "done" : "running"}
        open={open}
        onToggle={() => setOpen(!open)}
        controls={bodyId}
      />
      <Fold id={bodyId} open={open} onReveal={() => setOpen(true)}>
        <ToolBody>
          <Text bare as="div" tone="muted" className="max-h-80 overflow-y-auto">
            <MistyMarkdown size="meta">{trimmed}</MistyMarkdown>
          </Text>
        </ToolBody>
      </Fold>
    </li>
  );
}
