import { Fragment, useMemo, useState, type FormEvent } from "react";
import type {
  MessageAttachment,
  SpaceMember,
  SpaceMessage,
  SpaceMessageArtifact,
  SpaceThread,
} from "@/features/spaces/api/dto/entities";
import type { MentionableAgent } from "@misty/work/spaces/messageList";
import type { MistyPickerSource } from "@/features/file-access";
import {
  Button,
  ChannelDivider,
  Checkbox,
  composerDockClass,
  composerScrollClass,
  Label,
  notify,
  PaneLoading,
  Text,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import {
  buildChatDisplayRows,
  memberOutlineFor,
  useMemberAvatarUrls,
  useMemberOutlines,
} from "./ChatDisplay";
import { DeleteMessageDialog } from "./ChatMessages";
import { spansToText } from "./messageText";
import { useChatScroll } from "@/shared/hooks/useChatScroll";
import { useSpaceChatDraft } from "@/features/spaces/chat/composer/useSpaceChatDraft";
import { SpaceChatComposer } from "@/features/spaces/chat/composer/SpaceChatComposer";
import { useChatSuggestions } from "@/features/spaces/chat/hooks/useChatSuggestions";
import { useComposerInput } from "@/features/spaces/chat/hooks/useComposerInput";
import type { useSpaceChatTyping } from "@/features/spaces/chat/hooks/useSpaceChatTyping";
import { useUserStore } from "@/features/account/core";
import { ThreadMessageRow } from "./ThreadMessageRow";
export { ChatThreadHeader } from "./ChatThreadHeader";

const longDate = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  month: "long",
  day: "numeric",
  year: "numeric",
});

export type ThreadSendPayload =
  | string
  | {
      text: string;
      attachments?: MessageAttachment[];
      artifacts?: SpaceMessageArtifact[];
      alsoSendToChannel?: boolean;
    };

function ChatThreadReplyComposer({
  spaceId,
  conversationId,
  threadId,
  channelName,
  isPrivate,
  currentUserId,
  members,
  agents,
  roles,
  canWrite,
  canUpload,
  replies,
  typingLabel,
  onTypingInput,
  onStopTyping,
  onSend,
  onEditLast,
}: {
  spaceId: string;
  conversationId: string;
  threadId: string;
  channelName: string;
  isPrivate: boolean;
  currentUserId?: string;
  members: SpaceMember[];
  agents: MentionableAgent[];
  roles: readonly { id: string; name: string; color: string }[];
  canWrite: boolean;
  canUpload: boolean;
  replies: SpaceMessage[];
  typingLabel: string;
  onTypingInput: (text: string) => void;
  onStopTyping: () => void;
  onSend(payload: ThreadSendPayload): Promise<void>;
  onEditLast?: () => void;
}) {
  const draft = useSpaceChatDraft(spaceId, `thread:${threadId}`, conversationId);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [pickerSource, setPickerSource] = useState<MistyPickerSource>("files");
  const [alsoSendToChannel, setAlsoSendToChannel] = useState(false);
  const suggestions = useChatSuggestions({
    spaceId,
    members,
    agents,
    currentUserId,
    roles,
  });
  const openPicker = (source: MistyPickerSource) => {
    setPickerSource(source);
    setPickerOpen(true);
  };
  const input = useComposerInput({
    draft,
    suggestions,
    canWriteMessages: canWrite,
    canUploadAttachments: canUpload,
    openPicker,
  });
  const typingAdapter: ReturnType<typeof useSpaceChatTyping> = {
    label: typingLabel,
    names: [],
    onTextInput: onTypingInput,
    stop: onStopTyping,
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (draft.isEmpty || draft.attachmentUploading) return;
    const text = draft.text;
    const attachments = draft.pendingAttachments;
    const artifacts = draft.selectedArtifacts;
    const mirror = !isPrivate && alsoSendToChannel;
    draft.reset();
    setAlsoSendToChannel(false);
    onStopTyping();
    if (attachments.length === 0 && artifacts.length === 0 && !mirror) {
      void onSend(text);
    } else {
      void onSend({ text, attachments, artifacts, alsoSendToChannel: mirror });
    }
  };
  return (
    <div className="flex flex-col">
      {!isPrivate ? (
        <div className="flex items-center gap-2 px-4 pt-1.5">
          <Checkbox
            id={`also-send-${threadId}`}
            checked={alsoSendToChannel}
            onCheckedChange={(value) => setAlsoSendToChannel(value === true)}
          />
          <Label htmlFor={`also-send-${threadId}`} className="cursor-pointer">
            <Text size="meta" tone="muted">
              {`Also send to ${channelName}`}
            </Text>
          </Label>
        </div>
      ) : null}
      <SpaceChatComposer
        spaceId={spaceId}
        conversationId={conversationId}
        threadRootId={threadId}
        canWrite={canWrite}
        canUpload={canUpload}
        isConversation={Boolean(conversationId)}
        draft={draft}
        suggestions={suggestions}
        input={input}
        typing={typingAdapter}
        messages={replies}
        pickerOpen={pickerOpen}
        pickerSource={pickerSource}
        onOpenPicker={openPicker}
        onClosePicker={() => setPickerOpen(false)}
        onSubmit={submit}
        onEditLast={onEditLast}
        placeholder={`Reply in ${channelName}`}
        inputLabel="Reply"
        inputRole={suggestions.open ? "combobox" : "textbox"}
        sendLabel="Send reply"
      />
    </div>
  );
}

export function ChatThreadColumn({
  spaceId,
  conversationId = "",
  threadId,
  thread,
  root,
  replies,
  loading,
  loadingOlder,
  hasOlder,
  error,
  canWrite,
  canUpload = true,
  canReact = true,
  canManageMessages = false,
  canManageThreads = false,
  isOwner = false,
  typingLabel,
  channelName,
  currentUserId,
  members = [],
  agents = [],
  roles = [],
  myRoleIds,
  memberColors,
  onTypingInput,
  onStopTyping,
  onLoadOlder,
  onSend,
  onRetry,
  onUpdateReply,
  onDeleteReply,
  onToggleReaction,
  onThreadUpdated,
}: {
  spaceId: string;
  conversationId?: string;
  threadId: string;
  thread?: SpaceThread;
  root: SpaceMessage | undefined;
  replies: SpaceMessage[];
  loading: boolean;
  loadingOlder: boolean;
  hasOlder: boolean;
  error: string;
  canWrite: boolean;
  canUpload?: boolean;
  canReact?: boolean;
  canManageMessages?: boolean;
  canManageThreads?: boolean;
  isOwner?: boolean;
  typingLabel: string;
  channelName: string;
  currentUserId?: string;
  members?: SpaceMember[];
  agents?: MentionableAgent[];
  roles?: readonly { id: string; name: string; color: string }[];
  myRoleIds?: string[];
  memberColors?: Map<string, string>;
  onTypingInput: (text: string) => void;
  onStopTyping: () => void;
  onLoadOlder: () => Promise<boolean>;
  onSend(payload: ThreadSendPayload): Promise<void>;
  onRetry?: (message: SpaceMessage) => void;
  onUpdateReply?: (message: SpaceMessage, nextText: string) => Promise<SpaceMessage>;
  onDeleteReply?: (message: SpaceMessage) => Promise<void>;
  onToggleReaction?: (message: SpaceMessage, emoji: string, reacted: boolean) => Promise<void>;
  onThreadUpdated?: (next: SpaceThread) => void;
}) {
  const accountUserId = useUserStore((state) => state.me?.id || state.accountId);
  const viewerUserId = currentUserId ?? accountUserId;
  const everyone = useMemo(() => (root ? [root, ...replies] : replies), [root, replies]);
  const avatars = useMemberAvatarUrls(spaceId, everyone);
  const outlines = useMemberOutlines(spaceId, everyone);
  const rows = useMemo(() => buildChatDisplayRows(everyone), [everyone]);
  const replyRows = root ? rows.slice(1) : rows;
  const [editingId, setEditingId] = useState("");
  const [editingText, setEditingText] = useState("");
  const [editSaving, setEditSaving] = useState(false);
  const [deletingMessage, setDeletingMessage] = useState<SpaceMessage | null>(null);

  const scroll = useChatScroll({
    memoryKey: `thread:${spaceId}:${threadId}`,
    ready: !loading,
    size: everyone.length,
    loadOlder: hasOlder ? onLoadOlder : undefined,
  });

  const beginEdit = (message: SpaceMessage) => {
    setEditingId(message.id);
    setEditingText(spansToText(message.content));
  };
  const cancelEdit = () => {
    setEditingId("");
    setEditingText("");
  };
  const saveEdit = async (message: SpaceMessage) => {
    if (!onUpdateReply || editSaving || !editingText.trim()) return;
    setEditSaving(true);
    try {
      await onUpdateReply(message, editingText);
      cancelEdit();
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not save your edit.",
        tone: "error",
      });
    } finally {
      setEditSaving(false);
    }
  };

  const threadState = thread?.state ?? "open";
  const isClosed = threadState === "closed" || threadState === "locked";
  const canReopen =
    threadState === "locked"
      ? isOwner || canManageThreads
      : isOwner ||
        canManageThreads ||
        Boolean(viewerUserId && root?.sender_user_id === viewerUserId);

  const reopenThread = async () => {
    try {
      const res = await spacesAPI.updateThread(spaceId, threadId, { state: "open" });
      onThreadUpdated?.(res.thread);
      notify({ message: "Thread reopened." });
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not reopen this thread.",
        tone: "error",
      });
    }
  };

  const renderMessage = (message: SpaceMessage, grouped: boolean) => (
    <ThreadMessageRow
      key={message.id}
      spaceId={spaceId}
      message={message}
      grouped={grouped}
      viewerUserId={viewerUserId}
      avatarUrl={message.origin?.author_avatar_url || avatars.get(message.sender_user_id)}
      avatarOutline={memberOutlineFor(outlines, message)}
      color={memberColors?.get(message.sender_user_id)}
      myRoleIds={myRoleIds}
      canWrite={canWrite && !isClosed}
      canReact={canReact && !isClosed}
      canManageMessages={canManageMessages}
      isOwner={isOwner}
      editing={editingId === message.id}
      editingText={editingText}
      editSaving={editSaving}
      onBeginEdit={beginEdit}
      onEditTextChange={setEditingText}
      onSaveEdit={(target) => void saveEdit(target)}
      onCancelEdit={cancelEdit}
      onToggleReaction={
        onToggleReaction
          ? (target, emoji, reacted) =>
              void onToggleReaction(target, emoji, reacted).catch((err) =>
                notify({
                  message: err instanceof Error ? err.message : "Could not update reaction.",
                  tone: "error",
                }),
              )
          : undefined
      }
      onDelete={onDeleteReply ? (target) => setDeletingMessage(target) : undefined}
      onRetry={onRetry}
    />
  );

  const replyCount = root ? (root.reply_count ?? replies.length) : 0;
  return (
    <section aria-label="Thread" className="flex min-h-0 flex-1 flex-col">
      <div
        ref={scroll.scrollRef}
        onScroll={scroll.onScroll}
        className={`misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto pt-4 [overflow-anchor:none] ${composerScrollClass}`}
      >
        {root ? (
          <>
            <div className="px-4">
              <ChannelDivider label={longDate.format(new Date(root.created_at))} kind="date" />
            </div>
            {renderMessage(root, false)}
            <div className="px-4">
              <ChannelDivider label={replyCount === 1 ? "1 reply" : `${replyCount} replies`} />
            </div>
          </>
        ) : (
          <Text as="p" size="control" tone="muted" wrap className="m-0 px-4">
            This message is no longer here.
          </Text>
        )}
        {loadingOlder ? <PaneLoading label="Loading older replies" inline /> : null}
        {loading && replies.length === 0 ? <PaneLoading label="Loading replies" inline /> : null}
        {replyRows.map(({ message, compact, dateLabel }, index) => (
          <Fragment key={message.id}>
            {dateLabel && (root || index > 0) ? (
              <div className="px-4">
                <ChannelDivider label={longDate.format(new Date(message.created_at))} kind="date" />
              </div>
            ) : null}
            {renderMessage(message, compact && index > 0)}
          </Fragment>
        ))}
        {error && !loading ? (
          <Text as="p" size="control" tone="failed" wrap className="m-0 px-4 pt-2">
            {error}
          </Text>
        ) : null}
      </div>
      {isClosed && root ? (
        <div className={composerDockClass}>
          <div className="flex items-center justify-center gap-3 py-3">
            <Text size="control" tone="muted">
              {threadState === "locked" ? "This thread is locked." : "This thread is closed."}
            </Text>
            {canReopen ? (
              <Button type="button" variant="secondary" onClick={() => void reopenThread()}>
                {threadState === "locked" ? "Unlock" : "Reopen"}
              </Button>
            ) : null}
          </div>
        </div>
      ) : canWrite && root ? (
        <ChatThreadReplyComposer
          spaceId={spaceId}
          conversationId={conversationId}
          threadId={threadId}
          channelName={channelName}
          isPrivate={Boolean(thread?.is_private)}
          currentUserId={viewerUserId}
          members={members}
          agents={agents}
          roles={roles}
          canWrite={canWrite}
          canUpload={canUpload}
          replies={replies}
          typingLabel={typingLabel}
          onTypingInput={onTypingInput}
          onStopTyping={onStopTyping}
          onSend={onSend}
          onEditLast={() => {
            const mine = [...replies]
              .reverse()
              .find(
                (message) =>
                  message.sender_kind === "person" &&
                  message.sender_user_id === viewerUserId &&
                  !message.local_delivery_state,
              );
            if (mine) beginEdit(mine);
          }}
        />
      ) : null}

      <DeleteMessageDialog
        open={Boolean(deletingMessage)}
        onOpenChange={(open) => {
          if (!open) setDeletingMessage(null);
        }}
        onConfirm={() => {
          if (!deletingMessage || !onDeleteReply) return;
          const target = deletingMessage;
          setDeletingMessage(null);
          void onDeleteReply(target).catch((err) =>
            notify({
              message: err instanceof Error ? err.message : "Could not delete this message.",
              tone: "error",
            }),
          );
        }}
      />
    </section>
  );
}
