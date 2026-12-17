import type { MistyPickerSource } from "@/features/files";
import { FramedPage, type ActionBarItem, type FramedPageColumn } from "@misty/ui";
import { SpaceChatHeader } from "./components/SpaceChatHeader";
import { SpaceChatComposer } from "./composer/SpaceChatComposer";
import { ChatStageSplit } from "./components/ChatStageSplit";
import { ChatFind, spaceChatFindKey } from "@/features/chat-find";
import { useChatMemberRoles } from "./hooks/use_chat_member_roles";
import { useChatSidebarPreferences } from "./sidebar/chat_sidebar_preferences";
import { useSpaceEveryoneUnread } from "./space_conversations_resource";
import { useAuth, useNativeSessionStore } from "@/features/account";
import { useSpaceChatDraft } from "./composer/use_space_chat_draft";
import { useWorkspaceViewShown, useWorkspaceViewTitle } from "@/features/app-windows";
import { SpaceSetupCards } from "@/features/spaces/components/SpaceSetupCards";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { spaceChatPath } from "./chat_route";
import { DeleteMessageDialog } from "./components/ChatMessages";
import { conversationName } from "./sidebar/conversation_groups";
import { SpaceChatThread } from "./components/SpaceChatThread";
import { useChatScroll } from "@/shared/hooks/use_chat_scroll";
import { useChatSuggestions } from "./hooks/use_chat_suggestions";
import { useComposerInput } from "./hooks/use_composer_input";
import { useMessageDeleteTarget } from "./hooks/use_message_delete_target";
import { useMessageEditing } from "./hooks/use_message_editing";
import { useSpaceChatScope, useSpaceChatStore } from "./hooks/use_space_chat_data";
import { withoutBlocked } from "@/features/spaces/members/blocks";
import { useSpaceChatMessageActions } from "./hooks/use_space_chat_message_actions";
import { useSpaceChatAccess } from "./hooks/use_space_chat_access";
import { useSpaceChatTyping } from "./hooks/use_space_chat_typing";
import { useAgentsInChannel } from "./hooks/use_agents_in_channel";
import { useSpaceConversationChat } from "./hooks/use_space_conversation_chat";
import { useSpaceChatAiAdapter } from "./hooks/use_space_chat_ai_adapter";
import { useChatReadReceipts } from "./hooks/use_chat_read_receipts";
import { ConversationLoadState, ConversationUnavailable } from "./components/ConversationStates";
import { useMentionableAgents } from "./own_agents";
import { ChatThreadColumn, ChatThreadHeader } from "./components/ChatThreadColumn";
import { usePinnedMessagesSync } from "./components/ChatPinnedList";
import { chatSideColumn } from "./ChatSideColumn";
import { useSpaceThread } from "./hooks/use_space_thread";
import { useJumpToMessage } from "./hooks/use_jump_to_message";
import { useFirstUnreadId } from "./hooks/use_first_unread";
import { useScopedChatPanel } from "./chat_side_panel_store";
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
  header?: ReactNode;
}) {
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();
  const { user: authUser } = useAuth();
  const setupUser = useNativeSessionStore((state) => state.status?.current_user ?? null);
  const user = authUser ?? setupUser;
  const viewShown = useWorkspaceViewShown();
  const conversationId = openConversationId ?? searchParams.get("conversation") ?? "";
  const chatRootRef = useRef<HTMLDivElement>(null);
  const {
    threadRootId,
    threadRoot: threadSnapshot,
    pinnedOpen,
    reset,
    openThread,
    closeThread,
    closePinned,
  } = useScopedChatPanel((state) => state);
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
  const agentsHere = useAgentsInChannel(spaceId, scope.messages);
  const typing = useSpaceChatTyping({
    spaceId,
    conversationId,
    currentUserId: user?.id,
    members: scope.members,
    agents: agentsHere.typing.map((entry) => entry.name),
  });
  const { space, myRoleIds, mentionableRoles, memberColors, privateChannel, canManageMessages } =
    useChatMemberRoles(spaceId, user?.id, scope.activeConversation);
  const everyoneUnread = useSpaceEveryoneUnread(spaceId);
  const preferences = useChatSidebarPreferences((state) => state.value);
  const membersShown = !space?.is_personal && !preferences.hideMembers;
  const conversation = scope.activeConversation;
  const isDirect = Boolean(dm);
  const channelName =
    dm?.name ??
    (conversation
      ? conversationName(conversation, user?.id)
      : space?.general_channel_name || "general");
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
  const draft = useSpaceChatDraft(spaceId, conversationId);
  const editing = useMessageEditing();
  const agents = useMentionableAgents(user?.id, spaceId);
  const threadState = useSpaceThread({
    spaceId,
    conversationId,
    rootId: threadRootId,
    viewShown: viewShown && !store.referenceOnly,
    currentUser: user ? { id: user.id, name: user.username } : undefined,
    members: scope.members,
    agents,
    roles: mentionableRoles,
  });
  const suggestions = useChatSuggestions({
    spaceId,
    members: scope.members,
    agents,
    currentUserId: user?.id,
    roles: mentionableRoles,
  });
  const [pickerOpen, setPickerOpen] = useState(false);
  const [pickerSource, setPickerSource] = useState<MistyPickerSource>("files");
  const deleting = useMessageDeleteTarget([user?.id, spaceId, conversationId]);
  const messageToDelete = deleting.message;
  const clearDeleteTarget = deleting.clear;
  const resetEditing = editing.reset;
  const closeSuggestions = suggestions.setOpen;
  const clearSpacesError = store.clearSpacesError;
  const markRead = store.markRead;
  const loadEveryone = store.loadMessages;
  const referenceOnly = store.referenceOnly;
  useEffect(() => {
    if (conversationId || referenceOnly) return;
    void Promise.resolve(loadEveryone(spaceId)).catch(() => undefined);
  }, [spaceId, conversationId, referenceOnly, loadEveryone]);
  const openPicker = (source: MistyPickerSource) => {
    setPickerSource(source);
    setPickerOpen(true);
  };
  const input = useComposerInput({
    draft,
    suggestions,
    canWriteMessages: access.canWriteMessages,
    canUploadAttachments: access.canUploadAttachments,
    openPicker,
  });
  const actions = useSpaceChatMessageActions({
    spaceId,
    conversationId,
    currentUser: user ? { id: user.id, name: user.username } : undefined,
    activeConversation: scope.activeConversation,
    members: scope.members,
    agents,
    roles: mentionableRoles,
    draft,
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
  useSpaceChatAiAdapter({
    spaceId,
    conversationId,
    available: conversationAvailable,
    canWrite: access.canWriteMessages,
    title: scope.activeConversation?.title,
    messages: scope.messages,
    draft,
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
    closeSuggestions(false);
    setPickerOpen(false);
    clearSpacesError();
  }, [
    clearDeleteTarget,
    clearSpacesError,
    closeSuggestions,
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
  const shownName = isDirect ? `@${channelName}` : `#${channelName}`;
  const team =
    !dm && !space?.is_personal && user && access.canWriteMessages && conversation?.kind !== "agent"
      ? {
          spaceId,
          conversationId,
          sender: user.id,
          channelName: shownName,
          members: scope.members,
          roles: mentionableRoles,
          agents,
        }
      : undefined;
  const hasReplies = threadState.replies.length > 0;
  const threadColumn: FramedPageColumn | null = threadRootId
    ? {
        id: "thread",
        label: "Resize the thread",
        width: 360,
        narrow: "cover",
        touch: "push",
        onClose: handleCloseThread,
        header: <ChatThreadHeader channelName={shownName} onClose={handleCloseThread} />,
        content: (
          <ChatThreadColumn
            team={team}
            spaceId={spaceId}
            threadId={threadRootId}
            root={scope.messages.find((message) => message.id === threadRootId) ?? threadSnapshot}
            replies={withoutBlocked(threadState.replies, scope.blocked)}
            loading={threadState.loading}
            loadingOlder={threadState.loadingOlder}
            hasOlder={threadState.hasOlder}
            error={threadState.error}
            canWrite={access.canWriteMessages && (access.canCreateThreads || hasReplies)}
            typingLabel={typing.label}
            channelName={shownName}
            memberColors={memberColors}
            onTypingInput={typing.onTextInput}
            onStopTyping={typing.stop}
            onLoadOlder={threadState.loadOlder}
            onSend={threadState.send}
            onRetry={
              access.canWriteMessages ? (message) => void threadState.retry(message) : undefined
            }
          />
        ),
      }
    : null;
  const chat = (
    <div ref={chatRootRef} className="relative flex min-h-0 min-w-0 flex-1 flex-col">
      <ChatFind
        findKey={spaceChatFindKey(spaceId, conversationId)}
        rootRef={chatRootRef}
        hasOlder={history === "more"}
        loadOlder={loadOlder}
      />
      {dm?.notice ?? null}
      {!conversationId && !dm ? (
        <SpaceSetupCards
          spaceId={spaceId}
          isOwner={access.isOwner}
          showInvitation={!panel && !space?.is_personal && searchParams.get("created") === "1"}
          dismissible
        />
      ) : null}

      <SpaceChatThread
        spaceId={spaceId}
        access={access}
        scope={scope}
        store={store}
        editing={editing}
        actions={actions}
        suggestions={suggestions}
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
        channel={isDirect ? undefined : { name: channelName, private: privateChannel }}
        welcome={dm?.welcome}
        onOpenPicker={openPicker}
        onBeginMention={input.beginMention}
        onReply={(id) => {
          draft.setReplyToMessageId(id);
          requestAnimationFrame(() => chatRootRef.current?.querySelector("textarea")?.focus());
        }}
        onDelete={deleting.request}
        onReload={() => {
          if (conversationId) conversationChat.reload();
          else void store.loadMessages(spaceId);
        }}
      />

      {dm?.readOnly ? (
        (dm.footer ?? null)
      ) : (
        <SpaceChatComposer
          team={team}
          spaceId={spaceId}
          canWrite={access.canWriteMessages}
          canUpload={access.canUploadAttachments}
          isConversation={Boolean(conversationId)}
          draft={draft}
          suggestions={suggestions}
          input={input}
          typing={typing}
          messages={scope.messages}
          pickerOpen={pickerOpen}
          pickerSource={pickerSource}
          onOpenPicker={openPicker}
          onClosePicker={() => setPickerOpen(false)}
          onSubmit={(event) => void actions.submit(event)}
          onEditLast={() => {
            const mine = [...scope.messages]
              .reverse()
              .find(
                (message) =>
                  message.sender_kind === "person" &&
                  message.sender_user_id === user?.id &&
                  !message.local_delivery_state,
              );
            if (mine) editing.begin(mine);
          }}
          placeholder={
            dm?.group
              ? `Message ${channelName}`
              : isDirect
                ? `Message @${channelName}`
                : `Message #${channelName}`
          }
        />
      )}

      <DeleteMessageDialog
        open={Boolean(messageToDelete)}
        onOpenChange={(open) => {
          if (!open) deleting.clear();
        }}
        onConfirm={() => {
          if (!messageToDelete) return;
          void actions.remove(messageToDelete).then((removed) => {
            if (removed) deleting.clear();
          });
        }}
      />
    </div>
  );
  if (panel)
    return (
      <FramedPage
        toolbar={panelHeader}
        end={threadColumn}
        autoSaveId="space-chat-panel"
        workMinWidth={200}
      >
        {chat}
      </FramedPage>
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
    pinnedOpen,
    closePinned,
  });
  const header = (
    <SpaceChatHeader
      direct={isDirect}
      face={dm?.face}
      group={Boolean(dm?.group)}
      locked={privateChannel}
      name={channelName}
      actions={barActions}
      end={barEnd}
    />
  );
  return (
    <FramedPage start={start} toolbar={header} end={side} autoSaveId={autoSaveId ?? "space-chat"}>
      <ChatStageSplit stage={stage}>{chat}</ChatStageSplit>
    </FramedPage>
  );
}
