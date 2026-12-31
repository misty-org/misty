import { useEffect, type FormEvent, type RefObject } from "react";
import type { MentionableAgent } from "@misty/work/spaces/messageList";
import type { MistyPickerSource } from "@/features/file-access";
import type { SpaceMember, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useChatSuggestions } from "@/features/spaces/chat/hooks/useChatSuggestions";
import { useComposerInput } from "@/features/spaces/chat/hooks/useComposerInput";
import type { useSpaceChatTyping } from "@/features/spaces/chat/hooks/useSpaceChatTyping";
import { SpaceChatComposer } from "./SpaceChatComposer";
import { useSpaceChatDraft, type SpaceChatDraft } from "./useSpaceChatDraft";

export function SpaceChatComposerHost({
  spaceId,
  conversationId,
  currentUserId,
  members,
  agents,
  roles,
  canWrite,
  canUpload,
  canMentionEveryone,
  onStartCall,
  typing,
  messages,
  pickerOpen,
  pickerSource,
  onOpenPicker,
  onClosePicker,
  onSubmit,
  onSchedule,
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
  canMentionEveryone?: boolean;
  onStartCall?: () => void;
  typing: ReturnType<typeof useSpaceChatTyping>;
  messages: SpaceMessage[];
  pickerOpen: boolean;
  pickerSource: MistyPickerSource;
  onOpenPicker: (source: MistyPickerSource) => void;
  onClosePicker: () => void;
  onSubmit: (event: FormEvent, draft: SpaceChatDraft) => void;
  onSchedule?: (sendAtIso: string, draft: SpaceChatDraft) => Promise<void>;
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
    canMentionEveryone,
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
      conversationId={conversationId}
      canWrite={canWrite}
      canUpload={canUpload}
      isConversation={Boolean(conversationId)}
      onStartCall={onStartCall}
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
      onSchedule={onSchedule ? (sendAtIso) => onSchedule(sendAtIso, draft) : undefined}
      onEditLast={onEditLast}
      placeholder={placeholder}
    />
  );
}
