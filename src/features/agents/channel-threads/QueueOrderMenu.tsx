import { ArrowDown, ArrowUp, ArrowUpToLine, MoreHorizontal, Play } from "lucide-react";
import { DropdownMenu, DropdownMenuContent, MenuItem, MenuTrigger } from "@misty/ui";
import { canMoveQueued, queuedDeadline } from "./queued_deadline";
import type { OpenedQueueEntry } from "./thread_types";

// Adapted from T3 Code queuedRunMoves and QueuedRunsControl (3230a8a3, MIT).
// A shared queue may only move within one sender's consecutive, readable rows.
export function QueueOrderMenu({
  entries,
  index,
  disabled,
  onMove,
  onRun,
}: {
  entries: readonly OpenedQueueEntry[];
  index: number;
  disabled: boolean;
  onMove?: (destination: OpenedQueueEntry) => void;
  onRun?: () => void;
}) {
  const current = entries[index];
  if (!current || current.failed || queuedDeadline(current) !== undefined) return null;
  function available(i: number) {
    return onMove && canMoveQueued(entries, index, i) ? entries[i] : undefined;
  }
  const up = available(index - 1);
  const down = available(index + 1);
  const front = index > 1 && up ? available(0) : undefined;
  if (!up && !down && !onRun) return null;
  return (
    <DropdownMenu>
      <MenuTrigger
        iconOnly
        icon={MoreHorizontal}
        label="Queued message actions"
        disabled={disabled}
      />
      <DropdownMenuContent side="top" align="end" data-misty-layer-portal="">
        {onRun ? (
          <MenuItem disabled={disabled} icon={Play} label="Run it here" onSelect={onRun} />
        ) : null}
        {front ? (
          <MenuItem
            disabled={disabled}
            icon={ArrowUpToLine}
            label="Move to front"
            onSelect={() => onMove?.(front)}
          />
        ) : null}
        {up ? (
          <MenuItem
            disabled={disabled}
            icon={ArrowUp}
            label="Move up"
            onSelect={() => onMove?.(up)}
          />
        ) : null}
        {down ? (
          <MenuItem
            disabled={disabled}
            icon={ArrowDown}
            label="Move down"
            onSelect={() => onMove?.(down)}
          />
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
