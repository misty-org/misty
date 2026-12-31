import { useEffect, useMemo, useState } from "react";
import { Button, Text, Textarea } from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import {
  useEditor,
  useEditorState,
  useWorkflow,
} from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";
import { asWorkflow } from "@/desktop/shell/DesktopLayout/workflows/workflowGraph";
import { withKept, workflowText } from "@/desktop/shell/DesktopLayout/workflows/workflowFiles";

/** The workflow as text. What is changed here is changed on the canvas once it reads. */
export function CodeTab() {
  const editor = useEditor();
  const workflow = useWorkflow();
  const forms = useEditorState((state) => state.forms);
  const now = useMemo(() => workflowText(workflow, forms), [workflow, forms]);
  const [text, setText] = useState(now);
  const [problem, setProblem] = useState("");
  const [editing, setEditing] = useState(false);
  useEffect(() => {
    if (!editing) setText(now);
  }, [now, editing]);
  const use = () => {
    try {
      const made = asWorkflow(JSON.parse(text), workflow);
      editor.change((before) => withKept({ ...made, name: before.name }, before, forms));
      setProblem("");
      setEditing(false);
    } catch (error) {
      setProblem(errorText(error));
    }
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 p-3">
      <Textarea
        variant="code"
        aria-label="The workflow as JSON"
        className="min-h-0 flex-1 resize-none"
        spellCheck={false}
        disabled={workflow.locked}
        value={text}
        onChange={(event) => {
          setText(event.target.value);
          setEditing(true);
        }}
      />
      {problem ? (
        <Text size="meta" tone="danger" wrap>
          {problem}
        </Text>
      ) : null}
      {editing ? (
        <div className="flex justify-end gap-2">
          <Button
            variant="secondary"
            onClick={() => {
              setProblem("");
              setEditing(false);
            }}
          >
            Undo
          </Button>
          <Button variant="primary" onClick={use}>
            Apply
          </Button>
        </div>
      ) : null}
    </div>
  );
}
