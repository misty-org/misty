import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { MessageSquare, Plus } from "lucide-react";
import {
  EmptyState,
  ErrorState,
  FramedPage,
  PaneLoading,
  notify,
  type ActionBarItem,
  type FramedPageColumn,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  ForumLayout,
  SpaceConversation,
  SpaceEvent,
  SpaceThread,
} from "@/features/spaces/api/dto/entities";
import { useAuth, useNativeSessionStore } from "@/features/account";
import { useWorkspaceViewShown, useWorkspaceViewTitle } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { spaceReadEvent, spacesResyncEvent } from "@/features/spaces/list/spacesResync";
import {
  reloadSpaceConversations,
  updateSpaceConversations,
} from "@/features/spaces/chat/spaceConversationsResource";
import { useChatSidebarPreferences } from "@/features/spaces/chat/sidebar/chatSidebarPreferences";
import { useSpaceChatAccess } from "@/features/spaces/chat/hooks/useSpaceChatAccess";
import { useChatMemberRoles } from "@/features/spaces/chat/hooks/useChatMemberRoles";
import { useSpaceChatTyping } from "@/features/spaces/chat/hooks/useSpaceChatTyping";
import { useSpaceThread } from "@/features/spaces/chat/hooks/useSpaceThread";
import { useMentionableAgents } from "@/features/spaces/chat/ownAgents";
import { useScopedChatPanel } from "@/features/spaces/chat/chatSidePanelStore";
import { chatSideColumn } from "@/features/spaces/chat/ChatSideColumn";
import { withoutBlocked, useBlockedIds } from "@/features/spaces/members/blocks";
import {
  PersonOpenerContext,
  type PersonOpenerTarget,
} from "@/features/spaces/members/personOpener";
import { SpaceChatHeader } from "./SpaceChatHeader";
import { ChannelLinksBar } from "./ChannelLinksBar";
import { ChatThreadColumn, ChatThreadHeader } from "./ChatThreadColumn";
import { ForumPostTagsPopover } from "./ForumSettingsPopover";
import {
  ForumChannelFooter,
  ForumChannelToolbar,
  ForumGuidelinesBanner,
} from "./ForumChannelToolbar";
import { ForumPostCards } from "./ForumPostCards";
import { NewForumPostDialog } from "./NewForumPostDialog";
import { useSearchParams } from "react-router-dom";

export function ForumChannelView({
  spaceId,
  conversation,
  workspaceTabId,
  actions: barActions,
  search: barEnd,
  start,
  autoSaveId,
}: {
  spaceId: string;
  conversation: SpaceConversation;
  workspaceTabId?: string;
  actions?: ReadonlyArray<ActionBarItem>;
  search?: ReactNode;
  start?: FramedPageColumn | null;
  autoSaveId?: string;
}) {
  const [searchParams, setSearchParams] = useSearchParams();
  const { user: authUser } = useAuth();
  const setupUser = useNativeSessionStore((state) => state.status?.currentUser ?? null);
  const user = authUser ?? setupUser;
  const viewShown = useWorkspaceViewShown();
  const members = useSpacesStore((s) => s.membersBySpace[spaceId]) ?? [];
  const blocked = useBlockedIds();
  const access = useSpaceChatAccess(spaceId, conversation);
  const { space, myRoleIds, mentionableRoles, memberColors, privateChannel, canManageMessages } =
    useChatMemberRoles(spaceId, user?.id, conversation);
  const typing = useSpaceChatTyping({
    spaceId,
    conversationId: conversation.id,
    currentUserId: user?.id,
    members,
  });
  const agents = useMentionableAgents(user?.id, spaceId);
  const preferences = useChatSidebarPreferences((state) => state.value);
  const membersShown = !preferences.hideMembers;
  useWorkspaceViewTitle(workspaceTabId, conversation.title);

  const threadRootId = useScopedChatPanel((state) => state.threadRootId);
  const threadSnapshot = useScopedChatPanel((state) => state.threadRoot);
  const pinnedOpen = useScopedChatPanel((state) => state.pinnedOpen);
  const profileUserId = useScopedChatPanel((state) => state.profileUserId);
  const profileFallbackName = useScopedChatPanel((state) => state.profileFallbackName);
  const openThread = useScopedChatPanel((state) => state.openThread);
  const closeThread = useScopedChatPanel((state) => state.closeThread);
  const closePinned = useScopedChatPanel((state) => state.closePinned);
  const openProfile = useScopedChatPanel((state) => state.openProfile);
  const closeProfile = useScopedChatPanel((state) => state.closeProfile);
  const resetPanel = useScopedChatPanel((state) => state.reset);

  useEffect(() => resetPanel(), [spaceId, conversation.id, resetPanel]);
  const threadParam = searchParams.get("thread") ?? "";
  useEffect(() => {
    if (threadParam) openThread(threadParam);
  }, [spaceId, conversation.id, threadParam, openThread]);

  const handleCloseThread = useCallback(() => {
    closeThread();
    if (searchParams.has("thread")) {
      const next = new URLSearchParams(searchParams);
      next.delete("thread");
      setSearchParams(next, { replace: true });
    }
  }, [closeThread, searchParams, setSearchParams]);

  const handleOpenPerson = useCallback(
    (target: PersonOpenerTarget) => {
      if (target.user_id) openProfile(target.user_id, target.name);
    },
    [openProfile],
  );

  const [posts, setPosts] = useState<SpaceThread[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [sortBy, setSortBy] = useState<"activity" | "newest" | "replies">("activity");
  const [selectedTag, setSelectedTag] = useState("");
  const [query, setQuery] = useState("");
  const [stateFilter, setStateFilter] = useState<"open" | "closed">("open");
  const [layout, setLayout] = useState<ForumLayout>(
    conversation.forum_default_layout === "gallery" ? "gallery" : "list",
  );
  const [showGuidelines, setShowGuidelines] = useState(true);
  const [newPostOpen, setNewPostOpen] = useState(false);
  const [joining, setJoining] = useState(false);

  useEffect(() => {
    setLayout(conversation.forum_default_layout === "gallery" ? "gallery" : "list");
  }, [conversation.id, conversation.forum_default_layout]);

  const loadPosts = useCallback(async () => {
    setError("");
    try {
      const res = await spacesAPI.forumPosts(spaceId, conversation.id, {
        sort: sortBy,
        tag: selectedTag || undefined,
        q: query.trim() || undefined,
        includeClosed: true,
      });
      setPosts(res.posts ?? []);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load forum posts.");
    } finally {
      setLoading(false);
    }
  }, [spaceId, conversation.id, sortBy, selectedTag, query]);

  useEffect(() => {
    setLoading(true);
    void loadPosts();
  }, [loadPosts]);

  useEffect(() => {
    const onEvent = (event: Event) => {
      const detail = (event as CustomEvent<{ spaceId?: string; event?: SpaceEvent }>).detail;
      if (detail?.spaceId && detail.spaceId !== spaceId) return;
      void loadPosts();
    };
    const names = ["misty:space-message-event", spaceReadEvent, spacesResyncEvent] as const;
    for (const name of names) window.addEventListener(name, onEvent);
    return () => {
      for (const name of names) window.removeEventListener(name, onEvent);
    };
  }, [loadPosts, spaceId]);

  const visiblePosts = useMemo(
    () =>
      posts.filter((post) =>
        stateFilter === "open"
          ? (post.state ?? "open") === "open"
          : post.state === "closed" || post.state === "locked",
      ),
    [posts, stateFilter],
  );

  const tagsById = useMemo(
    () => new Map((conversation.forum_tags ?? []).map((tag) => [tag.id, tag])),
    [conversation.forum_tags],
  );

  const canManageChannel =
    access.isOwner ||
    Boolean(conversation.permissions?.includes("channels.manage")) ||
    Boolean(space?.permissions?.includes("channels.manage"));
  const canPost =
    access.canWriteMessages &&
    access.canCreateThreads &&
    conversation.joined !== false &&
    !conversation.archived_at;

  const updateLocalConversation = (updated: SpaceConversation) => {
    updateSpaceConversations(spaceId, (current) =>
      current.map((item) => (item.id === updated.id ? updated : item)),
    );
  };

  const handleJoin = async () => {
    if (joining) return;
    setJoining(true);
    try {
      const joined = await spacesAPI.joinConversation(spaceId, conversation.id);
      updateLocalConversation(joined);
      void reloadSpaceConversations(spaceId).catch(() => undefined);
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not join this forum.",
        tone: "error",
      });
    } finally {
      setJoining(false);
    }
  };

  const threadState = useSpaceThread({
    spaceId,
    conversationId: conversation.id,
    rootId: threadRootId,
    viewShown,
    currentUser: user ? { id: user.id, name: user.username } : undefined,
    members,
    agents,
    roles: mentionableRoles,
  });

  const activePostRoot =
    posts.find((p) => p.root.id === threadRootId)?.root ??
    threadState.thread?.root ??
    threadSnapshot;
  const canRenameActive =
    access.isOwner ||
    access.canManageThreads ||
    Boolean(user?.id && activePostRoot?.sender_user_id === user.id);

  const threadColumn: FramedPageColumn | null = threadRootId
    ? {
        id: "thread",
        label: "Resize the post",
        width: 440,
        narrow: "cover",
        touch: "push",
        onClose: handleCloseThread,
        header: (
          <ChatThreadHeader
            spaceId={spaceId}
            threadId={threadRootId}
            thread={threadState.thread}
            channelName={`#${conversation.title}`}
            canRename={canRenameActive}
            canManage={access.isOwner || access.canManageThreads}
            extraActions={
              threadState.thread && canRenameActive ? (
                <ForumPostTagsPopover
                  spaceId={spaceId}
                  thread={threadState.thread}
                  tags={conversation.forum_tags ?? []}
                  canUseModerated={canManageChannel || access.canManageThreads}
                  onUpdated={(next) => {
                    threadState.setThread(next);
                    void loadPosts();
                  }}
                />
              ) : undefined
            }
            onThreadUpdated={(next) => {
              threadState.setThread(next);
              void loadPosts();
            }}
            onClose={handleCloseThread}
          />
        ),
        content: (
          <ChatThreadColumn
            spaceId={spaceId}
            conversationId={conversation.id}
            threadId={threadRootId}
            thread={threadState.thread}
            root={activePostRoot}
            replies={withoutBlocked(threadState.replies, blocked)}
            loading={threadState.loading}
            loadingOlder={threadState.loadingOlder}
            hasOlder={threadState.hasOlder}
            error={threadState.error}
            canWrite={
              access.canWriteMessages && !conversation.archived_at && conversation.joined !== false
            }
            canUpload={access.canUploadAttachments}
            canReact={access.canReact}
            canManageMessages={canManageMessages}
            canManageThreads={access.canManageThreads}
            isOwner={access.isOwner}
            typingLabel={typing.label}
            channelName={`#${conversation.title}`}
            currentUserId={user?.id}
            members={members}
            agents={agents}
            roles={mentionableRoles}
            myRoleIds={myRoleIds}
            memberColors={memberColors}
            onTypingInput={typing.onTextInput}
            onStopTyping={typing.stop}
            onLoadOlder={threadState.loadOlder}
            onSend={threadState.send}
            onRetry={
              access.canWriteMessages ? (message) => void threadState.retry(message) : undefined
            }
            onUpdateReply={threadState.updateReply}
            onDeleteReply={threadState.deleteReply}
            onToggleReaction={threadState.toggleReaction}
            onThreadUpdated={(next) => {
              threadState.setThread(next);
              void loadPosts();
            }}
          />
        ),
      }
    : null;

  const side = chatSideColumn({
    spaceId,
    conversationId: conversation.id,
    space,
    conversation,
    currentUserId: user?.id,
    restricted: privateChannel,
    membersShown,
    thread: threadColumn,
    pinnedOpen,
    closePinned,
    profileUserId,
    profileFallbackName,
    closeProfile,
  });

  const openCount = posts.filter((p) => (p.state ?? "open") === "open").length;
  const closedCount = posts.length - openCount;
  const header = (
    <SpaceChatHeader
      direct={false}
      group={false}
      locked={privateChannel}
      name={conversation.title}
      topic={conversation.topic || undefined}
      actions={barActions}
      end={barEnd}
    />
  );

  return (
    <PersonOpenerContext.Provider value={handleOpenPerson}>
      <FramedPage
        start={start}
        toolbar={header}
        end={side}
        autoSaveId={autoSaveId ?? "space-forum"}
      >
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <ChannelLinksBar
            spaceId={spaceId}
            conversationId={conversation.id}
            topic={conversation.topic ?? ""}
            canWrite={access.canWriteMessages && conversation.joined !== false}
            canManage={canManageChannel}
          />

          <ForumChannelToolbar
            spaceId={spaceId}
            conversation={conversation}
            query={query}
            setQuery={setQuery}
            sortBy={sortBy}
            setSortBy={setSortBy}
            layout={layout}
            setLayout={setLayout}
            selectedTag={selectedTag}
            setSelectedTag={setSelectedTag}
            stateFilter={stateFilter}
            setStateFilter={setStateFilter}
            openCount={openCount}
            closedCount={closedCount}
            canManageChannel={canManageChannel}
            canPost={canPost}
            onUpdateConversation={updateLocalConversation}
            onNewPost={() => setNewPostOpen(true)}
          />

          <div className="misty-scrollbar-flush min-h-0 flex-1 overflow-y-auto px-4 py-4">
            {conversation.forum_guidelines && showGuidelines ? (
              <ForumGuidelinesBanner
                guidelines={conversation.forum_guidelines}
                onHide={() => setShowGuidelines(false)}
              />
            ) : null}

            {loading ? (
              <PaneLoading label="Loading posts" inline />
            ) : error ? (
              <ErrorState
                inline
                title="Could not load posts"
                line={error}
                action={{
                  label: "Try again",
                  variant: "secondary",
                  onClick: () => void loadPosts(),
                }}
              />
            ) : visiblePosts.length === 0 ? (
              <EmptyState
                inline
                icon={MessageSquare}
                title={
                  query.trim() || selectedTag
                    ? "No matching posts"
                    : stateFilter === "open"
                      ? `No posts in #${conversation.title} yet`
                      : "No closed posts"
                }
                action={
                  canPost && stateFilter === "open" && !query.trim() && !selectedTag
                    ? { label: "New post", icon: Plus, onClick: () => setNewPostOpen(true) }
                    : undefined
                }
              />
            ) : (
              <ForumPostCards
                spaceId={spaceId}
                layout={layout}
                posts={visiblePosts}
                tagsById={tagsById}
                selectedThreadId={threadRootId}
                onSelect={openThread}
              />
            )}
          </div>

          <ForumChannelFooter
            conversation={conversation}
            joining={joining}
            onJoin={() => void handleJoin()}
          />
        </div>

        <NewForumPostDialog
          spaceId={spaceId}
          conversation={conversation}
          open={newPostOpen}
          onOpenChange={setNewPostOpen}
          canUseModeratedTags={canManageChannel || access.canManageThreads}
          canUploadAttachments={access.canUploadAttachments}
          onCreated={(rootId, root) => {
            void loadPosts();
            openThread(rootId, root);
          }}
        />
      </FramedPage>
    </PersonOpenerContext.Provider>
  );
}
