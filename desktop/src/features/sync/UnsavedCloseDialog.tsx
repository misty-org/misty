import { useRef } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  PaneLoading,
  Surface,
  Text,
  cn,
} from "@misty-ui/desktop";
import {
  syncKindLabel,
  syncStateLabel,
  type SyncItemRecord,
  type SyncItemState,
} from "./syncStatusStore";
import { useUnsavedCloseGuard } from "./useUnsavedCloseGuard";

const dotColorClass: Record<SyncItemState, string> = {
  synced: "bg-state-done",
  syncing:
    "bg-state-working animate-[misty-breathe_1.6s_ease-in-out_infinite] motion-reduce:animate-none",
  offline_waiting: "bg-state-waiting",
  error: "bg-state-failed",
};

export interface UnsavedCloseDialogProps {
  open: boolean;
  items: readonly SyncItemRecord[];
  syncing: boolean;
  error?: string;
  networkOnline?: boolean;
  onCancel: () => void;
  onCloseAnyway: () => void;
  onSyncAndClose: () => void;
}

export function UnsavedCloseDialog({
  open,
  items,
  syncing,
  error,
  networkOnline = true,
  onCancel,
  onCloseAnyway,
  onSyncAndClose,
}: UnsavedCloseDialogProps) {
  const cancelRef = useRef<HTMLButtonElement | null>(null);

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next && !syncing) onCancel();
      }}
    >
      <DialogContent
        size="md"
        hideClose={syncing}
        data-testid="unsaved-close-dialog"
        onOpenAutoFocus={(event) => {
          // Never open focused on the destructive "Close anyway" control.
          const safe = cancelRef.current;
          if (!safe) return;
          event.preventDefault();
          safe.focus();
        }}
      >
        <DialogHeader>
          <DialogTitle>You have unsynced work</DialogTitle>
          <DialogDescription>
            These chats and documents have changes that have not finished syncing to Misty yet.
            Closing now may leave recent updates only on this device.
          </DialogDescription>
        </DialogHeader>

        <DialogBody>
          <div
            className="flex max-h-60 flex-col gap-1.5 overflow-y-auto"
            data-testid="unsaved-close-list"
          >
            {items.map((item) => {
              const state: SyncItemState =
                item.state === "syncing" && !networkOnline ? "offline_waiting" : item.state;
              const detail =
                item.errorMessage ||
                (item.pendingCount > 0
                  ? `${syncStateLabel(state)} (${item.pendingCount} pending)`
                  : syncStateLabel(state));
              return (
                <Surface
                  key={item.id}
                  tone="faint"
                  edge="hairline"
                  radius="md"
                  className="flex items-start gap-2.5 px-3 py-2"
                >
                  <span
                    aria-hidden="true"
                    className={cn("mt-1.5 size-2 shrink-0 rounded-full", dotColorClass[state])}
                  />
                  <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <div className="flex items-center justify-between gap-2">
                      <Text size="meta" weight="medium" tone="default" className="min-w-0 flex-1">
                        {item.title}
                      </Text>
                      <Text size="caption" tone="muted" className="shrink-0">
                        {syncKindLabel(item.kind)}
                      </Text>
                    </div>
                    <Text
                      size="caption"
                      tone={
                        state === "error"
                          ? "danger"
                          : state === "offline_waiting"
                            ? "waiting"
                            : "muted"
                      }
                      wrap
                    >
                      {detail}
                    </Text>
                  </div>
                </Surface>
              );
            })}
          </div>

          {syncing ? (
            <div className="mt-3">
              <PaneLoading row label="Syncing changes before closing" />
            </div>
          ) : null}

          {error ? (
            <Surface
              tone="card"
              edge="hairline"
              radius="md"
              role="alert"
              className="mt-3 px-3 py-2"
            >
              <Text size="meta" tone="danger" wrap>
                {error}
              </Text>
            </Surface>
          ) : null}
        </DialogBody>

        <DialogFooter
          start={
            <Button
              variant="danger"
              disabled={syncing}
              onClick={onCloseAnyway}
              data-testid="unsaved-close-anyway"
            >
              Close anyway
            </Button>
          }
        >
          <Button
            ref={cancelRef}
            variant="secondary"
            disabled={syncing}
            onClick={onCancel}
            data-testid="unsaved-close-cancel"
          >
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={syncing}
            onClick={onSyncAndClose}
            data-testid="unsaved-close-sync"
          >
            Sync now & close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * Self-contained close guard ready to mount once inside `DesktopShellOverlays`.
 */
export function UnsavedCloseGuard() {
  const guard = useUnsavedCloseGuard();
  return (
    <UnsavedCloseDialog
      open={guard.open}
      items={guard.unsyncedItems}
      syncing={guard.syncing}
      error={guard.error}
      networkOnline={guard.networkOnline}
      onCancel={guard.cancel}
      onCloseAnyway={() => void guard.closeAnyway()}
      onSyncAndClose={() => void guard.syncAndClose()}
    />
  );
}
