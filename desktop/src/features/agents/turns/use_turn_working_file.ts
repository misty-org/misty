import { useContext, useMemo } from "react";
import {
  dockLeaves,
  useProfileWindowStore,
  useSpaceWindowStore,
  useWorkspaceStore,
  useWorkspaceViewFocused,
  useWorkspaceViewId,
} from "@/features/app-windows";
import { agentAccountId, useAgentAccountId } from "@/features/agents/personal/agent_account";
import { useChatFolders } from "@/features/agents/shared-folders/chat_folder";
import { useFilesStore } from "@/features/agents/context-panel/files/files_store";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { Item } from "@misty/work/turns/turn_item_types";
import { TurnReviewOwner } from "./turn_review_context";
import { turnWorkingFile } from "./turn_working_file";

export function useTurnWorkingFile(
  conversationId: string | undefined,
  runId: string,
  items: readonly Item[],
) {
  const owner = useContext(TurnReviewOwner);
  const account = useAgentAccountId();
  const profile = useProfileWindowStore((state) => state.profile.id);
  const windowId = useProfileWindowStore((state) => state.windowId);
  const space = useSpaceWindowStore((state) => state.identity.spaceId);
  const viewId = useWorkspaceViewId();
  const focused = useWorkspaceViewFocused();
  const dirty = useFilesStore((state) => Object.keys(state.dirtyPaths).length > 0);
  const folder = useChatFolders((state) =>
    conversationId ? state.byConversation[conversationId]?.path : undefined,
  );
  const failed = useChatFolders((state) => conversationId && state.failed[conversationId]);
  const allowed =
    owner &&
    owner.conversationId === conversationId &&
    owner.account === account &&
    (owner.spaceId === space || (owner.personal && space === null));
  return useMemo(() => {
    if (!allowed || !focused || !conversationId || !hasTauriInternals() || dirty || failed) return;
    return turnWorkingFile({
      account,
      conversationId,
      runId,
      items,
      current() {
        const active = useProfileWindowStore.getState();
        if (
          active.profile.id !== profile ||
          active.windowId !== windowId ||
          agentAccountId() !== account ||
          useSpaceWindowStore.getState().identity.spaceId !== space ||
          useChatFolders.getState().byConversation[conversationId]?.path !== folder
        )
          return false;
        if (!viewId) return true;
        const { layout } = useWorkspaceStore.getState();
        return (
          dockLeaves(layout.root).find((pane) => pane.id === layout.focusedPaneId)?.activeViewId ===
          viewId
        );
      },
    });
  }, [
    account,
    allowed,
    profile,
    windowId,
    space,
    focused,
    viewId,
    folder,
    dirty,
    failed,
    conversationId,
    runId,
    items,
  ]);
}
