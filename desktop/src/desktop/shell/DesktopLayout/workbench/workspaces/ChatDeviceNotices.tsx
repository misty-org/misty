import { Button, Surface, Text } from "@misty/ui";

export function ChatDeviceNotices({
  markerText,
  offlineBranchDevice,
  stillUploadingDevice,
  uncommittedChanges,
  onGoBackToOldDevice,
  onContinueWithoutFiles,
}: {
  markerText?: string;
  offlineBranchDevice?: string;
  stillUploadingDevice?: string;
  uncommittedChanges?: { count: number; deviceName: string } | null;
  onGoBackToOldDevice?: () => void;
  onContinueWithoutFiles?: () => void;
}) {
  if (!markerText && !offlineBranchDevice && !stillUploadingDevice && !uncommittedChanges) {
    return null;
  }

  return (
    <div className="flex flex-col gap-2 px-4 py-1.5" data-slot="chat-device-notices">
      {markerText ? (
        <div className="flex justify-center" role="status" data-testid="device-switch-marker">
          <Text size="caption" tone="muted">
            {markerText}
          </Text>
        </div>
      ) : null}

      {offlineBranchDevice ? (
        <div className="flex justify-center" role="status" data-testid="offline-branch-marker">
          <Text size="caption" tone="muted">
            {`Continued offline on ${offlineBranchDevice}`}
          </Text>
        </div>
      ) : null}

      {stillUploadingDevice ? (
        <Surface
          tone="faint"
          edge="hairline"
          radius="lg"
          role="status"
          data-testid="still-uploading-notice"
          className="px-3 py-2"
        >
          <Text size="meta" tone="muted" wrap>
            {`The last reply is still on ${stillUploadingDevice}`}
          </Text>
        </Surface>
      ) : null}

      {uncommittedChanges && uncommittedChanges.count > 0 ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          role="status"
          data-testid="uncommitted-files-notice"
          className="flex items-center justify-between gap-3 px-3 py-2"
        >
          <Text size="meta" tone="waiting" wrap>
            {`${uncommittedChanges.count} changed ${uncommittedChanges.count === 1 ? "file is" : "files are"} only on ${uncommittedChanges.deviceName}`}
          </Text>
          <div className="flex shrink-0 items-center gap-2">
            {onGoBackToOldDevice ? (
              <Button size="sm" variant="secondary" onClick={onGoBackToOldDevice}>
                {`Go back to ${uncommittedChanges.deviceName}`}
              </Button>
            ) : null}
            {onContinueWithoutFiles ? (
              <Button size="sm" variant="primary" onClick={onContinueWithoutFiles}>
                Continue without them
              </Button>
            ) : null}
          </div>
        </Surface>
      ) : null}
    </div>
  );
}
