import {
  useState,
  type ComponentProps,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from "react";
import { Bookmark } from "lucide-react";
import {
  ComposerDictationPreview,
  MenuCheckItem,
  MenuItem,
  MessageComposerStop,
  notify,
} from "@misty-ui/desktop";
import { DraftDictation, MistyComposer } from "@/features/agents";
import {
  ComposerUsage,
  HiddenQuestionBar,
  useVoiceNoteSetting,
} from "@/features/agents/composerControls";
import { errorText } from "@/shared/lib/format";
import { SetAsideList } from "@/desktop/shell/DesktopLayout/build-page/composer/SetAsideList";
import {
  asideFiles,
  removeAside,
  setAside,
  useSetAside,
  type AsidePrompt,
} from "@/desktop/shell/DesktopLayout/build-page/composer/setAside";

const tellError = (message: string) => notify({ tone: "error", message });
const failed = (cause: unknown) => tellError(errorText(cause));

/**
 * The one message box of every chat with an agent or a Bot, so writing, queueing, stopping, dictating
 * and seeing what was used are the same in all of them. A caller adds only what its own kind has: the
 * items in the bar and the line under the box. While the agent works, a message waits in the queue
 * above, where it can still be steered into the work or taken back.
 */
export function ThreadComposer({
  working,
  stopping = false,
  onStop,
  placeholder,
  textareaRef,
  setDraft,
  queuePlaceholder = "Queue a follow-up…",
  usage,
  status,
  sendControl,
  addMenuItems,
  ...composer
}: Omit<
  ComponentProps<typeof MistyComposer>,
  | "end"
  | "foldLargePastes"
  | "onChange"
  | "onEditText"
  | "onError"
  | "onQueue"
  | "submitLabel"
  | "validationMessage"
  | "textareaRef"
> & {
  working: boolean;
  stopping?: boolean;
  /** Left out where the box can't stop what runs. */
  onStop?(): void;
  /** What the box says while nothing is running. */
  placeholder: string;
  /** What it says while a message would wait. */
  queuePlaceholder?: string;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  setDraft: Dispatch<SetStateAction<string>>;
  /** The chat whose usage the bar shows. Left out only while no agent is there to use anything. */
  usage?: ComponentProps<typeof ComposerUsage>;
}) {
  const [dictationPreview, setDictationPreview] = useState<string>();
  const hasDraft = Boolean(composer.value.trim() || composer.attachments?.length);
  // One button at the end: Stop while the agent works, and Queue as soon as something is typed.
  const stops = Boolean(onStop) && working && !hasDraft;
  const resolvedSendControl =
    sendControl ??
    (stops ? (
      <MessageComposerStop
        label={stopping ? "Stopping" : "Stop run"}
        stopping={stopping}
        onClick={onStop}
      />
    ) : undefined);
  const { attachments = [], disabled, onAddFiles, onRemoveAttachment } = composer;
  const { chat: asideChat, prompts: asides } = useSetAside(usage?.conversationId);
  const [storing, setStoring] = useState(false);
  const voiceNote = useVoiceNoteSetting((state) => state.value);
  const addFiles = (files: File[]) => void Promise.resolve(onAddFiles?.(files)).catch(failed);

  /** Puts away what is in the box, then empties it. */
  const putAside = async () => {
    if (!asideChat || !hasDraft) return;
    const text = composer.value;
    await setAside(asideChat, text, attachments);
    setDraft((current) => (current === text ? "" : current));
    await Promise.all(attachments.map((file) => onRemoveAttachment?.(file)));
  };
  /** What is in the box already changes places with it, so nothing is lost. */
  const bringBack = async (prompt: AsidePrompt) => {
    if (!asideChat) return;
    const files = await asideFiles(asideChat, prompt);
    if (files.length && !onAddFiles) throw new Error("This chat can’t take files.");
    await putAside();
    setDraft(prompt.text);
    if (files.length) await onAddFiles?.(files);
    await removeAside(asideChat, prompt);
    textareaRef.current?.focus();
  };
  const storeDraft = () => {
    setStoring(true);
    void putAside()
      .catch(failed)
      .finally(() => setStoring(false));
  };
  const editText: ComponentProps<typeof MistyComposer>["onEditText"] = (attachment, text) => {
    void onRemoveAttachment?.(attachment);
    if (text.trim()) addFiles([new File([text], attachment.name, { type: "text/plain" })]);
  };

  return (
    <MistyComposer
      {...composer}
      status={
        <>
          {status}
          <HiddenQuestionBar conversationId={usage?.conversationId} />
          {asideChat ? (
            <SetAsideList
              chat={asideChat}
              prompts={asides}
              disabled={Boolean(disabled) || storing}
              onBringBack={bringBack}
            />
          ) : null}
          {dictationPreview !== undefined ? (
            <ComposerDictationPreview text={dictationPreview} />
          ) : null}
        </>
      }
      addMenuItems={
        addMenuItems || asideChat || onAddFiles ? (
          <>
            {addMenuItems}
            {asideChat ? (
              <MenuItem
                icon={Bookmark}
                label="Set this message aside"
                disabled={
                  !hasDraft || storing || attachments.some(({ state }) => state !== "ready")
                }
                onSelect={storeDraft}
              />
            ) : null}
            {onAddFiles ? (
              <MenuCheckItem
                label="Attach the recording when I dictate"
                checked={voiceNote}
                onCheckedChange={(checked) => useVoiceNoteSetting.getState().set(checked)}
              />
            ) : null}
          </>
        ) : undefined
      }
      foldLargePastes={Boolean(onAddFiles)}
      onEditText={onAddFiles ? editText : undefined}
      sendControl={resolvedSendControl}
      onChange={setDraft}
      onError={tellError}
      textareaRef={textareaRef}
      submitLabel={working ? "Queue" : undefined}
      placeholder={working ? queuePlaceholder : placeholder}
      end={
        <>
          {usage ? <ComposerUsage {...usage} /> : null}
          <DraftDictation
            textarea={textareaRef}
            setDraft={setDraft}
            onPreview={setDictationPreview}
            reportError={tellError}
            onVoiceNote={voiceNote && onAddFiles ? (file) => addFiles([file]) : undefined}
          />
        </>
      }
    />
  );
}
