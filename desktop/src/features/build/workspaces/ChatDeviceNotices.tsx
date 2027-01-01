import { useState } from "react";
import { Button, Pressable, Surface, Text } from "@misty-ui/desktop";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { useThreadDeviceHandoff } from "./elsewhere/deviceHandoff";

const MAX_LISTED_FILES = 5;

function stayedBehindSummary(
  files: readonly { path: string; status?: string }[],
  expanded: boolean,
): string {
  const shown = (expanded ? files : files.slice(0, MAX_LISTED_FILES)).map((file) => file.path);
  const rest = files.length - shown.length;
  return rest > 0 ? `${shown.join(", ")}, and ${rest} more` : shown.join(", ");
}

export function ChatDeviceNotices({
  markerText,
  earlierTurnsDevice,
  offlineBranchDevice,
  stillUploadingDevice,
  uncommittedChanges,
  previousDeviceOffline,
  onGoBackToOldDevice,
  onContinueWithoutFiles,
}: {
  markerText?: string;
  earlierTurnsDevice?: string;
  offlineBranchDevice?: string;
  stillUploadingDevice?: string;
  uncommittedChanges?: {
    count: number;
    deviceName: string;
    files?: readonly { path: string; status?: string }[];
    online?: boolean;
  } | null;
  previousDeviceOffline?: { deviceName: string } | null;
  onGoBackToOldDevice?: () => void;
  onContinueWithoutFiles?: () => void;
}) {
  const [expanded, setExpanded] = useState(false);

  if (
    !markerText &&
    !offlineBranchDevice &&
    !stillUploadingDevice &&
    !uncommittedChanges &&
    !previousDeviceOffline
  ) {
    return null;
  }

  const files = uncommittedChanges?.files ?? [];
  const hasMoreFiles = files.length > MAX_LISTED_FILES;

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
          className="flex items-start justify-between gap-3 px-3 py-2"
        >
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <Text size="meta" tone="waiting" wrap>
              {`${uncommittedChanges.count} uncommitted ${uncommittedChanges.count === 1 ? "file" : "files"} stayed behind on ${uncommittedChanges.deviceName}`}
            </Text>
            {earlierTurnsDevice ? (
              <Text size="caption" tone="muted" wrap data-testid="earlier-turns-device">
                {`Earlier turns ran on ${earlierTurnsDevice}. Local changes stay on that computer.`}
              </Text>
            ) : null}
            {files.length > 0 ? (
              <div className="flex flex-col gap-0.5">
                <Text size="caption" tone="muted" wrap data-testid="uncommitted-files-list">
                  {`Stayed behind: ${stayedBehindSummary(files, expanded)}`}
                </Text>
                {hasMoreFiles ? (
                  <Pressable
                    type="button"
                    wash="text"
                    className="self-start text-caption"
                    onClick={() => setExpanded((prev) => !prev)}
                  >
                    <Text as="span" bare size="caption" tone="muted">
                      {expanded ? "Show fewer files" : `Show all ${files.length} files`}
                    </Text>
                  </Pressable>
                ) : null}
              </div>
            ) : null}
            {uncommittedChanges.online === false ? (
              <Text size="caption" tone="muted" wrap>
                {`${uncommittedChanges.deviceName} is currently offline.`}
              </Text>
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {onGoBackToOldDevice ? (
              <Button size="sm" variant="secondary" onClick={onGoBackToOldDevice}>
                {`Switch back to ${uncommittedChanges.deviceName}`}
              </Button>
            ) : null}
            {onContinueWithoutFiles ? (
              <Button size="sm" variant="primary" onClick={onContinueWithoutFiles}>
                Continue without those files
              </Button>
            ) : null}
          </div>
        </Surface>
      ) : null}

      {!uncommittedChanges && previousDeviceOffline ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          role="status"
          data-testid="offline-files-stayed-notice"
          className="flex items-center justify-between gap-3 px-3 py-2"
        >
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <Text size="meta" tone="waiting" wrap>
              {`Local files and uncommitted changes on ${previousDeviceOffline.deviceName} stayed there.`}
            </Text>
            {earlierTurnsDevice ? (
              <Text size="caption" tone="muted" wrap>
                {`Earlier turns ran on ${earlierTurnsDevice}, which is currently offline.`}
              </Text>
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {onGoBackToOldDevice ? (
              <Button size="sm" variant="secondary" onClick={onGoBackToOldDevice}>
                {`Switch back to ${previousDeviceOffline.deviceName}`}
              </Button>
            ) : null}
            {onContinueWithoutFiles ? (
              <Button size="sm" variant="primary" onClick={onContinueWithoutFiles}>
                Continue without those files
              </Button>
            ) : null}
          </div>
        </Surface>
      ) : null}
    </div>
  );
}

/**
 * Self-contained device handoff notice for Build threads and chats.
 * Surfaces which computer earlier turns ran on, lists the exact uncommitted/edited files that
 * stayed behind on the previous computer, and persists dismissal per handoff.
 */
export function ThreadDeviceNotices({
  sessionId,
  scope,
  folder,
  runs,
  localDeviceLabel,
  previousDeviceId,
  previousDeviceName,
}: {
  sessionId: string;
  scope: string;
  folder?: string;
  runs: readonly ConversationTurn[];
  localDeviceLabel?: string;
  previousDeviceId?: string | null;
  previousDeviceName?: string;
}) {
  const handoff = useThreadDeviceHandoff({
    sessionId,
    scope,
    folder,
    runs,
    localDeviceLabel,
    previousDeviceId,
    previousDeviceName,
  });

  return (
    <ChatDeviceNotices
      markerText={handoff.markerText}
      earlierTurnsDevice={handoff.earlierTurnsDevice}
      offlineBranchDevice={handoff.offlineBranchDevice}
      stillUploadingDevice={handoff.stillUploadingDevice}
      uncommittedChanges={handoff.uncommittedChanges}
      previousDeviceOffline={handoff.previousDeviceOffline}
      onGoBackToOldDevice={handoff.goBackToOldDevice}
      onContinueWithoutFiles={handoff.dismissUncommitted}
    />
  );
}
