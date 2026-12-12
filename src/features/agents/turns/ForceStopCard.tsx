import { useState } from "react";
import { Button, QuestionPanel, Text } from "@misty/ui";
import { forceStop, useStopUnresponsive } from "./unresponsive_stops";

export function ForceStopCard(props: { runId?: string; stopped: boolean; engineName: string }) {
  const waiting = useStopUnresponsive(props.runId, props.stopped);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  if (!props.runId || !waiting) return null;
  const runId = props.runId;
  const press = async () => {
    setBusy(true);
    setError("");
    try {
      await forceStop(runId);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      setBusy(false);
    }
  };
  return (
    <div className="my-3">
      <QuestionPanel
        label="Force stop"
        title={
          <Text wrap size="control" tone="bright" weight="medium">
            {`${props.engineName || "The engine"} hasn't stopped`}
          </Text>
        }
        error={error}
        actions={
          <Button variant="primary" disabled={busy} onClick={() => void press()}>
            Force stop
          </Button>
        }
      >
        <Text wrap size="meta" tone="muted">
          It didn't answer the request to stop. Force stop ends its process.
        </Text>
      </QuestionPanel>
    </div>
  );
}
