import { Plus, X } from "lucide-react";
import { BaseEdge, EdgeLabelRenderer, getSmoothStepPath, type EdgeProps } from "@xyflow/react";
import { IconButton, Surface } from "@misty-ui/desktop";
import { useEditor, useEditorState } from "./workflowEditor";

/** A line between blocks. It takes the color of what went along it in the run that is shown. */
export function WorkflowEdge(props: EdgeProps) {
  const editor = useEditor();
  const failed = props.sourceHandleId === "error";
  const look = useEditorState(({ steps, workflow }) => {
    const from = steps.findLast((step) => step.blockId === props.source);
    const to = steps.findLast((step) => step.blockId === props.target);
    const gone = from?.status === (failed ? "failed" : "done") || props.sourceHandleId === "inside";
    return `${from && to && to.status !== "skipped" && gone ? to.status : ""}|${workflow?.locked ? "locked" : ""}`;
  });
  const [went, locked] = look.split("|");
  const [path, x, y] = getSmoothStepPath({ ...props, borderRadius: 12 });
  const stroke = props.selected
    ? "var(--misty-theme-text-bright)"
    : went === "running"
      ? "var(--tone-working)"
      : went
        ? "var(--tone-done)"
        : failed
          ? "var(--tone-failed)"
          : "var(--color-charcoal-border-strong)";
  return (
    <>
      <BaseEdge
        id={props.id}
        path={path}
        style={{ stroke, strokeWidth: 1.5 }}
        interactionWidth={20}
      />
      {props.selected && !locked ? (
        <EdgeLabelRenderer>
          <div
            className="nodrag nopan pointer-events-auto absolute flex size-0 items-center justify-center"
            style={{ transform: `translate(${x}px, ${y}px)` }}
          >
            <Surface tone="card" edge="hairline" radius="md" className="flex shrink-0">
              <IconButton
                label="Add a block here"
                onClick={() => editor.startAdding({ edge: props.id })}
              >
                <Plus />
              </IconButton>
              <IconButton
                label="Remove"
                onClick={() =>
                  editor.change((workflow) => ({
                    ...workflow,
                    edges: workflow.edges.filter((edge) => edge.id !== props.id),
                  }))
                }
              >
                <X />
              </IconButton>
            </Surface>
          </div>
        </EdgeLabelRenderer>
      ) : null}
    </>
  );
}
