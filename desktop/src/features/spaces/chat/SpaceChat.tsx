import type { MistyPickerSource } from "@/features/file-access";
import { FramedPage, type ActionBarItem, type FramedPageColumn } from "@misty-ui/desktop";
import { SpaceChatHeader } from "./components/SpaceChatHeader";
import { ChatStageSplit } from "./components/ChatStageSplit";
import { ChatFind, spaceChatFindKey } from "@/features/chat-find";
import { useChatMemberRoles } from "./hooks/useChatMemberRoles";
import { useChatSidebarPreferences } from "./sidebar/chatSidebarPreferences";
import { useSpaceEveryoneUnread } from "./spaceConversationsResource";
import { useAuth, useNativeSessionStore } from "@/features/account";
import { setSpaceChatReplyTo } from "./composer/useSpaceChatDraft";
import { useWorkspaceViewShown, useWorkspaceViewTitle } from "@/features/app-windows";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import { spaceChatPath } from "./chatRoute";
import { conversationName } from "./sidebar/conversationGroups";
import { SpaceChatThread } from "./components/SpaceChatThread";
import { useChatScroll } from "@/shared/hooks/useChatScroll";
import { useMessageDeleteTarget } from "./hooks/useMessageDeleteTarget";
import { useMessageEditing } from "./hooks/useMessageEditing";
import { useSpaceChatScope, useSpaceChatStore } from "./hooks/useSpaceChatData";
import { useSpaceChatMessageActions } from "./hooks/useSpaceChatMessageActions";
import { useSpaceChatAccess } from "./hooks/useSpaceChatAccess";
import { useSpaceChatTyping } from "./hooks/useSpaceChatTyping";
import { useSpaceConversationChat } from "./hooks/useSpaceConversationChat";
import { useChatReadReceipts } from "./hooks/useChatReadReceipts";
import { ConversationLoadState, ConversationUnavailable } from "./components/ConversationStates";
import { useMentionableAgents } from "./ownAgents";
import { usePinnedMessagesSync } from "./components/ChatPinnedList";
import { chatSideColumn } from "./ChatSideColumn";
import { useSpaceThread } from "./hooks/useSpaceThread";
import { useJumpToMessage } from "./hooks/useJumpToMessage";
import { useFirstUnreadId } from "./hooks/useFirstUnread";
import { PersonOpenerContext } from "@/features/spaces/members/personOpener";
import { useSpaceChatChannelActions, useSpaceChatPanels } from "./useSpaceChatChannelActions";
import { SpaceChatFooter } from "./SpaceChatFooter";
import { SpaceChatBanners } from "./SpaceChatBanners";
import { buildSpaceChatSideColumns } from "./SpaceChatColumns";

export function SpaceChat({
  spaceId,
  spaceName,
  workspaceTabId,
  conversationId: openConversationId,
  panel = false,
  onBack,
  actions: barActions,
  search: barEnd,
  dm,
  start,
  autoSaveId,
  stage,
  callBanner,
  onStartCall,
  header: panelHeader,
}: {
  spaceId: string;
  spaceName: string;
  workspaceTabId?: string;
  conversationId?: string;
  panel?: boolean;
  onBack?: () => void;
  actions?: ReadonlyArray<ActionBarItem>;
  search?: ReactNode;
  dm?: {
    name: string;
    group: boolean;
    readOnly: boolean;
    face?: ReactNode;
    welcome?: ReactNode;
    members?: ReactNode;
    notice?: ReactNode;
    footer?: ReactNode;
  };
  start?: FramedPageColumn | null;
  autoSaveId?: string;
  stage?: ReactNode;
  callBanner?: ReactNode;
  onStartCall?: () => void;
  header?: ReactNode;
}) {
  const navigate = useNavigate();
  const { user: authUser } = useAuth();
  const setupUser = useNativeSessionStore((state) => state.status?.currentUser ?? null);
  const user = authUser ?? setupUser;
  const viewShown = useWorkspaceViewShown();
  const chatRootRef = useRef<HTMLDivElement>(null);
  const panels = useSpaceChatPanels(spaceId, openConversationId, panel);
  const { conversationId, searchParams, threadRootId } = panels;

  const endRef = useRef<HTMLDivElement | null>(null);
  const store = useSpaceChatStore();
  const conversationChat = useSpaceConversationChat(spaceId, conversationId);
  const scope = useSpaceChatScope({
    spaceId,
    conversationId,
    currentUserId: user?.id,
    conversations: conversationChat.conversations,
    conversationMessages: conversationChat.messages,
    store,
  });
  const access = useSpaceChatAccess(spaceId, scope.activeConversation);
  const typing = useSpaceChatTyping({
    spaceId,
    conversationId,
    currentUserId: user?.id,
    members: scope.members,
  });
  const { space, myRoleIds, mentionableRoles, memberColors, privateChannel, canManageMessages } =
    useChatMemberRoles(spaceId, user?.id, scope.activeConversation);
  const everyoneUnread = useSpaceEveryoneUnread(spaceId);
  const preferences = useChatSidebarPreferences((state) => state.value);
  const membersShown = !preferences.hideMembers;
  const conversation = scope.activeConversation;
  const isDirect = Boolean(dm);
  const channelName =
    dm?.name ??
    (conversation
      ? conversationName(conversation, user?.id)
      : space?.general_channel_name || "general");
  const channelTopic = isDirect
    ? ""
    : conversation
      ? (conversation.topic ?? "")
      : (space?.general_channel_topic ?? "");
  const canManageChannel =
    access.isOwner ||
    Boolean(conversation?.permissions?.includes("channels.manage")) ||
    Boolean(space?.permissions?.includes("channels.manage"));
  const shownName = isDirect ? `@${channelName}` : `#${channelName}`;
  const chatTitle = isDirect ? channelName + " in " + (space?.name || spaceName) : channelName;
  useWorkspaceViewTitle(workspaceTabId, chatTitle);
  const firstUnreadId = useFirstUnreadId({
    spaceId,
    conversationId,
    conversation,
    everyoneUnread,
    messages: scope.messages,
    currentUserId: user?.id,
  });
  const myMember = scope.members.find((m) => m.user_id === user?.id);
  const myTimedOutUntil =
    myMember?.timed_out_until && new Date(myMember.timed_out_until).getTime() > Date.now()
      ? myMember.timed_out_until
      : null;
  const editing = useMessageEditing();
  const agents = useMentionableAgents(user?.id, spaceId);
  const channelActions = useSpaceChatChannelActions({
    spaceId,
    conversationId,
    userId: user?.id,
    shownName,
    isDirect,
    conversation,
    agents,
    setConversationMessages: conversationChat.setMessages,
    reloadEveryone: store.loadMessages,
  });
  const threadState = useSpaceThread({
    spaceId,
    conversationId,
    rootId: threadRootId,
    viewShown: viewShown && !store.referenceOnly,
    currentUser: user ? { id: user.id, name: user.username } : undefined,
    members: scope.members,
    agents,
    roles: mentionableRoles,
    allowBroadcastMentions: !isDirect && access.canMentionEveryone,
    afterSend: channelActions.afterSend,
  });
  const beginMentionRef = useRef<(() => void) | null>(null);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [pickerSource, setPickerSource] = useState<MistyPickerSource>("files");
  const deleting = useMessageDeleteTarget([user?.id, spaceId, conversationId]);
  const clearDeleteTarget = deleting.clear;
  const resetEditing = editing.reset;
  const clearSpacesError = store.clearSpacesError;
  const markRead = store.markRead;
  const loadEveryone = store.loadMessages;
  const referenceOnly = store.referenceOnly;
  useEffect(() => {
    if (conversationId || referenceOnly) return;
    void Promise.resolve(loadEveryone(spaceId)).catch(() => undefined);
  }, [spaceId, conversationId, referenceOnly, loadEveryone]);
  const openPicker = useCallback((source: MistyPickerSource) => {
    setPickerSource(source);
    setPickerOpen(true);
  }, []);
  const actions = useSpaceChatMessageActions({
    spaceId,
    conversationId,
    currentUser: user ? { id: user.id, name: user.username } : undefined,
    activeConversation: scope.activeConversation,
    members: scope.members,
    agents,
    roles: mentionableRoles,
    allowBroadcastMentions: !isDirect && access.canMentionEveryone,
    afterSend: channelActions.afterSend,
    editing,
    setGroupMessages: conversationChat.setMessages,
    setGroupChatError: conversationChat.setError,
    storeSendMessage: store.sendMessage,
    storeUpdateMessage: store.updateMessage,
    storeDeleteMessage: store.deleteMessage,
    storeToggleReaction: store.toggleMessageReaction,
  });
  const messagesLoading = conversationId
    ? conversationChat.loading && conversationChat.messages.length === 0
    : (store.messageLoadingBySpace[spaceId] ?? store.loading) && scope.defaultMessages.length === 0;
  const messagesError = conversationId
    ? conversationChat.error
    : (store.messageErrorsBySpace[spaceId] ?? "");
  const conversationAvailable = !conversationId || Boolean(scope.activeConversation);
  const history = conversationId
    ? conversationChat.history
    : (store.messageHistoryBySpace[spaceId] ?? "more");
  const loadOlderConversation = conversationChat.loadOlder;
  const loadOlderEveryone = store.loadOlderMessages;
  const loadOlder = useCallback(async () => {
    if (store.referenceOnly) return;
    if (conversationId) await loadOlderConversation();
    else await loadOlderEveryone(spaceId);
  }, [conversationId, loadOlderConversation, loadOlderEveryone, spaceId, store.referenceOnly]);
  const historyReady =
    !messagesLoading &&
    (!conversationId || conversationChat.loadedConversationId === conversationId);
  const { targetMessageId, setJumpTargetId } = useJumpToMessage({
    spaceId,
    conversationId,
    linked: panel ? "" : searchParams.get("message") || "",
    loaded: (id) => scope.messages.some((message) => message.id === id),
    historyReady,
    history,
    loadOlder,
  });
  const chatScroll = useChatScroll({
    memoryKey: `${user?.id || "anonymous"}:${spaceId}:${conversationId || "everyone"}`,
    ready: historyReady,
    size: scope.messages.length,
    targetId: targetMessageId || undefined,
    loadOlder: history === "more" ? loadOlder : undefined,
  });
  useEffect(() => {
    resetEditing();
    clearDeleteTarget();
    setPickerOpen(false);
    clearSpacesError();
  }, [
    clearDeleteTarget,
    clearSpacesError,
    resetEditing,
    conversationId,
    spaceId,
    store.referenceOnly,
    user?.id,
  ]);
  usePinnedMessagesSync(spaceId, conversationId);
  useChatReadReceipts({
    spaceId,
    conversationId,
    enabled: conversationAvailable && !store.referenceOnly && viewShown,
    messages: scope.messages,
    markSpaceRead: markRead,
  });
  const framedState = (state: ReactNode) => (
    <FramedPage toolbar={panel ? panelHeader : undefined}>{state}</FramedPage>
  );
  if (
    conversationId &&
    !scope.activeConversation &&
    (conversationChat.error || conversationChat.conversationsPending)
  )
    return framedState(
      <ConversationLoadState error={conversationChat.error} onRetry={conversationChat.reload} />,
    );
  if (!conversationAvailable)
    return framedState(
      <ConversationUnavailable
        onBack={() => (onBack ? onBack() : navigate(spaceChatPath(spaceId), { replace: true }))}
      />,
    );

  const { threadColumn, threadsListColumn, searchPanelColumn } = buildSpaceChatSideColumns({
    spaceId,
    conversationId,
    space,
    conversations: conversationChat.conversations,
    conversation,
    shownName,
    isDirect,
    currentUserId: user?.id,
    members: scope.members,
    blocked: scope.blocked,
    agents,
    mentionableRoles,
    myRoleIds,
    memberColors,
    messages: scope.messages,
    access,
    canManageMessages,
    typing,
    threadRootId,
    threadSnapshot: panels.threadSnapshot,
    threadState,
    threadsListOpen: panels.threadsListOpen,
    createThreadOpen: panels.createThreadOpen,
    setCreateThreadOpen: panels.setCreateThreadOpen,
    searchOpen: panels.searchOpen,
    searchTab: panels.searchTab,
    openThread: panels.openThread,
    handleCloseThread: panels.handleCloseThread,
    openThreadsList: panels.openThreadsList,
    closeThreadsList: panels.closeThreadsList,
    closeSearch: panels.closeSearch,
    setJumpTargetId,
  });

  const chat = (
    <div ref={chatRootRef} className="relative flex min-h-0 min-w-0 flex-1 flex-col">
      <SpaceChatBanners
        spaceId={spaceId}
        conversationId={conversationId}
        isDirect={isDirect}
        panel={panel}
        channelTopic={channelTopic}
        canWrite={access.canWriteMessages && conversation?.joined !== false}
        canManageChannel={canManageChannel}
        isOwner={access.isOwner}
        showInvitation={!panel && searchParams.get("created") === "1"}
        dmNotice={dm?.notice}
        callBanner={callBanner}
      />
      <ChatFind
        findKey={spaceChatFindKey(spaceId, conversationId)}
        rootRef={chatRootRef}
        hasOlder={history === "more"}
        loadOlder={loadOlder}
      />

      <SpaceChatThread
        spaceId={spaceId}
        access={access}
        scope={scope}
        editing={editing}
        actions={actions}
        currentUserId={user?.id}
        error={messagesError}
        setError={conversationChat.setError}
        loading={messagesLoading}
        endRef={endRef}
        scrollRef={chatScroll.scrollRef}
        onScroll={chatScroll.onScroll}
        hasOlderMessages={history !== "complete"}
        onJumpToMessage={setJumpTargetId}
        memberColors={memberColors}
        myRoleIds={myRoleIds}
        canManageMessages={canManageMessages}
        firstUnreadId={firstUnreadId}
        channel={
          isDirect ? undefined : { name: channelName, private: privateChannel, topic: channelTopic }
        }
        welcome={dm?.welcome}
        selectingMessages={channelActions.selectingMessages}
        selectedMessageIds={channelActions.selectedMessageIds}
        onBeginSelectMessages={channelActions.beginSelectMessages}
        onToggleSelectMessage={channelActions.toggleSelectMessage}
        onOpenPicker={openPicker}
        onBeginMention={() => beginMentionRef.current?.()}
        onReply={(id) => {
          setSpaceChatReplyTo(spaceId, conversationId, id);
          requestAnimationFrame(() => chatRootRef.current?.querySelector("textarea")?.focus());
        }}
        onDelete={deleting.request}
        onReload={() => {
          if (conversationId) conversationChat.reload();
          else void store.loadMessages(spaceId);
        }}
      />

      <SpaceChatFooter
        spaceId={spaceId}
        conversationId={conversationId}
        currentUserId={user?.id}
        space={space}
        conversation={conversation}
        isDirect={isDirect}
        dm={dm}
        channelName={channelName}
        canManageChannel={canManageChannel}
        canWrite={access.canWriteMessages}
        canUpload={access.canUploadAttachments}
        canMentionEveryone={!isDirect && access.canMentionEveryone}
        members={scope.members}
        agents={agents}
        mentionableRoles={mentionableRoles}
        messages={scope.messages}
        typing={typing}
        pickerOpen={pickerOpen}
        pickerSource={pickerSource}
        onOpenPicker={openPicker}
        onClosePicker={() => setPickerOpen(false)}
        onStartCall={onStartCall}
        onSubmitDraft={actions.submit}
        onBeginEdit={editing.begin}
        beginMentionRef={beginMentionRef}
        resetKey={`${user?.id ?? ""}:${spaceId}:${conversationId}:${store.referenceOnly ? 1 : 0}`}
        myTimedOutUntil={myTimedOutUntil}
        unjoinedMentioned={channelActions.unjoinedMentioned}
        onDismissMentioned={() => channelActions.setUnjoinedMentioned([])}
        onAddMentioned={channelActions.handleAddMentioned}
        selectingMessages={channelActions.selectingMessages}
        selectedMessageIds={channelActions.selectedMessageIds}
        onClearSelection={channelActions.clearSelection}
        confirmBulkDelete={channelActions.confirmBulkDelete}
        setConfirmBulkDelete={channelActions.setConfirmBulkDelete}
        bulkDeleting={channelActions.bulkDeleting}
        onRunBulkDelete={channelActions.runBulkDelete}
        joiningChannel={channelActions.joiningChannel}
        onJoinChannel={channelActions.handleJoinChannel}
        pendingLargeMention={channelActions.pendingLargeMention}
        setPendingLargeMention={channelActions.setPendingLargeMention}
        messageToDelete={deleting.message}
        onClearDeleteTarget={deleting.clear}
        onConfirmDeleteMessage={actions.remove}
      />
    </div>
  );

  if (panel)
    return (
      <PersonOpenerContext.Provider value={panels.handleOpenPerson}>
        <FramedPage
          toolbar={panelHeader}
          end={threadColumn}
          autoSaveId="space-chat-panel"
          workMinWidth={200}
        >
          {chat}
        </FramedPage>
      </PersonOpenerContext.Provider>
    );

  const side = chatSideColumn({
    spaceId,
    conversationId,
    space,
    conversation,
    currentUserId: user?.id,
    restricted: isDirect || privateChannel,
    membersShown,
    dm,
    thread: threadColumn,
    threadsList: threadsListColumn,
    searchPanel: searchPanelColumn,
    pinnedOpen: panels.pinnedOpen,
    closePinned: panels.closePinned,
    profileUserId: panels.profileUserId,
    profileFallbackName: panels.profileFallbackName,
    closeProfile: panels.closeProfile,
  });
  const header = (
    <SpaceChatHeader
      direct={isDirect}
      face={dm?.face}
      group={Boolean(dm?.group)}
      locked={privateChannel}
      name={channelName}
      topic={channelTopic || undefined}
      actions={barActions}
      end={barEnd}
    />
  );
  return (
    <PersonOpenerContext.Provider value={panels.handleOpenPerson}>
      <FramedPage start={start} toolbar={header} end={side} autoSaveId={autoSaveId ?? "space-chat"}>
        <ChatStageSplit stage={stage}>{chat}</ChatStageSplit>
      </FramedPage>
    </PersonOpenerContext.Provider>
  );
}
