import { Button, OverflowFadeText, Text } from "@misty/ui";
import { clearWorkflowCheckpoints, useWorkflowCheckpoints } from "./workflow_checkpoints";

export function WorkflowCheckpointsStrip({
  scope,
  runId,
}: {
  scope: string;
  runId?: string;
}) {
  const checkpoints = useWorkflowCheckpoints(scope, runId);
  if (!runId || checkpoints.length === 0) return null;

  return (
    <div className="flex flex-col gap-1.5 rounded-md border border-edge bg-surface-subtle/40 px-3 py-2">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" weight="medium">
          {`Workflow checkpoints (${checkpoints.length})`}
        </Text>
        <Button
          type="button"
          size="sm"
          variant="quiet"
          onClick={() => clearWorkflowCheckpoints(scope, runId)}
        >
          Clear
        </Button>
      </div>
      {checkpoints.map((cp) => (
        <div key={`${cp.runId}:${cp.stepId}`} className="flex items-center justify-between gap-2">
          <Text size="meta" tone="muted">
            {cp.stepId}
          </Text>
          <OverflowFadeText className="text-caption">{cp.outputPreview}</OverflowFadeText>
        </div>
      ))}
    </div>
  );
}
