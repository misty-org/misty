import {
  useState,
  type ComponentProps,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from "react";
import { ComposerDictationPreview, MessageComposerStop, notify } from "@misty/ui";
import { DraftDictation, MistyComposer } from "@/features/agents";
import { ComposerUsage } from "@/features/agents/composer_controls";

const tellError = (message: string) => notify({ tone: "error", message });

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
  ...composer
}: Omit<
  ComponentProps<typeof MistyComposer>,
  "end" | "onChange" | "onError" | "onQueue" | "submitLabel" | "validationMessage" | "textareaRef"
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
  const resolvedStatus =
    status || dictationPreview !== undefined ? (
      <>
        {status}
        {dictationPreview !== undefined ? (
          <ComposerDictationPreview text={dictationPreview} />
        ) : null}
      </>
    ) : undefined;

  return (
    <MistyComposer
      {...composer}
      status={resolvedStatus}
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
          />
        </>
      }
    />
  );
}
