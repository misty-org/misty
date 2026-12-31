import type { ComponentProps } from "react";
import { notify } from "@misty-ui/desktop";
import {
  uploadFiles,
  wordsFor,
  type ChatFile,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/chatFiles";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/build-page/workspaces/ThreadComposer";
import type { useChatReply } from "@/desktop/shell/DesktopLayout/build-page/workspaces/UseChatReply";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/useSessionDraft";
import { errorText } from "@/shared/lib/format";
import type { useBotChat } from "./useBotChat";
import { useBotSlashMenu } from "./UseBotSlashMenu";

/**
 * A Bot's message box with its `/` list. What is being written lives here and not in the chat, so a
 * key draws only the box again and never the messages above it.
 */
export function BotComposer({
  botId,
  chatId,
  send,
  reply,
  files,
  setFiles,
  textareaRef,
  sendBlocked,
  ...composer
}: {
  botId: string;
  chatId: string;
  send: ReturnType<typeof useBotChat>["send"];
  reply: ReturnType<typeof useChatReply>;
  files: ChatFile[];
  setFiles(files: ChatFile[]): void;
} & Omit<
  ComponentProps<typeof ThreadComposer>,
  "value" | "setDraft" | "popup" | "onKeyDown" | "onSubmit" | "attachedChips"
>) {
  const [draft, setDraft] = useSessionDraft("bot", botId, chatId);
  const slashMenu = useBotSlashMenu({
    botId,
    value: draft,
    onChange: setDraft,
    textareaRef,
    disabled: sendBlocked,
  });

  const submit = () => {
    const typed = wordsFor(draft, files, "file");
    if (!typed) return;
    const text = reply.takeReply(typed);
    // A message that couldn't be sent comes back with the words it answered.
    const words = reply.quote ? text : draft;
    setDraft("");
    setFiles([]);
    const deliver = async () =>
      send(text, { attachments: files.length ? await uploadFiles(files) : [] });
    void deliver()
      .catch((error: unknown) => {
        notify({ tone: "error", message: errorText(error) });
        return false;
      })
      .then((sent) => {
        if (sent) return;
        setDraft((current) => current || words);
        setFiles(files);
      });
  };

  return (
    <ThreadComposer
      {...composer}
      value={draft}
      setDraft={setDraft}
      textareaRef={textareaRef}
      popup={slashMenu.popup}
      onKeyDown={slashMenu.onKeyDown}
      onSubmit={submit}
      sendBlocked={sendBlocked}
      attachedChips={reply.chip}
    />
  );
}
