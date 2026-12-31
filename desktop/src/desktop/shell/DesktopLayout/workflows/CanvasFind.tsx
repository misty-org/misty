import { useEffect, useMemo, useRef, useState } from "react";
import { FindBar } from "@misty-ui/desktop";
import { useEditor, useEditorState, useWorkflow } from "./workflowEditor";
import { findWord, replaceWord } from "./workflowFind";

/** Finds words in the names and fields of blocks, and puts others in their place. */
export function CanvasFind({ onShow, onClose }: { onShow(block: string): void; onClose(): void }) {
  const editor = useEditor();
  const workflow = useWorkflow();
  const forms = useEditorState((state) => state.forms);
  const [word, setWord] = useState("");
  const [other, setOther] = useState("");
  const [exact, setExact] = useState(false);
  const [replacing, setReplacing] = useState(false);
  const [at, setAt] = useState(0);
  const field = useRef<HTMLInputElement>(null);
  const found = useMemo(
    () => findWord(workflow, forms, word, exact),
    [workflow, forms, word, exact],
  );
  const current = found.length ? Math.min(at, found.length - 1) : 0;
  const block = found[current]?.block;

  useEffect(() => field.current?.focus(), []);
  // The block it stands in is selected, so its fields show in the panel.
  const show = useRef(onShow);
  show.current = onShow;
  useEffect(() => {
    if (!block) return;
    editor.select([block], "editor");
    show.current(block);
  }, [block, editor]);

  const step = (by: number) => found.length && setAt((current + by + found.length) % found.length);
  const replace = (places: typeof found) =>
    editor.change((now) => replaceWord(now, places, word, other, exact));
  return (
    <FindBar
      floating
      label="Find in the workflow"
      find={{
        value: word,
        inputRef: field,
        onChange: (next) => {
          setWord(next);
          setAt(0);
        },
      }}
      caseSensitive={exact}
      onCaseSensitive={() => setExact(!exact)}
      count={`${found.length ? current + 1 : 0}/${found.length}`}
      empty={Boolean(word) && !found.length}
      canStep={found.length > 1}
      onPrevious={() => step(-1)}
      onNext={() => step(1)}
      onClose={onClose}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === "Escape") onClose();
        else if (event.key === "Enter" && event.target === field.current)
          step(event.shiftKey ? -1 : 1);
      }}
      replace={
        workflow.locked
          ? undefined
          : {
              open: replacing,
              onToggle: () => setReplacing(!replacing),
              value: other,
              onChange: setOther,
              canReplace: found.length > 0,
              onReplace: () => replace(found.slice(current, current + 1)),
              onReplaceAll: () => replace(found),
            }
      }
    />
  );
}
