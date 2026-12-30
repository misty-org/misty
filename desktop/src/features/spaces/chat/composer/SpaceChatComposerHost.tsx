import { useEffect, type FormEvent, type RefObject } from "react";
import type { MentionableAgent } from "@misty/work/spaces/message_list";
import type { MistyPickerSource } from "@/features/file-access";
import type { SpaceMember, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useChatSuggestions } from "@/features/spaces/chat/hooks/use_chat_suggestions";
import { useComposerInput } from "@/features/spaces/chat/hooks/use_composer_input";
import type { useSpaceChatTyping } from "@/features/spaces/chat/hooks/use_space_chat_typing";
import { SpaceChatComposer } from "./SpaceChatComposer";
import { useSpaceChatDraft, type SpaceChatDraft } from "./use_space_chat_draft";

export function SpaceChatComposerHost({
  spaceId,
  conversationId,
  currentUserId,
  members,
  agents,
  roles,
  canWrite,
  canUpload,
  typing,
  messages,
  pickerOpen,
  pickerSource,
  onOpenPicker,
  onClosePicker,
  onSubmit,
  onEditLast,
  placeholder,
  beginMentionRef,
  resetKey,
}: {
  spaceId: string;
  conversationId: string;
  currentUserId?: string;
  members: SpaceMember[];
  agents: MentionableAgent[];
  roles: readonly { id: string; name: string; color: string }[];
  canWrite: boolean;
  canUpload: boolean;
  typing: ReturnType<typeof useSpaceChatTyping>;
  messages: SpaceMessage[];
  pickerOpen: boolean;
  pickerSource: MistyPickerSource;
  onOpenPicker: (source: MistyPickerSource) => void;
  onClosePicker: () => void;
  onSubmit: (event: FormEvent, draft: SpaceChatDraft) => void;
  onEditLast: () => void;
  placeholder: string;
  beginMentionRef: RefObject<(() => void) | null>;
  resetKey: string;
}) {
  const draft = useSpaceChatDraft(spaceId, conversationId);
  const suggestions = useChatSuggestions({
    spaceId,
    members,
    agents,
    currentUserId,
    roles,
  });
  const input = useComposerInput({
    draft,
    suggestions,
    canWriteMessages: canWrite,
    canUploadAttachments: canUpload,
    openPicker: onOpenPicker,
  });
  beginMentionRef.current = input.beginMention;
  const closeSuggestions = suggestions.setOpen;
  useEffect(() => {
    closeSuggestions(false);
  }, [closeSuggestions, resetKey]);
  return (
    <SpaceChatComposer
      spaceId={spaceId}
      canWrite={canWrite}
      canUpload={canUpload}
      isConversation={Boolean(conversationId)}
      draft={draft}
      suggestions={suggestions}
      input={input}
      typing={typing}
      messages={messages}
      pickerOpen={pickerOpen}
      pickerSource={pickerSource}
      onOpenPicker={onOpenPicker}
      onClosePicker={onClosePicker}
      onSubmit={(event) => onSubmit(event, draft)}
      onEditLast={onEditLast}
      placeholder={placeholder}
    />
  );
}
