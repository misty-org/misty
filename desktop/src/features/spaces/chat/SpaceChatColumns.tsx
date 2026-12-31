import type { FramedPageColumn } from "@misty-ui/desktop";
import type {
  Space,
  SpaceConversation,
  SpaceMember,
  SpaceMessage,
} from "@/features/spaces/api/dto/entities";
import type { MentionableAgent } from "@misty/work/spaces/messageList";
import { withoutBlocked } from "@/features/spaces/members/blocks";
import { ChatThreadColumn, ChatThreadHeader } from "./components/ChatThreadColumn";
import { ChatThreadMembersPopover } from "./components/ChatThreadMembersPopover";
import { ChatThreadsListHeader, ChatThreadsListPanel } from "./components/ChatThreadsListPanel";
import { ChatSearchHeader, ChatSearchPanel } from "./components/ChatSearchPanel";
import type { useSpaceThread } from "./hooks/useSpaceThread";
import type { useSpaceChatTyping } from "./hooks/useSpaceChatTyping";

export function buildSpaceChatSideColumns(props: {
  spaceId: string;
  conversationId: string;
  space?: Space;
  conversations: SpaceConversation[];
  conversation?: SpaceConversation;
  shownName: string;
  isDirect: boolean;
  currentUserId?: string;
  members: SpaceMember[];
  blocked: ReadonlySet<string>;
  agents: MentionableAgent[];
  mentionableRoles: readonly { id: string; name: string; color: string }[];
  myRoleIds?: string[];
  memberColors: Map<string, string>;
  messages: SpaceMessage[];
  access: {
    isOwner: boolean;
    canWriteMessages: boolean;
    canCreateThreads: boolean;
    canCreatePrivateThreads: boolean;
    canUploadAttachments: boolean;
    canReact: boolean;
    canManageThreads: boolean;
  };
  canManageMessages: boolean;
  typing: ReturnType<typeof useSpaceChatTyping>;
  threadRootId: string;
  threadSnapshot?: SpaceMessage;
  threadState: ReturnType<typeof useSpaceThread>;
  threadsListOpen: boolean;
  createThreadOpen: boolean;
  setCreateThreadOpen: (next: boolean) => void;
  searchOpen: boolean;
  searchTab: "messages" | "shared";
  openThread: (rootId: string, root?: SpaceMessage) => void;
  handleCloseThread: () => void;
  openThreadsList: () => void;
  closeThreadsList: () => void;
  closeSearch: () => void;
  setJumpTargetId: (id: string) => void;
}) {
  const { spaceId, conversationId, threadRootId, threadState, access, isDirect, shownName } = props;
  const hasReplies = threadState.replies.length > 0;
  const activeThreadRoot =
    props.messages.find((message) => message.id === threadRootId) ??
    threadState.thread?.root ??
    props.threadSnapshot;
  const canRenameActiveThread =
    access.isOwner ||
    access.canManageThreads ||
    Boolean(props.currentUserId && activeThreadRoot?.sender_user_id === props.currentUserId);

  const threadColumn: FramedPageColumn | null = threadRootId
    ? {
        id: "thread",
        label: "Resize the thread",
        width: 360,
        narrow: "cover",
        touch: "push",
        onClose: props.handleCloseThread,
        header: (
          <ChatThreadHeader
            spaceId={spaceId}
            threadId={threadRootId}
            thread={threadState.thread}
            channelName={shownName}
            canRename={canRenameActiveThread}
            canManage={access.isOwner || access.canManageThreads}
            extraActions={
              threadState.thread?.is_private ? (
                <ChatThreadMembersPopover
                  spaceId={spaceId}
                  threadId={threadRootId}
                  thread={threadState.thread}
                  members={props.members}
                  currentUserId={props.currentUserId}
                  canManage={access.isOwner || access.canManageThreads}
                  onThreadUpdated={threadState.setThread}
                />
              ) : undefined
            }
            onThreadUpdated={threadState.setThread}
            onBackToList={!isDirect ? props.openThreadsList : undefined}
            onClose={props.handleCloseThread}
          />
        ),
        content: (
          <ChatThreadColumn
            spaceId={spaceId}
            conversationId={conversationId}
            threadId={threadRootId}
            thread={threadState.thread}
            root={activeThreadRoot}
            replies={withoutBlocked(threadState.replies, props.blocked)}
            loading={threadState.loading}
            loadingOlder={threadState.loadingOlder}
            hasOlder={threadState.hasOlder}
            error={threadState.error}
            canWrite={access.canWriteMessages && (access.canCreateThreads || hasReplies)}
            canUpload={access.canUploadAttachments}
            canReact={access.canReact}
            canManageMessages={props.canManageMessages}
            canManageThreads={access.canManageThreads}
            isOwner={access.isOwner}
            typingLabel={props.typing.label}
            channelName={shownName}
            currentUserId={props.currentUserId}
            members={props.members}
            agents={props.agents}
            roles={props.mentionableRoles}
            myRoleIds={props.myRoleIds}
            memberColors={props.memberColors}
            onTypingInput={props.typing.onTextInput}
            onStopTyping={props.typing.stop}
            onLoadOlder={threadState.loadOlder}
            onSend={threadState.send}
            onRetry={
              access.canWriteMessages ? (message) => void threadState.retry(message) : undefined
            }
            onUpdateReply={threadState.updateReply}
            onDeleteReply={threadState.deleteReply}
            onToggleReaction={threadState.toggleReaction}
            onThreadUpdated={threadState.setThread}
          />
        ),
      }
    : null;

  const threadsListColumn: FramedPageColumn | null =
    props.threadsListOpen && !isDirect
      ? {
          id: "threads-list",
          label: "Resize the threads list",
          width: 360,
          narrow: "cover",
          touch: "push",
          onClose: props.closeThreadsList,
          header: (
            <ChatThreadsListHeader
              canCreate={access.canCreateThreads && props.conversation?.joined !== false}
              onNewThread={() => props.setCreateThreadOpen(true)}
              onClose={props.closeThreadsList}
            />
          ),
          content: (
            <ChatThreadsListPanel
              spaceId={spaceId}
              conversationId={conversationId}
              channelName={shownName}
              members={props.members}
              currentUserId={props.currentUserId}
              canCreatePrivate={access.canCreatePrivateThreads}
              createOpen={props.createThreadOpen}
              onCreateOpenChange={props.setCreateThreadOpen}
              onOpenThread={(thread) => props.openThread(thread.root.id, thread.root)}
            />
          ),
        }
      : null;

  const searchPanelColumn: FramedPageColumn | null = props.searchOpen
    ? {
        id: "search",
        label: "Resize search results",
        width: 400,
        narrow: "cover",
        touch: "push",
        onClose: props.closeSearch,
        header: (
          <ChatSearchHeader
            spaceId={spaceId}
            conversationId={conversationId}
            onJumpToMessage={props.setJumpTargetId}
            onClose={props.closeSearch}
          />
        ),
        content: (
          <ChatSearchPanel
            spaceId={spaceId}
            conversationId={conversationId}
            generalName={props.space?.general_channel_name || "general"}
            conversations={props.conversations}
            members={props.members}
            initialTab={props.searchTab}
            onJumpToLocalMessage={props.setJumpTargetId}
          />
        ),
      }
    : null;

  return { threadColumn, threadsListColumn, searchPanelColumn };
}
