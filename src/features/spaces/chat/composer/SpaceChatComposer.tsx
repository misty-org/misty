import {
  TeamRequestActions,
  type TeamComposerContext,
} from "@/features/spaces/chat/composer/TeamRequestActions";
import { lazy, Suspense, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { File, Paperclip, Plus, Reply, Smile, X } from "lucide-react";
import {
  type ActionBarItem,
  ComposerAttachment,
  ComposerDock,
  ComposerStatusRow,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  TypingLine,
  MenuItem,
  MessageComposer,
  MessageComposerSend,
  RoleDot,
  SuggestionItem,
  SuggestionList,
  Text,
  spaceIcons,
} from "@misty/ui";
import type { MistyPickerSource } from "@/features/files";
import { AgentMark } from "@/features/agents";
import type { ChatComposerSuggestion } from "@/features/spaces/api/dto/space_chat";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { SpaceChatDraft } from "./use_space_chat_draft";
import { useFileDropZone } from "@/shared/hooks/use_file_drop_zone";
import type { ChatSuggestionsState } from "@/features/spaces/chat/hooks/use_chat_suggestions";
import type { useComposerInput } from "@/features/spaces/chat/hooks/use_composer_input";
import type { useSpaceChatTyping } from "@/features/spaces/chat/hooks/use_space_chat_typing";
import { insertEmoji } from "@/features/spaces/chat/emoji/insert_emoji";
import { ChatEmojiPicker } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import { messageReplyPreviewText } from "@/features/spaces/chat/components/message_text";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";

const SpaceChatPicker = lazy(() =>
  import("./SpaceChatPicker").then((module) => ({ default: module.SpaceChatPicker })),
);

const MAX_MESSAGE_LENGTH = 3000;

const groupTitles: Record<ChatComposerSuggestion["kind"], string> = {
  member: "Members",
  role: "Roles",
  agent: "Agents",
};

export function SpaceChatComposer(props: {
  spaceId: string;
  team?: TeamComposerContext;
  canWrite: boolean;
  canUpload?: boolean;
  isConversation: boolean;
  draft: SpaceChatDraft;
  suggestions: ChatSuggestionsState;
  input: ReturnType<typeof useComposerInput>;
  typing: ReturnType<typeof useSpaceChatTyping>;
  messages: SpaceMessage[];
  pickerOpen: boolean;
  pickerSource: MistyPickerSource;
  onOpenPicker(source: MistyPickerSource): void;
  onClosePicker(): void;
  onSubmit(event: FormEvent): void;
  onEditLast?: () => void;
  placeholder: string;
}) {
  const { draft, suggestions } = props;
  const textarea = useRef<HTMLTextAreaElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const [emojiOpen, setEmojiOpen] = useState(false);
  const focusEnd = () =>
    requestAnimationFrame(() => {
      const area = textarea.current;
      if (!area) return;
      area.focus();
      area.setSelectionRange(area.value.length, area.value.length);
    });
  const replyTo = props.messages.find((item) => item.id === draft.replyToMessageId);
  const listed = suggestions.open && suggestions.suggestions.length > 0;
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;
    if (listed) {
      const count = suggestions.suggestions.length;
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const step = event.key === "ArrowDown" ? 1 : -1;
        suggestions.setActiveIndex((current) => (current + step + count) % count);
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        suggestions.setOpen(false);
        return;
      }
      if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey) {
        event.preventDefault();
        const picked = suggestions.suggestions[suggestions.activeIndex];
        if (picked) {
          props.input.select(picked);
          focusEnd();
        }
        return;
      }
    }
    if (event.key === "Escape" && !event.shiftKey && draft.replyToMessageId) {
      event.preventDefault();
      draft.setReplyToMessageId("");
      return;
    }
    if (
      event.key === "ArrowUp" &&
      !draft.text &&
      !event.shiftKey &&
      !event.altKey &&
      !event.metaKey &&
      !event.ctrlKey
    ) {
      if (props.onEditLast) {
        event.preventDefault();
        props.onEditLast();
      }
      return;
    }
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      if (
        !event.repeat &&
        !draft.isEmpty &&
        !draft.attachmentUploading &&
        draft.text.length <= MAX_MESSAGE_LENGTH
      )
        form.current?.requestSubmit();
    }
  };
  const remaining = MAX_MESSAGE_LENGTH - draft.text.length;
  const noSlots = draft.attachmentSlotsLeft === 0;
  const canUpload = props.canWrite && (props.canUpload ?? true);
  const dropZone = useFileDropZone<HTMLDivElement>((files) => void draft.attachFiles(files), {
    disabled: !canUpload || noSlots || draft.attachmentUploading,
  });
  const addRows = (
    <>
      {canUpload ? (
        <MenuItem
          icon={Paperclip}
          label="Upload file"
          disabled={noSlots}
          onSelect={() => props.onOpenPicker("files")}
        />
      ) : null}
      <MenuItem
        icon={spaceIcons.artifacts}
        label="Add from artifacts"
        disabled={noSlots}
        onSelect={() => props.onOpenPicker("space")}
      />
    </>
  );
  const add: ActionBarItem = {
    id: "add",
    icon: Plus,
    label: "Add to message",
    priority: 3,
    disabled: draft.attachmentUploading,
    render: () => (
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="Add to message" disabled={draft.attachmentUploading}>
            <Plus />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" side="top">
          {addRows}
        </DropdownMenuContent>
      </DropdownMenu>
    ),
    menu: addRows,
  };
  const hasAttachments = draft.pendingAttachments.length > 0 || draft.selectedArtifacts.length > 0;
  let lastKind = "";
  const popup = listed ? (
    <SuggestionList
      aria-label="Suggestions"
      className="absolute -right-3 bottom-full -left-3 z-[var(--stack-overlay)] mb-4 max-h-70 overflow-y-auto"
    >
      {suggestions.suggestions.map((suggestion, index) => {
        const heading = suggestion.kind !== lastKind ? groupTitles[suggestion.kind] : "";
        lastKind = suggestion.kind;
        return (
          <div key={`${suggestion.kind}:${suggestion.id}`} role="presentation">
            {heading ? (
              <Text as="div" size="caption" weight="medium" tone="muted" className="px-2 pt-2 pb-1">
                {heading}
              </Text>
            ) : null}
            <SuggestionItem
              selected={index === suggestions.activeIndex}
              onPointerEnter={() => suggestions.setActiveIndex(index)}
              onPointerDown={() => {
                props.input.select(suggestion);
                focusEnd();
              }}
              icon={
                suggestion.kind === "member" ? (
                  <ChatAvatar id={suggestion.id} name={suggestion.label} size="xs" />
                ) : suggestion.kind === "agent" ? (
                  <AgentMark agentId={suggestion.id} />
                ) : (
                  <RoleDot color={suggestion.color} />
                )
              }
              label={suggestion.kind === "role" ? `@${suggestion.label}` : suggestion.label}
              detail={suggestion.detail}
            />
          </div>
        );
      })}
    </SuggestionList>
  ) : null;
  return (
    <ComposerDock aria-label="Message composer">
      <TypingLine label={props.typing.label || undefined} />
      <TeamRequestActions context={props.team} text={draft.text} />
      <form
        ref={form}
        onSubmit={(event) => {
          props.typing.stop();
          props.onSubmit(event);
        }}
      >
        <MessageComposer
          ref={dropZone.ref}
          variant="dock"
          dragging={dropZone.dragging}
          {...dropZone.handlers}
          inputRef={textarea}
          inputProps={{
            role: "combobox",
            "aria-label": props.isConversation ? "Message this channel" : "Message this Space",
            "aria-autocomplete": "list",
            "aria-expanded": listed,
            maxLength: MAX_MESSAGE_LENGTH,
            disabled: !props.canWrite,
            value: draft.text,
            placeholder: props.canWrite
              ? props.placeholder
              : "You can't send messages in this channel.",
            onChange: (event) => {
              props.input.onChange(event.target.value);
              props.typing.onTextInput(event.target.value);
            },
            onKeyDown,
          }}
          status={
            replyTo ? (
              <ComposerStatusRow
                icon={Reply}
                label="Replying to"
                actions={
                  <IconButton label="Cancel reply" onClick={() => draft.setReplyToMessageId("")}>
                    <X />
                  </IconButton>
                }
              >
                <span>{replyTo.sender_name}</span>
                <Text bare as="span" size="meta" tone="muted" className="ml-2">
                  {messageReplyPreviewText(replyTo) || "Attachment"}
                </Text>
              </ComposerStatusRow>
            ) : undefined
          }
          context={
            hasAttachments ? (
              <>
                {draft.pendingAttachments.map((attachment) => (
                  <ComposerAttachment
                    key={attachment.id}
                    icon={File}
                    name={attachment.display_name}
                    onRemove={() => draft.removeAttachment(attachment)}
                  />
                ))}
                {draft.selectedArtifacts.map((artifact) => (
                  <ComposerAttachment
                    key={artifact.id}
                    icon={File}
                    name={artifact.name ?? "Artifact"}
                    onRemove={() => draft.removeArtifact(artifact.id)}
                  />
                ))}
              </>
            ) : undefined
          }
          overlay={popup}
          items={props.canWrite ? [add] : []}
          end={
            props.canWrite ? (
              <>
                {remaining < MAX_MESSAGE_LENGTH * 0.2 ? (
                  <Text
                    bare
                    size="caption"
                    tone={remaining < 50 ? "danger" : "muted"}
                    className="px-1 tabular-nums"
                    aria-label={
                      remaining < 0 ? "Message is too long" : `${remaining} characters left`
                    }
                  >
                    {remaining}
                  </Text>
                ) : null}
                <ChatEmojiPicker
                  side="top"
                  align="end"
                  open={emojiOpen}
                  onOpenChange={setEmojiOpen}
                  onSelect={(emoji) => {
                    insertEmoji(textarea.current, draft.text, emoji, draft.setText);
                  }}
                >
                  <IconButton label="Emoji" aria-pressed={emojiOpen}>
                    <Smile />
                  </IconButton>
                </ChatEmojiPicker>
                <MessageComposerSend
                  type="submit"
                  label="Send message"
                  disabled={draft.isEmpty || remaining < 0}
                  busy={draft.attachmentUploading}
                />
              </>
            ) : undefined
          }
        />
      </form>
      {props.pickerOpen ? (
        <Suspense fallback={null}>
          <SpaceChatPicker
            spaceId={props.spaceId}
            source={props.pickerSource}
            pendingAttachmentCount={
              draft.pendingAttachments.length + draft.selectedArtifacts.length
            }
            canAttachArtifacts={props.canWrite}
            canUploadAttachments={canUpload}
            onClose={props.onClosePicker}
            onChooseFiles={(paths) => void draft.uploadAttachments(paths)}
            onChooseArtifacts={draft.attachArtifacts}
          />
        </Suspense>
      ) : null}
    </ComposerDock>
  );
}
