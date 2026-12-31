import { useEffect, useState } from "react";
import { ReactFlowProvider } from "@xyflow/react";
import { Workflow as WorkflowIcon } from "lucide-react";
import {
  ErrorState,
  FramedPage,
  PaneLoading,
  SplitHandle,
  SplitPane,
  SplitPanes,
} from "@misty-ui/desktop";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspaceTitlePort";
import { WorkflowPanel } from "./panel/WorkflowPanel";
import { RunBar, RunPanel } from "./RunPanel";
import { WorkflowCanvas } from "./WorkflowCanvas";
import { EditorContext, editorFor, useEditorState } from "./workflowEditor";

/** One workflow: its canvas, its panel and what it did last. */
export function WorkflowEditorPage({ id, tabId }: { id: string; tabId?: string }) {
  const [editor] = useState(() => editorFor(id));
  useEffect(() => editor.open(), [editor]);
  return (
    <EditorContext.Provider value={editor}>
      <Opened tabId={tabId} />
    </EditorContext.Provider>
  );
}

function Opened({ tabId }: { tabId?: string }) {
  const name = useEditorState((state) => state.workflow?.name);
  const problem = useEditorState((state) => state.problem);
  const run = useEditorState((state) => state.run?.id);
  const waiting = useEditorState((state) => state.run?.status === "waiting");
  const [logs, setLogs] = useState(false);
  useWorkspaceViewTitleSafe(tabId, name ?? "Workflow");
  // A run someone started or that asks them something shows itself.
  useEffect(() => {
    if (run) setLogs(true);
  }, [run, waiting]);
  if (name === undefined)
    return problem ? (
      <ErrorState icon={WorkflowIcon} title="This workflow couldn’t open" line={problem} explain />
    ) : (
      <PaneLoading label="Opening the workflow" />
    );
  const canvas = (
    <ReactFlowProvider>
      <WorkflowCanvas />
    </ReactFlowProvider>
  );
  return (
    <FramedPage
      autoSaveId="misty.workflow"
      end={{
        id: "panel",
        label: "Workflow panel",
        width: 340,
        minWidth: 300,
        maxWidth: 560,
        content: <WorkflowPanel />,
      }}
    >
      <div className="flex h-full min-h-0 flex-col">
        <SplitPanes direction="vertical" className="min-h-0 flex-1">
          <SplitPane id="canvas" order={1} minSize={25} className="flex min-h-0 flex-col">
            {canvas}
          </SplitPane>
          {logs ? (
            <>
              <SplitHandle direction="vertical" label="Resize the logs" seam />
              <SplitPane
                id="logs"
                order={2}
                defaultSize={32}
                minSize={15}
                className="flex min-h-0 flex-col border-t"
              >
                <RunBar open onOpen={setLogs} />
                <div className="min-h-0 flex-1 border-t">
                  <RunPanel />
                </div>
              </SplitPane>
            </>
          ) : null}
        </SplitPanes>
        {logs ? null : (
          <div className="border-t">
            <RunBar open={false} onOpen={setLogs} />
          </div>
        )}
      </div>
    </FramedPage>
  );
}
