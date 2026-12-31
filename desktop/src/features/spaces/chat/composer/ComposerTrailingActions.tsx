import type { MutableRefObject, RefObject } from "react";
import {
  BarChart3,
  Bell,
  BellOff,
  Calendar,
  CalendarClock,
  Clock,
  Paperclip,
  Plus,
  Reply,
  Smile,
  X,
} from "lucide-react";
import {
  type ActionBarItem,
  Button,
  ComposerStatusRow,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  MessageComposerSend,
  Text,
  spaceIcons,
} from "@misty-ui/desktop";
import { formatStickerMessage } from "@misty/work/spaces/expressionApi";
import { parseSilentMessageText } from "@misty/work/spaces/messageNotices";
import type { MistyPickerSource } from "@/features/file-access";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { SpaceChatDraft } from "./useSpaceChatDraft";
import { insertEmoji } from "@/features/spaces/chat/emoji/insertEmoji";
import { ChatEmojiPicker } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import { GifPickerPanel } from "@/features/spaces/chat/emoji/GifPickerPanel";
import { messageReplyPreviewText } from "@/features/spaces/chat/components/messageText";
import { formatVoiceDuration } from "@/features/spaces/chat/components/VoiceMessagePlayer";
import { VoiceMessageRecorder } from "./VoiceMessageRecorder";
import { MAX_MESSAGE_LENGTH } from "./ComposerHelpers";

export function buildComposerAddAction(opts: {
  canUpload: boolean;
  noSlots: boolean;
  hasSchedule: boolean;
  isThread: boolean;
  isEmpty: boolean;
  uploading: boolean;
  onOpenPicker: (source: MistyPickerSource) => void;
  onOpenSchedule: () => void;
  onOpenPoll: () => void;
  onOpenEvent: () => void;
  onOpenTimestamp: () => void;
}): ActionBarItem {
  const addRows = (
    <>
      {opts.canUpload ? (
        <MenuItem
          icon={Paperclip}
          label="Upload file"
          disabled={opts.noSlots}
          onSelect={() => opts.onOpenPicker("files")}
        />
      ) : null}
      <MenuItem
        icon={spaceIcons.artifacts}
        label="Add from artifacts"
        disabled={opts.noSlots}
        onSelect={() => opts.onOpenPicker("space")}
      />
      {opts.hasSchedule ? (
        <MenuItem
          icon={Clock}
          label="Schedule message"
          disabled={opts.isEmpty || opts.uploading}
          onSelect={opts.onOpenSchedule}
        />
      ) : null}
      <MenuItem icon={BarChart3} label="Create poll" onSelect={opts.onOpenPoll} />
      {!opts.isThread ? (
        <MenuItem icon={Calendar} label="Create event" onSelect={opts.onOpenEvent} />
      ) : null}
      <MenuItem icon={CalendarClock} label="Insert timestamp" onSelect={opts.onOpenTimestamp} />
    </>
  );
  return {
    id: "add",
    icon: Plus,
    label: "Add to message",
    priority: 3,
    disabled: opts.uploading,
    render: () => (
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="Add to message" disabled={opts.uploading}>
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
}

export function ComposerStatusBanner(props: { replyTo?: SpaceMessage; draft: SpaceChatDraft }) {
  const { replyTo, draft } = props;
  if (replyTo) {
    return (
      <ComposerStatusRow
        icon={Reply}
        label="Replying to"
        actions={
          <div className="flex items-center gap-1">
            <Button
              type="button"
              variant="quiet"
              icon={draft.replyNotify ? Bell : BellOff}
              aria-pressed={draft.replyNotify}
              onClick={() => draft.setReplyNotify(!draft.replyNotify)}
            >
              {draft.replyNotify ? "Notify" : "Silent"}
            </Button>
            <IconButton label="Cancel reply" onClick={() => draft.setReplyToMessageId("")}>
              <X />
            </IconButton>
          </div>
        }
      >
        <span>{replyTo.sender_name}</span>
        <Text bare as="span" size="meta" tone="muted" className="ml-2">
          {messageReplyPreviewText(replyTo) || "Attachment"}
        </Text>
      </ComposerStatusRow>
    );
  }
  if (parseSilentMessageText(draft.text).silent) {
    return (
      <ComposerStatusRow icon={BellOff} label="Silent message">
        <Text bare as="span" size="meta" tone="muted">
          No notification will be sent
        </Text>
      </ComposerStatusRow>
    );
  }
  return undefined;
}

export function ComposerTrailingActions(props: {
  spaceId: string;
  conversationId?: string;
  draft: SpaceChatDraft;
  remaining: number;
  canUpload: boolean;
  noSlots: boolean;
  emojiOpen: boolean;
  setEmojiOpen: (next: boolean) => void;
  gifEnabled: boolean;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  pendingAutoSubmit: MutableRefObject<string | null>;
  sendLabel?: string;
}) {
  const { draft, remaining } = props;
  return (
    <>
      {remaining < MAX_MESSAGE_LENGTH * 0.2 ? (
        <Text
          bare
          size="caption"
          tone={remaining < 50 ? "danger" : "muted"}
          className="px-1 tabular-nums"
          aria-label={remaining < 0 ? "Message is too long" : `${remaining} characters left`}
        >
          {remaining}
        </Text>
      ) : null}
      {props.canUpload && !props.noSlots ? (
        <VoiceMessageRecorder
          spaceId={props.spaceId}
          conversationId={props.conversationId}
          disabled={draft.attachmentUploading}
          onRecorded={(attachment, durationMs) => {
            const hadText = Boolean(draft.text.trim());
            const hadAttachments = draft.pendingAttachments.length > 0;
            draft.setPendingAttachments((current) => [...current, attachment]);
            if (!hadText && !hadAttachments) {
              const line = `Voice message (${formatVoiceDuration(durationMs)})`;
              props.pendingAutoSubmit.current = line;
              draft.setText(line);
            }
          }}
        />
      ) : null}
      <ChatEmojiPicker
        spaceId={props.spaceId}
        mode="insert"
        side="top"
        align="end"
        open={props.emojiOpen}
        onOpenChange={props.setEmojiOpen}
        onSelect={(emoji) => {
          insertEmoji(props.textareaRef.current, draft.text, emoji, draft.setText);
        }}
        onPickSticker={(sticker) => {
          const line = formatStickerMessage(sticker);
          if (!draft.text.trim() && draft.pendingAttachments.length === 0) {
            props.pendingAutoSubmit.current = line;
            draft.setText(line);
          } else {
            insertEmoji(props.textareaRef.current, draft.text, line, draft.setText);
          }
        }}
        extraTab={
          props.gifEnabled
            ? {
                id: "gifs",
                label: "GIFs",
                panel: (
                  <GifPickerPanel
                    onPick={(gif) => {
                      props.setEmojiOpen(false);
                      if (!draft.text.trim() && draft.pendingAttachments.length === 0) {
                        props.pendingAutoSubmit.current = gif.url;
                        draft.setText(gif.url);
                      } else {
                        insertEmoji(props.textareaRef.current, draft.text, gif.url, draft.setText);
                      }
                    }}
                  />
                ),
              }
            : undefined
        }
      >
        <IconButton label="Emoji and stickers" aria-pressed={props.emojiOpen}>
          <Smile />
        </IconButton>
      </ChatEmojiPicker>
      <MessageComposerSend
        type="submit"
        label={props.sendLabel ?? "Send message"}
        disabled={draft.isEmpty || remaining < 0}
        busy={draft.attachmentUploading}
      />
    </>
  );
}
