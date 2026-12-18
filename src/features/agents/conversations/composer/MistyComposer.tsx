import {
  composerRequiresModifier,
  composerSubmissionIntentForKey,
  type ComposerSendShortcut,
  type FollowUpBehavior,
  ComposerFollowUp,
  ComposerDraftAttachment,
  ComposerReferenceChip,
  ComposerFileNotice,
  ComposerImageGallery,
  ComposerMenuNote,
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuTrigger,
  MessageComposer,
  MessageComposerSend,
  type ActionBarItem,
} from "@misty/ui";
import { ImagePlus, Plus, ScanLine } from "lucide-react";
import { MAX_CONTEXT_CHIPS } from "./rich_draft_context";
import type { KeyboardEvent, ReactNode, RefObject } from "react";
import { useId, useMemo, useRef, useState } from "react";
import type { AttachmentAccess } from "@/features/agents/channel-threads/attachment_access";
import { useFileDropZone } from "@/shared/hooks/use_file_drop_zone";
import { formatBytes } from "@/shared/lib/format";
import { pickFiles } from "@/shared/lib/file_pick";
import { validateMistyImage } from "./misty_image_values";
import { composerPaste, isPasteAsTextShortcut } from "./composer_paste";
import type { MistyImageAttachment } from "@/features/agents/conversations/state/conversation_types";

import {
  CONTEXT_MIME,
  composerContextRecords,
  encodeContextFragment,
  matchesContextFragment,
  withoutReference,
} from "./controls/context_references";

const referenceNames = {
  thread: "Thread",
  model: "Model",
  mention: "File",
  project: "Project",
  pull: "Request",
};

const ATTACHABLE = "image/jpeg,image/png,image/webp,.pdf,.docx,.txt,.md,.csv,.json";

export function MistyComposer(props: {
  value: string;
  referenceScope?: string;
  onChange: (value: string) => void;
  textareaRef?: RefObject<HTMLTextAreaElement | null>;
  attachments?: MistyImageAttachment[];
  attachmentAccess?: AttachmentAccess;
  maxAttachments?: number;
  foldLargePastes?: boolean;
  onAddFiles?: (files: File[]) => void | Promise<void>;
  onRetryAttachment?: (attachment: MistyImageAttachment) => void | Promise<void>;
  onEditAttachment?: (attachment: MistyImageAttachment, file: File) => Promise<void>;
  onRemoveAttachment?: (attachment: MistyImageAttachment) => void | Promise<void>;
  onSubmit: () => void;
  submitLabel?: string;
  onQueue?: () => void;
  sendShortcut?: ComposerSendShortcut;
  followUpBehavior?: FollowUpBehavior;
  onKeyDown?: (event: KeyboardEvent<HTMLTextAreaElement>) => void;
  onCapture?: () => void;
  addMenuItems?: ReactNode;
  items?: ActionBarItem[];
  end?: ReactNode;
  sendControl?: ReactNode;
  disabled?: boolean;
  sendBlocked?: boolean;
  validationMessage?: string;
  busy?: boolean;
  placeholder?: string;
  popup?: ReactNode;
  attachedChips?: ReactNode;
  roomy?: boolean;
  status?: ReactNode;
  className?: string;
  onError?: (message: string) => void;
}) {
  const localTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const textareaRef = props.textareaRef ?? localTextareaRef;
  const copyScope = useMemo(
    () => (props.referenceScope ? crypto.randomUUID() : undefined),
    [props.referenceScope],
  );
  const references = useMemo(
    () => (copyScope ? composerContextRecords(props.value) : []),
    [copyScope, props.value],
  );
  const pasteAsTextUntil = useRef(0);
  const attachments = props.attachments ?? [];
  const fileNoteId = useId();
  const fileNote = props.attachmentAccess?.menu;
  const access = attachments.length ? props.attachmentAccess : undefined;
  const validationMessage = access?.blocked || props.validationMessage;
  const [preview, setPreview] = useState<MistyImageAttachment>();
  const edit = props.disabled ? undefined : props.onEditAttachment;
  const maxAttachments = props.maxAttachments ?? 0;
  const accept = (files: File[]) => {
    if (props.disabled) return;
    try {
      const noun = files.every((file) => file.type.startsWith("image/")) ? "image" : "file";
      const room = maxAttachments - attachments.length;
      if (room <= 0)
        throw new Error(
          `Misty accepts up to ${maxAttachments} ${noun}${maxAttachments === 1 ? "" : "s"} here.`,
        );
      const selected = files.slice(0, room);
      selected.forEach(validateMistyImage);
      if (selected.length < files.length)
        props.onError?.(`Only the first ${room} ${noun}${room === 1 ? " was" : "s were"} added.`);
      void props
        .onAddFiles?.(selected)
        ?.catch((error: unknown) =>
          props.onError?.(
            error instanceof Error ? error.message : "Misty could not attach this file.",
          ),
        );
    } catch (error) {
      props.onError?.(error instanceof Error ? error.message : "Misty could not attach that file.");
    }
  };
  const dropZone = useFileDropZone<HTMLDivElement>(accept, {
    disabled: props.disabled,
    onError: props.onError,
    area: true,
  });
  const ready = attachments.every((item) => item.state === "ready");
  const canSend =
    !validationMessage &&
    Boolean(props.value.trim() || attachments.some((item) => item.state === "ready"));
  const queue = props.value.trim() && !attachments.length ? props.onQueue : undefined;
  const disabled = Boolean(props.disabled || props.sendBlocked || props.busy || !canSend || !ready);
  const addRows = (
    <>
      <MenuItem
        icon={ImagePlus}
        label="Attach files"
        aria-describedby={fileNote ? fileNoteId : undefined}
        onSelect={() =>
          void pickFiles({
            title: "Attach files",
            accept: ATTACHABLE,
            multiple: maxAttachments > 1,
          }).then((files) => files.length && accept(files))
        }
      />
      {props.onCapture ? (
        <MenuItem
          icon={ScanLine}
          label="Capture part of the screen"
          onSelect={props.onCapture}
          aria-describedby={fileNote ? fileNoteId : undefined}
        />
      ) : null}
      {fileNote && <ComposerMenuNote id={fileNoteId}>{fileNote}</ComposerMenuNote>}
      {props.addMenuItems}
    </>
  );
  const add: ActionBarItem = {
    id: "add",
    icon: Plus,
    label: "Add",
    priority: 100,
    disabled: props.disabled,
    menu: addRows,
    render: () => (
      <DropdownMenu>
        <MenuTrigger label="Add" iconOnly icon={Plus} disabled={props.disabled} />
        <DropdownMenuContent align="start" side="top" data-misty-layer-portal>
          {addRows}
        </DropdownMenuContent>
      </DropdownMenu>
    ),
  };
  return (
    <>
      <MessageComposer
        ref={dropZone.ref}
        variant="dock"
        validationMessage={validationMessage}
        roomy={props.roomy}
        status={
          access?.review ? (
            <>
              <ComposerFileNotice>{access.review}</ComposerFileNotice>
              {props.status}
            </>
          ) : (
            props.status
          )
        }
        dragging={dropZone.dragging}
        className={props.className}
        {...dropZone.handlers}
        data-misty-universal-composer
        inputRef={textareaRef}
        inputProps={{
          "data-global-misty-launcher-input": true,
          value: props.value,
          onChange: (event) => props.onChange(event.target.value),
          onBlur: () => {
            pasteAsTextUntil.current = 0;
          },
          onCopy: (event) => {
            if (!copyScope || props.disabled) return;
            const field = event.currentTarget;
            const text = field.value.slice(field.selectionStart, field.selectionEnd);
            const record = encodeContextFragment(text, copyScope);
            if (!record) return;
            event.clipboardData.setData("text/plain", text);
            try {
              event.clipboardData.setData(CONTEXT_MIME, record);
            } catch {
              // Plain text is still an editable, complete reference.
            }
            event.preventDefault();
          },
          onPaste: (event) => {
            const plain = Date.now() <= pasteAsTextUntil.current;
            pasteAsTextUntil.current = 0;
            if (props.disabled) return;
            if (!plain && copyScope && !event.clipboardData.files?.length) {
              const raw = event.clipboardData.getData(CONTEXT_MIME);
              if (raw) {
                event.preventDefault();
                event.stopPropagation();
                const text = event.clipboardData.getData("text/plain");
                if (!matchesContextFragment(raw, text, copyScope)) {
                  props.onError?.(
                    "This reference changed or belongs to another composer. Use Paste as Plain Text to insert only the visible text.",
                  );
                  return;
                }
                const field = event.currentTarget;
                const caret = field.selectionStart + text.length;
                const next =
                  field.value.slice(0, field.selectionStart) +
                  text +
                  field.value.slice(field.selectionEnd);
                props.onChange(next);
                requestAnimationFrame(() => {
                  if (field === textareaRef.current && field.value === next)
                    field.setSelectionRange(caret, caret);
                });
                return;
              }
            }
            if (!props.onAddFiles) return;
            const paste = composerPaste(
              event.clipboardData,
              attachments.map((file) => file.name),
              maxAttachments - attachments.length,
              plain,
              !!props.foldLargePastes,
            );
            if (!paste.inline) {
              event.preventDefault();
              event.stopPropagation();
            }
            if (paste.files.length) accept(paste.files);
          },
          onKeyDown: (event) => {
            if (event.nativeEvent.isComposing || event.keyCode === 229) return;
            if (event.key === "Enter" && !event.shiftKey && event.repeat) {
              event.preventDefault();
              return;
            }
            if (isPasteAsTextShortcut(event, navigator.platform.includes("Mac"))) {
              pasteAsTextUntil.current = Date.now() + 1000;
              return;
            }
            pasteAsTextUntil.current = 0;
            props.onKeyDown?.(event);
            if (event.defaultPrevented) return;
            const intent = composerSubmissionIntentForKey({
              event,
              prompt: event.currentTarget.value,
              sendShortcut: props.sendShortcut,
              followUpBehavior: props.followUpBehavior,
              canQueue: !!queue,
            });
            if (!intent) return;
            event.preventDefault();
            if (disabled) return;
            if (intent === "queue") queue?.();
            else props.onSubmit();
          },
          disabled: props.disabled,
          "aria-label": "Message",
          placeholder: props.placeholder ?? "Ask anything…",
        }}
        context={
          attachments.length || props.attachedChips || references.length ? (
            <>
              {props.attachedChips}
              {references.slice(0, MAX_CONTEXT_CHIPS).map((record) => (
                <ComposerReferenceChip
                  key={record.contextId + ":" + record.start}
                  label={record.label}
                  kind={referenceNames[record.kind]}
                  disabled={props.disabled}
                  onRemove={() => {
                    if (textareaRef.current?.value === props.value)
                      props.onChange(withoutReference(props.value, record));
                  }}
                />
              ))}
              {attachments.map((attachment) => (
                <ComposerDraftAttachment
                  key={attachment.id}
                  name={attachment.name}
                  details={formatBytes(attachment.byteSize)}
                  preview={
                    attachment.mimeType.startsWith("image/") ? attachment.previewUrl : undefined
                  }
                  state={attachment.state}
                  onPreview={() => setPreview(attachment)}
                  progress={attachment.progress}
                  onRetry={
                    props.onRetryAttachment && !props.disabled
                      ? () => void props.onRetryAttachment?.(attachment)
                      : undefined
                  }
                  error={attachment.error}
                  onRemove={() => void props.onRemoveAttachment?.(attachment)}
                />
              ))}
            </>
          ) : null
        }
        overlay={props.popup}
        items={[add, ...(props.items ?? [])]}
        end={
          <>
            {props.end}
            {props.sendControl ??
              (queue ? (
                <ComposerFollowUp
                  disabled={disabled}
                  onSteer={props.onSubmit}
                  onQueue={queue}
                  behavior={props.followUpBehavior}
                  requiresModifier={composerRequiresModifier(props.sendShortcut, props.value)}
                />
              ) : (
                <MessageComposerSend
                  label={props.submitLabel ?? "Send message"}
                  disabled={disabled}
                  busy={props.busy}
                  onClick={() => props.onSubmit()}
                />
              ))}
          </>
        }
      />
      {preview && attachments.includes(preview) && (
        <ComposerImageGallery
          images={attachments
            .filter((file) => file.state === "ready" && file.mimeType.startsWith("image/"))
            .map((file) => ({
              id: file.id,
              src: file.previewUrl,
              name: file.name,
              details: formatBytes(file.byteSize),
              mimeType: file.mimeType,
              save: edit ? (replacement) => edit(file, replacement) : undefined,
            }))}
          selectedId={preview.id}
          onSelect={(id) => setPreview(attachments.find((file) => file.id === id))}
          onClose={() => setPreview(undefined)}
        />
      )}
    </>
  );
}
