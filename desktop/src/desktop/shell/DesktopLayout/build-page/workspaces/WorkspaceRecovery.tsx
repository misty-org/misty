import type { ReactNode } from "react";
import { Button, NavRow, NavRowLabel, Text } from "@misty-ui/desktop";

/** What went wrong with the workspace's folder and terminals, each with its way back. */
export function WorkspaceRecovery({
  preview,
  folderError,
  onRetryFolder,
  unsavedElsewhere,
  onDiscardUnsaved,
  terminalsError,
  onRetryTerminals,
}: {
  preview: ReactNode;
  folderError?: string;
  onRetryFolder(): void;
  /** Unsaved edits belong to a folder this workspace no longer reaches. */
  unsavedElsewhere: boolean;
  onDiscardUnsaved(): void;
  terminalsError: boolean;
  onRetryTerminals(): void;
}) {
  return (
    <div className="flex w-full flex-col gap-2" aria-label="Workspace terminals">
      {preview}
      {folderError && (
        <NavRow onClick={onRetryFolder}>
          <NavRowLabel>
            {/agents host|host is gone|host didn(?:'|’)t answer/i.test(folderError)
              ? "Agents host unavailable. Retry"
              : "Folder unavailable. Retry"}
          </NavRowLabel>
        </NavRow>
      )}
      {unsavedElsewhere && (
        <div className="flex items-center justify-between gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] px-3 py-2">
          <Text tone="muted" size="meta">
            Reconnect the original folder to continue editing your unsaved files.
          </Text>
          <Button variant="quiet" onClick={onDiscardUnsaved}>
            Discard unsaved file edits
          </Button>
        </div>
      )}
      {terminalsError && (
        <NavRow onClick={onRetryTerminals}>
          <NavRowLabel>Retry loading terminals</NavRowLabel>
        </NavRow>
      )}
    </div>
  );
}
