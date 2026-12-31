import {
  lazy,
  Suspense,
  useEffect,
  useRef,
  useState,
  type ClipboardEvent,
  type FormEvent,
  type KeyboardEvent,
} from "react";
import { File as FileIcon } from "lucide-react";
import {
  ComposerAttachment,
  ComposerDock,
  TypingLine,
  MessageComposer,
  notify,
} from "@misty-ui/desktop";
import type { TimestampStyle } from "@misty/work/spaces/messageFormat";
import type { MistyPickerSource } from "@/features/file-access";
import type { ChatComposerSuggestion } from "@/features/spaces/api/dto/spaceChat";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { SpaceChatDraft } from "./useSpaceChatDraft";
import { useFileDropZone } from "@/shared/hooks/useFileDropZone";
import type { ChatSuggestionsState } from "@/features/spaces/chat/hooks/useChatSuggestions";
import type { useComposerInput } from "@/features/spaces/chat/hooks/useComposerInput";
import type { useSpaceChatTyping } from "@/features/spaces/chat/hooks/useSpaceChatTyping";
import { useGifSearchEnabled } from "@/features/spaces/chat/emoji/GifPickerPanel";
import { useMessageNotices } from "@/shared/lib/messageNotices";
import { ComposerFormatBar, ComposerFormattingPreview } from "./ComposerFormatBar";
import { ComposerSuggestionsPopup } from "./ComposerSuggestions";
import { ComposerDialogs } from "./ComposerDialogs";
import {
  applyLinePrefix,
  applySelectionWrap,
  extractClipboardFiles,
  FORMATTING_PATTERN,
  MAX_MESSAGE_LENGTH,
  PendingAttachmentChip,
  runComposerSlashCommand,
} from "./ComposerHelpers";
import {
  buildComposerAddAction,
  ComposerStatusBanner,
  ComposerTrailingActions,
} from "./ComposerTrailingActions";

const SpaceChatPicker = lazy(() =>
  import("./SpaceChatPicker").then((module) => ({ default: module.SpaceChatPicker })),
);

export function SpaceChatComposer(props: {
  spaceId: string;
  conversationId?: string;
  threadRootId?: string;
  canWrite: boolean;
  canUpload?: boolean;
  isConversation: boolean;
  onStartCall?: () => void;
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
  onSchedule?: (sendAtIso: string) => Promise<void>;
  onEditLast?: () => void;
  placeholder: string;
  inputLabel?: string;
  inputRole?: "combobox" | "textbox";
  sendLabel?: string;
}) {
  const { draft, suggestions } = props;
  const textarea = useRef<HTMLTextAreaElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const [emojiOpen, setEmojiOpen] = useState(false);
  const [scheduleOpen, setScheduleOpen] = useState(false);
  const [scheduleAt, setScheduleAt] = useState<number | null>(null);
  const [timestampOpen, setTimestampOpen] = useState(false);
  const [timestampMs, setTimestampMs] = useState<number | null>(null);
  const [timestampStyle, setTimestampStyle] = useState<TimestampStyle>("f");
  const [pollOpen, setPollOpen] = useState(false);
  const [pollInitialQuestion, setPollInitialQuestion] = useState("");
  const [eventOpen, setEventOpen] = useState(false);
  const [remindOpen, setRemindOpen] = useState(false);
  const [remindAt, setRemindAt] = useState<number | null>(null);
  const [remindNote, setRemindNote] = useState("");
  const [selection, setSelection] = useState<{ start: number; end: number }>({ start: 0, end: 0 });
  const [previewDismissed, setPreviewDismissed] = useState(false);
  const gifEnabled = useGifSearchEnabled(emojiOpen);
  const pendingAutoSubmit = useRef<string | null>(null);
  const notices = useMessageNotices((state) => state.value);

  useEffect(() => {
    if (pendingAutoSubmit.current && draft.text === pendingAutoSubmit.current) {
      pendingAutoSubmit.current = null;
      form.current?.requestSubmit();
    }
  }, [draft.text]);

  const focusEnd = () =>
    requestAnimationFrame(() => {
      const area = textarea.current;
      if (!area) return;
      area.focus();
      area.setSelectionRange(area.value.length, area.value.length);
    });

  const replyTo = props.messages.find((item) => item.id === draft.replyToMessageId);
  const remindTarget =
    replyTo ?? [...props.messages].reverse().find((item) => !item.local_delivery_state);
  const hasSelection = props.canWrite && selection.end > selection.start;
  const hasFormatting = Boolean(draft.text.trim()) && FORMATTING_PATTERN.test(draft.text);

  const wrapSelection = (before: string, after = before, placeholder = "text") => {
    const res = applySelectionWrap(
      textarea.current,
      selection,
      draft.text,
      before,
      after,
      placeholder,
    );
    draft.setText(res.next);
    setSelection({ start: res.start, end: res.end });
    requestAnimationFrame(() => {
      textarea.current?.focus();
      textarea.current?.setSelectionRange(res.start, res.end);
    });
  };

  const prefixLines = (prefix: string) => {
    const res = applyLinePrefix(textarea.current, selection, draft.text, prefix);
    draft.setText(res.next);
    requestAnimationFrame(() => {
      textarea.current?.focus();
      textarea.current?.setSelectionRange(res.start, res.end);
    });
  };

  const runSlashCommand = (command: string, rawArgs: string) =>
    runComposerSlashCommand({
      command,
      rawArgs,
      spaceId: props.spaceId,
      conversationId: props.conversationId,
      draft,
      notices,
      remindTarget,
      onStartCall: props.onStartCall,
      hasSchedule: Boolean(props.onSchedule),
      focusEnd,
      openPoll: (q) => {
        setPollInitialQuestion(q);
        setPollOpen(true);
      },
      openTimestamp: () => {
        setTimestampMs(Date.now());
        setTimestampStyle("f");
        setTimestampOpen(true);
      },
      openSchedule: () => {
        setScheduleAt(Date.now() + 60 * 60_000);
        setScheduleOpen(true);
      },
      openRemind: (note) => {
        setRemindAt(Date.now() + 60 * 60_000);
        setRemindNote(note);
        setRemindOpen(true);
      },
    });

  const selectSuggestion = (picked: ChatComposerSuggestion) => {
    if (picked.kind === "command") {
      suggestions.close();
      if (picked.botName) {
        draft.setText(`@${picked.botName} `);
        focusEnd();
        return;
      }
      if (runSlashCommand(picked.id, "")) return;
    }
    props.input.select(picked);
    focusEnd();
  };

  const listed = suggestions.open && suggestions.suggestions.length > 0;
  const formatShortcuts: Record<string, string> = { b: "**", i: "*", u: "__", e: "`" };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;
    if ((event.metaKey || event.ctrlKey) && !event.altKey) {
      const marker = formatShortcuts[event.key.toLowerCase()];
      if (marker) {
        event.preventDefault();
        wrapSelection(marker);
        return;
      }
    }
    if (listed) {
      const count = suggestions.suggestions.length;
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        suggestions.setActiveIndex(
          (cur) => (cur + (event.key === "ArrowDown" ? 1 : -1) + count) % count,
        );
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
        if (picked) selectSuggestion(picked);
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
      const slashMatch = draft.text.trim().match(/^\/([a-z0-9_-]+)(?:\s+([\s\S]*))?$/i);
      if (slashMatch && !event.repeat && runSlashCommand(slashMatch[1] ?? "", slashMatch[2] ?? ""))
        return;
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
  const onPaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    if (!canUpload || noSlots || draft.attachmentUploading) return;
    const files = extractClipboardFiles(event.clipboardData);
    if (files.length === 0) return;
    event.preventDefault();
    void draft.attachFiles(files).catch((error) => {
      notify({
        message: error instanceof Error ? error.message : "Could not attach pasted file.",
        tone: "error",
      });
    });
  };

  const add = buildComposerAddAction({
    canUpload,
    noSlots,
    hasSchedule: Boolean(props.onSchedule),
    isThread: Boolean(props.threadRootId),
    isEmpty: draft.isEmpty,
    uploading: draft.attachmentUploading,
    onOpenPicker: props.onOpenPicker,
    onOpenSchedule: () => {
      setScheduleAt(Date.now() + 60 * 60_000);
      setScheduleOpen(true);
    },
    onOpenPoll: () => {
      setPollInitialQuestion("");
      setPollOpen(true);
    },
    onOpenEvent: () => setEventOpen(true),
    onOpenTimestamp: () => {
      setTimestampMs(Date.now());
      setTimestampStyle("f");
      setTimestampOpen(true);
    },
  });
  const hasAttachments = draft.pendingAttachments.length > 0 || draft.selectedArtifacts.length > 0;
  const popup = listed ? (
    <ComposerSuggestionsPopup
      suggestions={suggestions.suggestions}
      activeIndex={suggestions.activeIndex}
      onHoverIndex={suggestions.setActiveIndex}
      onSelect={selectSuggestion}
    />
  ) : null;

  return (
    <ComposerDock aria-label="Message composer">
      <TypingLine label={props.typing.label || undefined} />
      {hasSelection ? (
        <ComposerFormatBar onWrap={wrapSelection} onPrefixLines={prefixLines} />
      ) : null}
      {hasFormatting ? (
        <ComposerFormattingPreview
          spaceId={props.spaceId}
          text={draft.text}
          dismissed={previewDismissed}
          onDismissedChange={setPreviewDismissed}
        />
      ) : null}
      <form
        ref={form}
        onSubmit={(event) => {
          props.typing.stop();
          const slashMatch = draft.text.trim().match(/^\/([a-z0-9_-]+)(?:\s+([\s\S]*))?$/i);
          if (slashMatch && runSlashCommand(slashMatch[1] ?? "", slashMatch[2] ?? "")) {
            event.preventDefault();
            return;
          }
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
            role: props.inputRole ?? "combobox",
            "aria-label":
              props.inputLabel ??
              (props.isConversation ? "Message this channel" : "Message this Space"),
            "aria-autocomplete": "list",
            "aria-expanded": listed,
            maxLength: MAX_MESSAGE_LENGTH,
            disabled: !props.canWrite,
            value: draft.text,
            placeholder: props.canWrite
              ? props.placeholder
              : "You can't send messages in this channel.",
            onChange: (event) => {
              const nextValue = event.target.value;
              if (/(^|\s)@time\s$/i.test(nextValue)) {
                draft.setText(nextValue.replace(/(^|\s)@time\s$/i, "$1"));
                setTimestampMs(Date.now());
                setTimestampStyle("f");
                setTimestampOpen(true);
                return;
              }
              props.input.onChange(nextValue);
              props.typing.onTextInput(nextValue);
            },
            onKeyDown,
            onPaste,
            onSelect: (e) =>
              setSelection({
                start: e.currentTarget.selectionStart,
                end: e.currentTarget.selectionEnd,
              }),
            onKeyUp: (e) =>
              setSelection({
                start: e.currentTarget.selectionStart,
                end: e.currentTarget.selectionEnd,
              }),
            onMouseUp: (e) =>
              setSelection({
                start: e.currentTarget.selectionStart,
                end: e.currentTarget.selectionEnd,
              }),
            onBlur: () => setSelection({ start: 0, end: 0 }),
          }}
          status={<ComposerStatusBanner replyTo={replyTo} draft={draft} />}
          context={
            hasAttachments ? (
              <>
                {draft.pendingAttachments.map((attachment) => (
                  <PendingAttachmentChip
                    key={attachment.id}
                    spaceId={props.spaceId}
                    attachment={attachment}
                    localPreviewUrl={draft.attachmentPreviews?.[attachment.id]}
                    onUpdate={(patch) =>
                      void draft.updateAttachment(attachment.id, patch).catch((error) => {
                        notify({
                          message:
                            error instanceof Error ? error.message : "Could not update attachment.",
                          tone: "error",
                        });
                      })
                    }
                    onRemove={() => draft.removeAttachment(attachment)}
                  />
                ))}
                {draft.selectedArtifacts.map((artifact) => (
                  <ComposerAttachment
                    key={artifact.id}
                    icon={FileIcon}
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
              <ComposerTrailingActions
                spaceId={props.spaceId}
                conversationId={props.conversationId}
                draft={draft}
                remaining={remaining}
                canUpload={canUpload}
                noSlots={noSlots}
                emojiOpen={emojiOpen}
                setEmojiOpen={setEmojiOpen}
                gifEnabled={gifEnabled}
                textareaRef={textarea}
                pendingAutoSubmit={pendingAutoSubmit}
                sendLabel={props.sendLabel}
              />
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
      <ComposerDialogs
        spaceId={props.spaceId}
        conversationId={props.conversationId}
        threadRootId={props.threadRootId}
        remindTarget={remindTarget}
        onSchedule={props.onSchedule}
        scheduleOpen={scheduleOpen}
        setScheduleOpen={setScheduleOpen}
        scheduleAt={scheduleAt}
        setScheduleAt={setScheduleAt}
        pollOpen={pollOpen}
        setPollOpen={setPollOpen}
        pollInitialQuestion={pollInitialQuestion}
        eventOpen={eventOpen}
        setEventOpen={setEventOpen}
        remindOpen={remindOpen}
        setRemindOpen={setRemindOpen}
        remindAt={remindAt}
        setRemindAt={setRemindAt}
        remindNote={remindNote}
        setRemindNote={setRemindNote}
        timestampOpen={timestampOpen}
        setTimestampOpen={setTimestampOpen}
        timestampMs={timestampMs}
        setTimestampMs={setTimestampMs}
        timestampStyle={timestampStyle}
        setTimestampStyle={setTimestampStyle}
        onInsertTimestamp={(token) => {
          draft.setText(
            (current) => `${current}${current && !current.endsWith(" ") ? " " : ""}${token} `,
          );
          focusEnd();
        }}
      />
    </ComposerDock>
  );
}
