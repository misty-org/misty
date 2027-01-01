import {
  composerSubmissionIntentForKey,
  ComposerFollowUp,
  ComposerDraftAttachment,
  ComposerImageGallery,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  RowTools,
  MenuItem,
  MenuTrigger,
  MessageComposer,
  MessageComposerSend,
  Progress,
  Spinner,
  Surface,
  Text,
  type ActionBarItem,
  type PathLineSegment,
} from "@misty-ui/desktop";
import { Paperclip, Pencil, Plus, RotateCw, X } from "lucide-react";
import type { KeyboardEvent, ReactNode, RefObject } from "react";
import { useRef, useState } from "react";
import { FileNameIcon } from "@features/files/access";
import { useFileDropZone } from "@shared/hooks/useFileDropZone";
import { formatBytes } from "@shared/lib/format";
import { pickFiles } from "@shared/lib/filePick";
import { checkAttachment } from "@misty/agent-kit/host/queuedMessages";
import { composerPaste, isPasteAsTextShortcut } from "./composerPaste";
import { isPastedText, pastedText } from "./pastedText";
import { PastedTextDialog } from "./PastedTextDialog";
import type { MistyImageAttachment } from "@misty/agent-kit/conversation/conversationTypes";

export function MistyComposer({
  value,
  onChange,
  textareaRef: propTextareaRef,
  attachments: propAttachments,
  maxAttachments: propMaxAttachments,
  foldLargePastes,
  onAddFiles,
  onRetryAttachment,
  onEditText,
  onRemoveAttachment,
  onSubmit,
  submitLabel,
  onQueue,
  onKeyDown,
  addMenuItems,
  items: propItems,
  end,
  path,
  sendControl,
  disabled: propDisabled,
  sendBlocked,
  validationMessage,
  busy,
  placeholder,
  popup,
  attachedChips,
  roomy,
  status,
  className,
  onError,
}: {
  value: string;
  onChange: (value: string) => void;
  textareaRef?: RefObject<HTMLTextAreaElement | null>;
  attachments?: MistyImageAttachment[];
  maxAttachments?: number;
  foldLargePastes?: boolean;
  onAddFiles?: (files: File[]) => void | Promise<void>;
  onRetryAttachment?: (attachment: MistyImageAttachment) => void | Promise<void>;
  /** Takes a long paste as it was changed in its editor. Empty means it is gone. */
  onEditText?: (attachment: MistyImageAttachment, text: string) => void;
  onRemoveAttachment?: (attachment: MistyImageAttachment) => void | Promise<void>;
  onSubmit: () => void;
  submitLabel?: string;
  onQueue?: () => void;
  onKeyDown?: (event: KeyboardEvent<HTMLTextAreaElement>) => void;
  addMenuItems?: ReactNode;
  items?: ActionBarItem[];
  end?: ReactNode;
  /** Where the chat works, on the line under the box: its computer, folder and branch. */
  path?: readonly PathLineSegment[];
  sendControl?: ReactNode;
  disabled?: boolean;
  sendBlocked?: boolean;
  validationMessage?: string;
  busy?: boolean;
  placeholder?: string;
  /** Commands or mentions to pick from, as a `SuggestionPopup` with `composer`. */
  popup?: ReactNode;
  attachedChips?: ReactNode;
  roomy?: boolean;
  status?: ReactNode;
  className?: string;
  onError?: (message: string) => void;
}) {
  const localTextareaRef = useRef<HTMLTextAreaElement | null>(null);
  const textareaRef = propTextareaRef ?? localTextareaRef;
  const pasteAsTextUntil = useRef(0);
  const attachments = propAttachments ?? [];
  const [preview, setPreview] = useState<MistyImageAttachment>();
  const [openText, setOpenText] = useState<{ file: MistyImageAttachment; text: string }>();
  const maxAttachments = propMaxAttachments ?? 0;
  const accept = (files: File[]) => {
    if (propDisabled) return;
    try {
      const noun = files.every((file) => file.type.startsWith("image/")) ? "image" : "file";
      const room = maxAttachments - attachments.length;
      if (room <= 0)
        throw new Error(
          `Misty accepts up to ${maxAttachments} ${noun}${maxAttachments === 1 ? "" : "s"} here.`,
        );
      const selected = files.slice(0, room);
      const valid: File[] = [];
      let firstValidationError: string | undefined;
      for (const file of selected) {
        try {
          checkAttachment(file);
          valid.push(file);
        } catch (error) {
          firstValidationError ??=
            error instanceof Error ? error.message : "Misty could not attach that file.";
        }
      }
      if (firstValidationError) {
        onError?.(firstValidationError);
      } else if (selected.length < files.length) {
        onError?.(`Only the first ${room} ${noun}${room === 1 ? " was" : "s were"} added.`);
      }
      if (!valid.length) return;
      void onAddFiles?.(valid)?.catch((error: unknown) =>
        onError?.(error instanceof Error ? error.message : "Misty could not attach this file."),
      );
    } catch (error) {
      onError?.(error instanceof Error ? error.message : "Misty could not attach that file.");
    }
  };
  const dropZone = useFileDropZone<HTMLDivElement>(accept, {
    disabled: propDisabled || !onAddFiles,
    onError,
    area: true,
  });
  const ready = attachments.every((item) => item.state === "ready");
  const canSend =
    !validationMessage &&
    Boolean(value.trim() || attachments.some((item) => item.state === "ready"));
  const queue = value.trim() && !attachments.length ? onQueue : undefined;
  const disabled = Boolean(propDisabled || sendBlocked || busy || !canSend || !ready);
  const addRows = (
    <>
      {onAddFiles ? (
        <MenuItem
          icon={Paperclip}
          label="Attach files"
          onSelect={() =>
            void pickFiles({
              title: "Attach files",
              multiple: maxAttachments > 1,
            })
              .then((files) => files.length && accept(files))
              .catch((error: unknown) =>
                onError?.(
                  typeof error === "string"
                    ? error
                    : error instanceof Error
                      ? error.message
                      : "Misty could not open that file.",
                ),
              )
          }
        />
      ) : null}
      {addMenuItems}
    </>
  );
  // Some chats take words only, and an empty menu says nothing.
  const canAdd = Boolean(onAddFiles || addMenuItems);
  const add: ActionBarItem = {
    id: "add",
    icon: Plus,
    label: "Add",
    priority: 100,
    disabled: propDisabled,
    menu: addRows,
    render: () => (
      <DropdownMenu>
        <MenuTrigger label="Add" iconOnly icon={Plus} disabled={propDisabled} />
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
        roomy={roomy}
        status={status}
        dragging={dropZone.dragging}
        className={className}
        {...dropZone.handlers}
        data-misty-universal-composer
        inputRef={textareaRef}
        inputProps={{
          "data-global-misty-launcher-input": true,
          value,
          onChange: (event) => onChange(event.target.value),
          onBlur: () => {
            pasteAsTextUntil.current = 0;
          },
          onPaste: (event) => {
            const plain = Date.now() <= pasteAsTextUntil.current;
            pasteAsTextUntil.current = 0;
            if (propDisabled) return;
            if (!onAddFiles) return;
            const paste = composerPaste(
              event.clipboardData,
              attachments.map((file) => file.name),
              maxAttachments - attachments.length,
              plain,
              !!foldLargePastes,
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
            onKeyDown?.(event);
            if (event.defaultPrevented) return;
            const intent = composerSubmissionIntentForKey({
              event,
              prompt: event.currentTarget.value,
              canQueue: !!queue,
            });
            if (!intent) return;
            event.preventDefault();
            if (disabled) return;
            if (intent === "queue") queue?.();
            else onSubmit();
          },
          disabled: propDisabled,
          "aria-label": "Message",
          placeholder: placeholder ?? "Ask anything…",
        }}
        context={
          attachments.length || attachedChips ? (
            <>
              {attachedChips}
              {attachments.map((attachment) =>
                attachment.mimeType.startsWith("image/") ? (
                  <ComposerDraftAttachment
                    key={attachment.id}
                    name={attachment.name}
                    details={formatBytes(attachment.byteSize)}
                    preview={attachment.previewUrl}
                    state={attachment.state}
                    onPreview={() => setPreview(attachment)}
                    progress={attachment.progress}
                    onRetry={
                      onRetryAttachment && !propDisabled
                        ? () => void onRetryAttachment(attachment)
                        : undefined
                    }
                    error={attachment.error}
                    onRemove={() => void onRemoveAttachment?.(attachment)}
                  />
                ) : (
                  <Surface
                    key={attachment.id}
                    tone="well"
                    radius="lg"
                    className="relative flex max-w-48 min-w-0 shrink-0 items-center gap-1.5 overflow-hidden py-1 pr-1 pl-2"
                  >
                    {attachment.state === "preparing" || attachment.state === "uploading" ? (
                      <Spinner label={`Preparing ${attachment.name}`} />
                    ) : (
                      <FileNameIcon name={attachment.name} />
                    )}
                    <div className="min-w-0">
                      <Text full size="meta">
                        {attachment.name}
                      </Text>
                      {attachment.state === "failed" ? (
                        <Text full size="caption" tone="failed" role="alert">
                          {attachment.error || "Failed"}
                        </Text>
                      ) : (
                        <Text size="caption" tone="muted">
                          {formatBytes(attachment.byteSize)}
                        </Text>
                      )}
                    </div>
                    {attachment.state === "failed" && onRetryAttachment && !propDisabled ? (
                      <IconButton
                        label={`Retry ${attachment.name}`}
                        onClick={() => void onRetryAttachment(attachment)}
                      >
                        <RotateCw />
                      </IconButton>
                    ) : null}
                    {onEditText && !propDisabled && isPastedText(attachment) ? (
                      <RowTools>
                        <IconButton
                          label={`Open ${attachment.name}`}
                          onClick={() =>
                            setOpenText({ file: attachment, text: pastedText(attachment) })
                          }
                        >
                          <Pencil />
                        </IconButton>
                      </RowTools>
                    ) : null}
                    <IconButton
                      size="sm"
                      variant="quiet"
                      label={`Remove ${attachment.name}`}
                      onClick={() => void onRemoveAttachment?.(attachment)}
                    >
                      <X />
                    </IconButton>
                    {attachment.state === "uploading" ? (
                      <Progress
                        variant="media"
                        aria-label="Uploading"
                        value={Math.round((attachment.progress ?? 0) * 100)}
                        className="absolute inset-x-0 bottom-0"
                      />
                    ) : null}
                  </Surface>
                ),
              )}
            </>
          ) : null
        }
        suggestions={popup}
        path={path}
        items={[...(canAdd ? [add] : []), ...(propItems ?? [])]}
        end={
          <>
            {end}
            {sendControl ??
              (queue ? (
                <ComposerFollowUp disabled={disabled} onSteer={onSubmit} onQueue={queue} />
              ) : (
                <MessageComposerSend
                  label={submitLabel ?? "Send message"}
                  disabled={disabled}
                  busy={busy}
                  onClick={() => onSubmit()}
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
            }))}
          selectedId={preview.id}
          onSelect={(id) => setPreview(attachments.find((file) => file.id === id))}
          onClose={() => setPreview(undefined)}
        />
      )}
      {openText ? (
        <PastedTextDialog
          key={openText.file.id}
          text={openText.text}
          onClose={(text) => {
            setOpenText(undefined);
            if (text !== openText.text) onEditText?.(openText.file, text);
          }}
        />
      ) : null}
    </>
  );
}
