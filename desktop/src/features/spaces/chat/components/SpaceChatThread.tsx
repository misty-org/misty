import type { MistyPickerSource } from "@/features/file-access";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { Ref, RefObject, UIEventHandler } from "react";
import type { ChatSuggestionsState } from "@/features/spaces/chat/hooks/useChatSuggestions";
import type { MessageEditingState } from "@/features/spaces/chat/hooks/useMessageEditing";
import type { useSpaceChatScope } from "@/features/spaces/chat/hooks/useSpaceChatData";
import type { useSpaceChatMessageActions } from "@/features/spaces/chat/hooks/useSpaceChatMessageActions";
import type { SpaceChatAccess } from "@/features/spaces/chat/hooks/useSpaceChatAccess";
import type { SpaceChatMessagesProps } from "./ChatMessages";
import { ChatMessageList } from "./ChatMessageList";

export interface SpaceChatThreadProps extends Pick<
  SpaceChatMessagesProps,
  | "memberColors"
  | "myRoleIds"
  | "canManageMessages"
  | "firstUnreadId"
  | "channel"
  | "welcome"
  | "selectingMessages"
  | "selectedMessageIds"
  | "onBeginSelectMessages"
  | "onToggleSelectMessage"
> {
  spaceId: string;
  access: SpaceChatAccess;
  scope: ReturnType<typeof useSpaceChatScope>;
  editing: MessageEditingState;
  actions: ReturnType<typeof useSpaceChatMessageActions>;
  suggestions?: ChatSuggestionsState;
  currentUserId: string | undefined;
  error: string;
  setError: (message: string) => void;
  loading: boolean;
  endRef: RefObject<HTMLDivElement | null>;
  scrollRef: Ref<HTMLDivElement>;
  onScroll: UIEventHandler<HTMLDivElement>;
  hasOlderMessages: boolean;
  onJumpToMessage: (messageId: string) => void;
  onOpenPicker: (source: MistyPickerSource) => void;
  onBeginMention: () => void;
  onReply: (messageId: string) => void;
  onDelete: (message: SpaceMessage) => void;
  onReload: () => void;
}

export function SpaceChatThread(props: SpaceChatThreadProps) {
  const { spaceId, access, scope, editing, actions } = props;

  return (
    <ChatMessageList
      error={props.error}
      loading={props.loading}
      messages={scope.messages}
      currentUserId={props.currentUserId}
      isOwner={access.isOwner}
      canWrite={access.canWriteMessages}
      canReact={access.canReact}
      canCreateThreads={access.canCreateThreads}
      editingMessageId={editing.editingMessageId}
      editingText={editing.editingText}
      editSaving={editing.editSaving}
      spaceId={spaceId}
      memberColors={props.memberColors}
      myRoleIds={props.myRoleIds}
      canManageMessages={props.canManageMessages}
      firstUnreadId={props.firstUnreadId}
      channel={props.channel}
      welcome={props.welcome}
      selectingMessages={props.selectingMessages}
      selectedMessageIds={props.selectedMessageIds}
      onBeginSelectMessages={props.onBeginSelectMessages}
      onToggleSelectMessage={props.onToggleSelectMessage}
      onStarter={(starter) => {
        if (starter === "files" || starter === "space") return props.onOpenPicker(starter);
        props.onBeginMention();
      }}
      endRef={props.endRef}
      scrollRef={props.scrollRef}
      onScroll={props.onScroll}
      hasOlderMessages={props.hasOlderMessages}
      onJumpToMessage={props.onJumpToMessage}
      onEditingText={editing.setEditingText}
      onCancelEditing={editing.cancel}
      onSaveEdited={(event, message) => void actions.saveEdited(event, message)}
      onReply={props.onReply}
      onRetry={access.canWriteMessages ? (message) => void actions.retry(message) : undefined}
      onToggleReaction={(message, emoji, reacted) =>
        void actions.toggleReaction(message, emoji, reacted)
      }
      onBeginEditing={editing.begin}
      onDelete={props.onDelete}
      onError={props.setError}
      onReload={props.onReload}
    />
  );
}
