import { useCallback, useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { notify } from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { MentionableAgent } from "@misty/work/spaces/messageList";
import type { PersonOpenerTarget } from "@/features/spaces/members/personOpener";
import { useScopedChatPanel } from "./chatSidePanelStore";
import { startBotMentions } from "./mentionRuns";
import { reloadSpaceConversations, updateSpaceConversations } from "./spaceConversationsResource";
import type { SpaceChatDraft } from "./composer/useSpaceChatDraft";

export function useSpaceChatPanels(
  spaceId: string,
  openConversationId: string | undefined,
  panel: boolean,
) {
  const [searchParams, setSearchParams] = useSearchParams();
  const conversationId = openConversationId ?? searchParams.get("conversation") ?? "";
  const threadRootId = useScopedChatPanel((state) => state.threadRootId);
  const threadSnapshot = useScopedChatPanel((state) => state.threadRoot);
  const threadsListOpen = useScopedChatPanel((state) => state.threadsListOpen);
  const pinnedOpen = useScopedChatPanel((state) => state.pinnedOpen);
  const searchOpen = useScopedChatPanel((state) => state.searchOpen);
  const searchTab = useScopedChatPanel((state) => state.searchTab);
  const profileUserId = useScopedChatPanel((state) => state.profileUserId);
  const profileFallbackName = useScopedChatPanel((state) => state.profileFallbackName);
  const reset = useScopedChatPanel((state) => state.reset);
  const openThread = useScopedChatPanel((state) => state.openThread);
  const closeThread = useScopedChatPanel((state) => state.closeThread);
  const openThreadsList = useScopedChatPanel((state) => state.openThreadsList);
  const closeThreadsList = useScopedChatPanel((state) => state.closeThreadsList);
  const closePinned = useScopedChatPanel((state) => state.closePinned);
  const closeSearch = useScopedChatPanel((state) => state.closeSearch);
  const openProfile = useScopedChatPanel((state) => state.openProfile);
  const closeProfile = useScopedChatPanel((state) => state.closeProfile);
  const [createThreadOpen, setCreateThreadOpen] = useState(false);

  const handleOpenPerson = useCallback(
    (target: PersonOpenerTarget) => {
      if (!target.user_id) return;
      openProfile(target.user_id, target.name);
    },
    [openProfile],
  );
  useEffect(() => reset(), [spaceId, conversationId, reset]);
  const threadParam = panel ? "" : (searchParams.get("thread") ?? "");
  useEffect(() => {
    if (threadParam) openThread(threadParam);
  }, [spaceId, conversationId, threadParam, openThread]);
  const handleCloseThread = useCallback(() => {
    closeThread();
    if (searchParams.has("thread")) {
      const next = new URLSearchParams(searchParams);
      next.delete("thread");
      setSearchParams(next, { replace: true });
    }
  }, [closeThread, searchParams, setSearchParams]);

  return {
    conversationId,
    searchParams,
    threadRootId,
    threadSnapshot,
    threadsListOpen,
    pinnedOpen,
    searchOpen,
    searchTab,
    profileUserId,
    profileFallbackName,
    openThread,
    openThreadsList,
    closeThreadsList,
    closePinned,
    closeSearch,
    closeProfile,
    createThreadOpen,
    setCreateThreadOpen,
    handleOpenPerson,
    handleCloseThread,
  };
}

export function useSpaceChatChannelActions(opts: {
  spaceId: string;
  conversationId: string;
  userId?: string;
  shownName: string;
  isDirect: boolean;
  conversation?: SpaceConversation;
  agents: MentionableAgent[];
  setConversationMessages: (updater: (current: SpaceMessage[]) => SpaceMessage[]) => void;
  reloadEveryone: (spaceId: string) => Promise<void> | void;
}) {
  const { spaceId, conversationId, userId, shownName, isDirect, conversation, agents } = opts;
  const [joiningChannel, setJoiningChannel] = useState(false);
  const [unjoinedMentioned, setUnjoinedMentioned] = useState<Array<{ id: string; name: string }>>(
    [],
  );
  const [selectingMessages, setSelectingMessages] = useState(false);
  const [selectedMessageIds, setSelectedMessageIds] = useState<Set<string>>(() => new Set());
  const [confirmBulkDelete, setConfirmBulkDelete] = useState(false);
  const [bulkDeleting, setBulkDeleting] = useState(false);
  const [pendingLargeMention, setPendingLargeMention] = useState<{
    count: number;
    draft: SpaceChatDraft;
  } | null>(null);

  useEffect(() => {
    setUnjoinedMentioned([]);
    setSelectingMessages(false);
    setSelectedMessageIds(new Set());
  }, [spaceId, conversationId]);

  const afterSend = (message: SpaceMessage) => {
    if (userId) void startBotMentions(message, { channel: shownName, agents, userId });
    if (conversation && !isDirect && conversation.kind !== "voice") {
      const inChannel = new Set(conversation.participants.map((p) => p.user_id).filter(Boolean));
      const missing: Array<{ id: string; name: string }> = [];
      for (const span of message.content) {
        if (
          span.type === "mention" &&
          "user_id" in span &&
          span.user_id &&
          !inChannel.has(span.user_id) &&
          !missing.some((item) => item.id === span.user_id)
        ) {
          missing.push({ id: span.user_id, name: span.label });
        }
      }
      if (missing.length > 0) setUnjoinedMentioned(missing);
    }
  };

  const beginSelectMessages = useCallback((messageId: string) => {
    setSelectingMessages(true);
    setSelectedMessageIds(new Set([messageId]));
  }, []);

  const toggleSelectMessage = useCallback((messageId: string) => {
    setSelectedMessageIds((current) => {
      const next = new Set(current);
      if (next.has(messageId)) next.delete(messageId);
      else next.add(messageId);
      return next;
    });
  }, []);

  const clearSelection = useCallback(() => {
    setSelectingMessages(false);
    setSelectedMessageIds(new Set());
  }, []);

  const runBulkDelete = async () => {
    const ids = Array.from(selectedMessageIds);
    if (ids.length === 0 || bulkDeleting) return;
    setBulkDeleting(true);
    try {
      const result = await spacesAPI.bulkDeleteMessages(spaceId, {
        conversation_id: conversationId || undefined,
        message_ids: ids,
      });
      const deletedSet = new Set(result.deleted_ids);
      if (conversationId) {
        opts.setConversationMessages((current) =>
          current.filter((item) => !deletedSet.has(item.id)),
        );
      } else {
        void Promise.resolve(opts.reloadEveryone(spaceId)).catch(() => undefined);
      }
      setConfirmBulkDelete(false);
      clearSelection();
      notify({
        message: `Deleted ${result.count} ${result.count === 1 ? "message" : "messages"}.`,
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not delete selected messages.",
        tone: "error",
      });
    } finally {
      setBulkDeleting(false);
    }
  };

  const handleJoinChannel = async () => {
    if (!conversation || joiningChannel) return;
    setJoiningChannel(true);
    try {
      const joined = await spacesAPI.joinConversation(spaceId, conversation.id);
      updateSpaceConversations(spaceId, (current) =>
        current.map((item) => (item.id === joined.id ? joined : item)),
      );
      void reloadSpaceConversations(spaceId).catch(() => undefined);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not join this channel.",
        tone: "error",
      });
    } finally {
      setJoiningChannel(false);
    }
  };

  const handleAddMentioned = async () => {
    if (!conversation || unjoinedMentioned.length === 0) return;
    const ids = unjoinedMentioned.map((item) => item.id);
    setUnjoinedMentioned([]);
    try {
      const res = await spacesAPI.addConversationMembers(spaceId, conversation.id, ids);
      updateSpaceConversations(spaceId, (current) =>
        current.map((item) => (item.id === res.conversation.id ? res.conversation : item)),
      );
      void reloadSpaceConversations(spaceId).catch(() => undefined);
      notify({
        message: `Added ${ids.length === 1 ? "1 person" : `${ids.length} people`} to #${conversation.title}.`,
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not add people to this channel.",
        tone: "error",
      });
    }
  };

  return {
    joiningChannel,
    unjoinedMentioned,
    setUnjoinedMentioned,
    selectingMessages,
    selectedMessageIds,
    confirmBulkDelete,
    setConfirmBulkDelete,
    bulkDeleting,
    pendingLargeMention,
    setPendingLargeMention,
    afterSend,
    beginSelectMessages,
    toggleSelectMessage,
    clearSelection,
    runBulkDelete,
    handleJoinChannel,
    handleAddMentioned,
  };
}
