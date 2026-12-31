import { useCallback } from "react";
import { notify } from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import { canShareBuildChat } from "@misty/work/spaces/sharedBuildChats";
import { hostOfChat, useSharedBuildTogether } from "./shared/sharedBuildWorkStore";
import {
  saveBuildChatShareState,
  stopBuildChatShare,
  useBuildChatShareState,
} from "./shared/sharedBuildChatStore";
import type { BuildThread } from "./buildThreads";

/** Who can read a chat or work in it, and who is there now. */
export function useBuildChatSharing(
  account: string,
  thread: BuildThread,
  currentDeviceId: string | null,
) {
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
  const shareHost = hostOfChat(thread, currentDeviceId);
  const stopSharingWithUndo = useCallback(() => {
    if (!shareState?.shared) return;
    const prevSpaceId = shareState.space_id ?? "";
    const before = shareState.viewers.map(({ user_id, level }) => ({ user_id, level }));
    void stopBuildChatShare(thread.id, shareHost)
      .then(() => {
        notify({
          message: `Stopped sharing “${thread.title}”`,
          action:
            prevSpaceId && before.length
              ? {
                  label: "Undo",
                  onSelect: () =>
                    void saveBuildChatShareState(thread.id, prevSpaceId, before, shareHost).catch(
                      (cause) => notify({ tone: "error", message: errorText(cause) }),
                    ),
                }
              : undefined,
        });
      })
      .catch((cause) => notify({ tone: "error", message: errorText(cause) }));
  }, [shareHost, shareState, thread.id, thread.title]);
  const { together } = useSharedBuildTogether(account, thread.id, {
    enabled: Boolean(shareState?.shared),
    present: false,
  });
  const workers = shareState?.viewers.filter((viewer) => viewer.level === "work") ?? [];
  const readers = shareState?.viewers.filter((viewer) => viewer.level !== "work") ?? [];

  return { shareState, together, workers, readers, stopSharing: stopSharingWithUndo };
}
