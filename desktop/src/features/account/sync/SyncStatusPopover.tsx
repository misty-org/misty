import { useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  Button,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverText,
  PopoverTrigger,
  Pressable,
  Surface,
  Text,
  cn,
} from "@misty-ui/desktop";
import {
  SYNC_STATE_SEVERITY,
  formatSyncTimestamp,
  retrySyncItem,
  syncAllNow,
  syncKindLabel,
  syncStateLabel,
  useSyncStatusStore,
  useSyncSummary,
  type SyncItemRecord,
  type SyncItemState,
} from "./syncStatusStore";

const dotColorClass: Record<SyncItemState, string> = {
  synced: "bg-state-done",
  syncing:
    "bg-state-working animate-[misty-breathe_1.6s_ease-in-out_infinite] motion-reduce:animate-none",
  offline_waiting: "bg-state-waiting",
  error: "bg-state-failed",
};

const MAX_SHOWN_ITEMS = 12;

function summaryTriggerText(
  state: SyncItemState,
  errorCount: number,
  pendingCount: number,
): string {
  if (state === "error") {
    return errorCount === 1 ? "1 sync error" : `${errorCount} sync errors`;
  }
  if (state === "offline_waiting") {
    return pendingCount > 0 ? `Offline, ${pendingCount} waiting` : "Offline";
  }
  if (state === "syncing") {
    return pendingCount > 0 ? `Syncing ${pendingCount}` : "Syncing";
  }
  return "Synced";
}

function summaryDescription(
  state: SyncItemState,
  networkOnline: boolean,
  pendingCount: number,
  lastSyncedAt: number | undefined,
): string {
  if (state === "error") {
    return "Some chats or documents could not sync. Retry below to upload your latest changes.";
  }
  if (state === "offline_waiting" || !networkOnline) {
    return pendingCount > 0
      ? "This computer is offline. Unsynced changes stay safe here and will upload when reconnected."
      : "This computer is offline. Existing synced work remains readable here.";
  }
  if (state === "syncing") {
    return "Uploading recent turns and document changes to Misty.";
  }
  return lastSyncedAt
    ? `All tracked chats and documents are up to date. ${formatSyncTimestamp(lastSyncedAt)}.`
    : "All tracked chats and documents are synced across your devices.";
}

export function SyncStatusPanelContent({ close = true }: { close?: boolean }) {
  const summary = useSyncSummary();
  const itemsMap = useSyncStatusStore((s) => s.items);
  const networkOnline = useSyncStatusStore((s) => s.networkOnline);
  const syncingAll = useSyncStatusStore((s) => s.syncingAll);
  const [retryingId, setRetryingId] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string>("");

  const effectiveState: SyncItemState =
    !networkOnline && summary.unsyncedCount > 0 && summary.state !== "error"
      ? "offline_waiting"
      : summary.state;

  const sortedItems = useMemo<SyncItemRecord[]>(() => {
    return Object.values(itemsMap)
      .sort((a, b) => {
        const diff = SYNC_STATE_SEVERITY[b.state] - SYNC_STATE_SEVERITY[a.state];
        if (diff !== 0) return diff;
        return b.updatedAt - a.updatedAt;
      })
      .slice(0, MAX_SHOWN_ITEMS);
  }, [itemsMap]);

  const headerDetail =
    summary.unsyncedCount > 0
      ? `${summary.pendingCount} pending`
      : summary.totalItems > 0
        ? "All synced"
        : undefined;

  const handleSyncNow = async () => {
    setActionError("");
    const result = await syncAllNow();
    if (!result.ok && result.error) setActionError(result.error);
  };

  const handleRetryOne = async (id: string) => {
    setActionError("");
    setRetryingId(id);
    try {
      const result = await retrySyncItem(id);
      if (!result.ok && result.error) setActionError(result.error);
    } finally {
      setRetryingId(null);
    }
  };

  return (
    <>
      <PopoverHeader title="Sync status" detail={headerDetail} close={close} />
      <PopoverText>
        {summaryDescription(
          effectiveState,
          networkOnline,
          summary.pendingCount,
          summary.lastSyncedAt,
        )}
      </PopoverText>
      {actionError ? (
        <div className="mt-1.5">
          <Text size="caption" tone="danger" wrap>
            {actionError}
          </Text>
        </div>
      ) : null}
      {sortedItems.length > 0 ? (
        <PopoverBody aria-label="Tracked items">
          <div className="flex max-h-56 flex-col gap-1 overflow-y-auto">
            {sortedItems.map((item) => {
              const itemState: SyncItemState =
                item.state === "syncing" && !networkOnline ? "offline_waiting" : item.state;
              return (
                <Surface
                  key={item.id}
                  tone="faint"
                  radius="md"
                  className="flex items-center justify-between gap-2 px-2 py-1.5"
                  data-sync-popover-item={item.id}
                >
                  <div className="flex min-w-0 flex-1 items-start gap-2">
                    <span
                      aria-hidden="true"
                      className={cn(
                        "mt-1.5 size-1.5 shrink-0 rounded-full",
                        dotColorClass[itemState],
                      )}
                    />
                    <div className="flex min-w-0 flex-1 flex-col">
                      <Text size="meta" tone="default">
                        {item.title}
                      </Text>
                      <Text
                        size="caption"
                        tone={
                          itemState === "error"
                            ? "danger"
                            : itemState === "offline_waiting"
                              ? "waiting"
                              : "muted"
                        }
                        wrap
                      >
                        {item.errorMessage
                          ? `${syncKindLabel(item.kind)}, ${item.errorMessage}`
                          : item.pendingCount > 0
                            ? `${syncKindLabel(item.kind)}, ${syncStateLabel(itemState)} (${item.pendingCount})`
                            : `${syncKindLabel(item.kind)}, ${formatSyncTimestamp(item.lastSyncedAt)}`}
                      </Text>
                    </div>
                  </div>
                  {itemState === "error" ? (
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={syncingAll || retryingId === item.id || !networkOnline}
                      onClick={() => void handleRetryOne(item.id)}
                    >
                      Retry
                    </Button>
                  ) : null}
                </Surface>
              );
            })}
          </div>
        </PopoverBody>
      ) : null}
      <PopoverActions>
        <Button
          size="sm"
          variant="primary"
          icon={RefreshCw}
          disabled={syncingAll || !networkOnline}
          onClick={() => void handleSyncNow()}
        >
          Sync now
        </Button>
      </PopoverActions>
    </>
  );
}

/**
 * Compact worst-problem-first sync status indicator for the desktop bottom bar.
 * Displays error > offline_waiting > syncing > synced with a rich per-item detail popover.
 */
export function SyncStatusPopover({ hideWhenEmpty = false }: { hideWhenEmpty?: boolean }) {
  const summary = useSyncSummary();
  const networkOnline = useSyncStatusStore((s) => s.networkOnline);
  const [open, setOpen] = useState(false);

  const effectiveState: SyncItemState =
    !networkOnline && summary.unsyncedCount > 0 && summary.state !== "error"
      ? "offline_waiting"
      : summary.state;

  if (hideWhenEmpty && summary.totalItems === 0 && networkOnline) {
    return null;
  }

  const triggerText = summaryTriggerText(effectiveState, summary.errorCount, summary.pendingCount);
  const accessibleLabel = `Sync status, ${triggerText}`;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Pressable
          type="button"
          aria-label={accessibleLabel}
          data-slot="sync-status-trigger"
          data-sync-state={effectiveState}
          className="flex h-(--ui-control-sm) shrink-0 items-center gap-1.5 rounded-(--ui-row-radius) px-1.5 text-meta"
        >
          <span
            aria-hidden="true"
            className={cn("size-2 shrink-0 rounded-full", dotColorClass[effectiveState])}
          />
          <Text
            as="span"
            bare
            size="caption"
            tone={
              effectiveState === "error"
                ? "danger"
                : effectiveState === "offline_waiting"
                  ? "waiting"
                  : "muted"
            }
          >
            {triggerText}
          </Text>
        </Pressable>
      </PopoverTrigger>
      <PopoverContent size="md" side="top" align="end" aria-label="Sync status">
        <SyncStatusPanelContent />
      </PopoverContent>
    </Popover>
  );
}
