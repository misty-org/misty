// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { BottomBar, Button, Progress, Text } from "@misty-ui/desktop";
import type { FreeSpace, Progress as FilesProgress } from "@/features/file-access";
import { countText, formatBytes } from "./format";

export function FilesListFooter({
  count,
  selected,
  selectedBytes,
  free,
  note,
  progress,
  onCancel,
}: {
  count: number | null;
  selected: number;
  selectedBytes: number;
  free: FreeSpace | null;
  note?: string;
  progress: FilesProgress | null;
  onCancel?: () => void;
}) {
  const share =
    progress && progress.totalBytes > 0
      ? Math.min(100, (progress.doneBytes / progress.totalBytes) * 100)
      : 0;
  const summary =
    count === null
      ? ""
      : selected > 0
        ? `${selected} selected${selectedBytes > 0 ? `, ${formatBytes(selectedBytes)}` : ""}`
        : countText(count);
  return (
    <BottomBar
      aria-label="Folder"
      start={
        <Text size="meta" tone="muted">
          {note && summary ? `${summary}. ${note}` : summary}
        </Text>
      }
    >
      {progress ? (
        <>
          <Text size="meta" tone="muted">
            {progress.item ? `${progress.label} ${progress.item}` : progress.label}
          </Text>
          <Progress value={share} aria-label={progress.label} className="w-32" />
          {onCancel ? (
            <Button variant="quiet" size="sm" onClick={onCancel}>
              Cancel
            </Button>
          ) : null}
        </>
      ) : null}
      {free ? (
        <Text size="meta" tone="muted">
          {`${formatBytes(free.free)} available`}
        </Text>
      ) : null}
    </BottomBar>
  );
}
