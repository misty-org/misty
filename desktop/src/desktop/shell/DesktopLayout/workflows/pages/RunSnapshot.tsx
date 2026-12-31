import { ReactFlowProvider } from "@xyflow/react";
import { ArrowLeft, RotateCcw } from "lucide-react";
import { Button, FramedBar, FramedPage, IconButton, Text } from "@misty-ui/desktop";
import { atText } from "@/desktop/shell/DesktopLayout/workflows/runWords";
import { WorkflowCanvas } from "@/desktop/shell/DesktopLayout/workflows/WorkflowCanvas";
import {
  EditorContext,
  useEditorState,
  useWorkflow,
  type Editor,
} from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";

function Bar({ onBack, onRestore }: { onBack(): void; onRestore?(): void }) {
  const { name } = useWorkflow();
  const startedAt = useEditorState((state) => state.run!.startedAt);
  return (
    <FramedBar
      aria-label="The workflow as it ran"
      start={
        <>
          <IconButton label="Back to the logs" onClick={onBack}>
            <ArrowLeft />
          </IconButton>
          <Text size="control" weight="medium">
            {name}
          </Text>
          <Text size="meta" tone="muted">
            As it was {atText(startedAt)}
          </Text>
        </>
      }
    >
      {onRestore ? (
        <Button variant="secondary" icon={RotateCcw} onClick={onRestore}>
          Use as the draft
        </Button>
      ) : null}
    </FramedBar>
  );
}

/** The workflow of an earlier run on its canvas, with what each block did in it. */
export default function RunSnapshot({
  editor,
  onBack,
  onRestore,
}: {
  editor: Editor;
  onBack(): void;
  /** Not there when the workflow can't be changed. */
  onRestore?(): void;
}) {
  return (
    <EditorContext.Provider value={editor}>
      <FramedPage header={<Bar onBack={onBack} onRestore={onRestore} />}>
        <div className="flex h-full min-h-0 flex-col">
          <ReactFlowProvider>
            <WorkflowCanvas />
          </ReactFlowProvider>
        </div>
      </FramedPage>
    </EditorContext.Provider>
  );
}
