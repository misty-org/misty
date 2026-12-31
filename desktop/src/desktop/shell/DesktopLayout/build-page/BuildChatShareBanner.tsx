import { Eye } from "lucide-react";
import { Badge, Button, Text } from "@misty-ui/desktop";
import { formatViewerNames } from "@misty/work/spaces/sharedBuildChats";
import { SharedBuildFaces, SharedBuildHistory } from "./shared/SharedBuildTogether";
import { SharedFace } from "./shared/SharedFaces";
import type { useBuildChatSharing } from "./useBuildChatSharing";

/** Over a shared chat: who it is shared with, and the way to change or end that. */
export function BuildChatShareBanner({
  sharing: { shareState, together, workers, readers, stopSharing },
  viewerUserId,
  onManage,
}: {
  sharing: ReturnType<typeof useBuildChatSharing>;
  viewerUserId: string;
  onManage?(): void;
}) {
  if (!shareState?.shared) return null;
  return (
    <div className="mx-auto w-full max-w-3xl px-4">
      <div
        data-slot="shared-build-chat-banner"
        className="flex items-center justify-between gap-2 rounded-md border border-edge bg-panel-subtle px-3 py-1.5"
      >
        <div className="flex min-w-0 items-center gap-2">
          <Text bare tone="muted" className="shrink-0">
            <Eye aria-hidden="true" />
          </Text>
          {shareState.space_id ? (
            <div className="flex shrink-0 -space-x-1">
              {shareState.viewers.slice(0, 4).map((viewer) => (
                <SharedFace
                  key={viewer.user_id}
                  spaceId={shareState.space_id!}
                  userId={viewer.user_id}
                  size="glyph"
                />
              ))}
            </div>
          ) : null}
          <Text size="meta" tone="muted" wrap>
            {[
              workers.length ? `${formatViewerNames(workers)} can work here` : "",
              readers.length ? `Shared view-only with ${formatViewerNames(readers)}` : "",
            ]
              .filter(Boolean)
              .join(", ")}
            {shareState.space_name ? ` in ${shareState.space_name}` : ""}
          </Text>
          {workers.length ? (
            <SharedBuildFaces together={together} />
          ) : (
            <Badge variant="outline">View only</Badge>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {onManage ? (
            <Button size="sm" variant="quiet" onClick={onManage}>
              Manage
            </Button>
          ) : null}
          <Button size="sm" variant="quiet" onClick={stopSharing}>
            Stop sharing
          </Button>
        </div>
      </div>
      <SharedBuildHistory together={together} userId={viewerUserId} />
    </div>
  );
}
