import { useCallback, useEffect, useRef, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  Button,
  Popover,
  PopoverActions,
  PopoverContent,
  PopoverHeader,
  PopoverText,
  PopoverTrigger,
  Pressable,
  Text,
  cn,
} from "@misty-ui/desktop";
import {
  formatSyncTimestamp,
  retrySyncItem,
  syncStateLabel,
  useSyncItemStatus,
  useSyncStatusStore,
  type SyncItemState,
} from "./syncStatusStore";

const dotColorClass: Record<SyncItemState, string> = {
  synced: "bg-state-done/70",
  syncing:
    "bg-state-working animate-[misty-breathe_1.6s_ease-in-out_infinite] motion-reduce:animate-none",
  offline_waiting: "bg-state-waiting",
  error: "bg-state-failed",
};

const HOVER_OPEN_DELAY_MS = 180;
const HOVER_CLOSE_DELAY_MS = 160;

export function SyncStatusDot({
  itemId,
  size = "sm",
  className,
}: {
  itemId: string;
  size?: "sm" | "md";
  className?: string;
}) {
  const record = useSyncItemStatus(itemId);
  const networkOnline = useSyncStatusStore((s) => s.networkOnline);
  const [open, setOpen] = useState(false);
  const [retrying, setRetrying] = useState(false);
  const hoverTimerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const clearHoverTimer = useCallback(() => {
    if (hoverTimerRef.current !== undefined) {
      clearTimeout(hoverTimerRef.current);
      hoverTimerRef.current = undefined;
    }
  }, []);

  useEffect(() => clearHoverTimer, [clearHoverTimer]);

  const scheduleOpen = useCallback(() => {
    clearHoverTimer();
    hoverTimerRef.current = setTimeout(() => setOpen(true), HOVER_OPEN_DELAY_MS);
  }, [clearHoverTimer]);

  const scheduleClose = useCallback(() => {
    clearHoverTimer();
    hoverTimerRef.current = setTimeout(() => setOpen(false), HOVER_CLOSE_DELAY_MS);
  }, [clearHoverTimer]);

  if (!record) return null;

  const state: SyncItemState =
    record.state === "syncing" && !networkOnline ? "offline_waiting" : record.state;
  // Synced is how things should be, so it has no dot. The bottom bar says how syncing goes.
  if (state === "synced" || state === "syncing") return null;
  const label = syncStateLabel(state);
  const pending = record?.pendingCount ?? 0;
  const pendingDetail = pending > 0 ? `${pending} pending` : undefined;
  const timestampLine = formatSyncTimestamp(record?.lastSyncedAt);

  const description =
    state === "error"
      ? record?.errorMessage || "Changes could not reach Misty. Try syncing again."
      : state === "offline_waiting"
        ? "Changes are kept on this computer and will sync once the connection returns."
        : state === "syncing"
          ? "Sending recent changes to Misty so they stay up to date on your other devices."
          : "All recent changes for this item are synced across your devices.";

  const handleRetry = async () => {
    if (retrying) return;
    setRetrying(true);
    try {
      await retrySyncItem(itemId);
    } finally {
      setRetrying(false);
    }
  };

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <span
        className={cn("relative z-10 inline-flex shrink-0 items-center", className)}
        onPointerEnter={scheduleOpen}
        onPointerLeave={scheduleClose}
        onClick={(event) => event.stopPropagation()}
      >
        <PopoverTrigger asChild>
          <Pressable
            type="button"
            aria-label={pendingDetail ? `${label}, ${pendingDetail}` : label}
            data-sync-status-dot={state}
            data-sync-item-id={itemId}
            className="grid size-4 shrink-0 place-items-center rounded-full"
            onClick={(event) => {
              event.stopPropagation();
              clearHoverTimer();
              setOpen((prev) => !prev);
            }}
          >
            <span
              aria-hidden="true"
              className={cn(
                "rounded-full",
                size === "sm" ? "size-1.5" : "size-2",
                dotColorClass[state],
              )}
            />
          </Pressable>
        </PopoverTrigger>
      </span>
      <PopoverContent
        size="sm"
        side="right"
        align="center"
        aria-label={`Sync status: ${label}`}
        onPointerEnter={clearHoverTimer}
        onPointerLeave={scheduleClose}
        onClick={(event) => event.stopPropagation()}
      >
        <PopoverHeader title={label} detail={pendingDetail} close={false} />
        <PopoverText>{description}</PopoverText>
        <div className="mt-1.5">
          <Text size="caption" tone="muted" wrap>
            {timestampLine}
          </Text>
        </div>
        {state === "error" || state === "offline_waiting" ? (
          <PopoverActions>
            <Button
              size="sm"
              variant="primary"
              icon={RefreshCw}
              disabled={retrying || !networkOnline}
              onClick={() => void handleRetry()}
            >
              Retry sync
            </Button>
          </PopoverActions>
        ) : null}
      </PopoverContent>
    </Popover>
  );
}
