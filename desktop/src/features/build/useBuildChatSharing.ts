import { useCallback } from "react";
import { notify } from "@misty-ui/desktop";
import { errorText } from "@shared/lib/format";
import { canShareBuildChat } from "@misty/live/spaces/sharedBuildChats";
import {
  saveBuildChatShareState,
  stopBuildChatShare,
  useBuildChatShareState,
} from "./shared/sharedBuildChatStore";
import type { BuildThread } from "./buildThreads";

/** Who can read a chat, and the way to end that. */
export function useBuildChatSharing(account: string, thread: BuildThread) {
  const canShare =
    Boolean(account && account !== "local") &&
    canShareBuildChat({
      id: thread.id,
      workspaceId: thread.id,
      startedBy: thread.startedBy,
      parentThreadId: thread.parentThreadId,
      archived: thread.archived,
    });
  const shareState = useBuildChatShareState(account, thread.id, canShare);
  const stopSharing = useCallback(() => {
    if (!shareState?.shared) return;
    const prevSpaceId = shareState.space_id ?? "";
    const before = shareState.viewers.map((viewer) => viewer.user_id);
    void stopBuildChatShare(thread.id)
      .then(() => {
        notify({
          message: `Stopped sharing “${thread.title}”`,
          action:
            prevSpaceId && before.length
              ? {
                  label: "Undo",
                  onSelect: () =>
                    void saveBuildChatShareState(thread.id, prevSpaceId, before).catch((cause) =>
                      notify({ tone: "error", message: errorText(cause) }),
                    ),
                }
              : undefined,
        });
      })
      .catch((cause) => notify({ tone: "error", message: errorText(cause) }));
  }, [shareState, thread.id, thread.title]);

  return { shareState, stopSharing };
}
