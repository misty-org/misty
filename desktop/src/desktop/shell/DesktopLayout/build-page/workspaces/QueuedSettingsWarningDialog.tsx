import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  PropertyList,
  Text,
} from "@misty-ui/desktop";
import type { PendingSettingsWarning } from "./workspaceStructuredSessionStore";

export interface QueuedSettingsWarningDialogProps {
  warning: PendingSettingsWarning | null;
}

/**
 * Warns when a queued or steered prompt uses different agent, model, reasoning effort, or
 * permission mode settings than the currently running turn.
 */
export function QueuedSettingsWarningDialog({ warning }: QueuedSettingsWarningDialogProps) {
  const [busy, setBusy] = useState(false);

  if (!warning) return null;

  const isSteer = warning.intent === "steer";

  async function handleEndTurnAndSend() {
    if (!warning || busy) return;
    setBusy(true);
    try {
      await warning.onEndTurnAndSend();
    } finally {
      setBusy(false);
    }
  }

  function handleKeepQueued() {
    if (!warning || busy) return;
    warning.onKeepQueued();
  }

  function handleCancel() {
    if (!warning || busy) return;
    warning.onCancel();
  }

  return (
    <Dialog
      open={Boolean(warning)}
      onOpenChange={(open) => {
        if (!open && !busy) handleCancel();
      }}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>End turn to send with new settings?</DialogTitle>
          <DialogDescription>
            {isSteer
              ? "The running turn can’t switch to these settings. End it now to send with the new settings, or keep this message queued for the next turn."
              : "Settings changed while this turn is running. Keep this message queued to apply them on the next turn, or end the current turn and send now."}
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <PropertyList
            layout="grouped"
            label="Changed settings"
            items={warning.changes.map((change) => ({
              id: change.field,
              label: change.label,
              value: `${change.from} → ${change.to}`,
            }))}
          />
          {warning.prompt ? (
            <Text size="meta" tone="muted" lines={2}>
              {warning.prompt}
            </Text>
          ) : null}
        </DialogBody>
        <DialogFooter
          start={
            <Button variant="secondary" disabled={busy} onClick={handleKeepQueued}>
              Keep queued
            </Button>
          }
        >
          <Button variant="secondary" disabled={busy} onClick={handleCancel}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void handleEndTurnAndSend()}>
            End turn & send
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
