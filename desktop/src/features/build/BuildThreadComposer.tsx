import { useRef, type ComponentProps } from "react";
import { mayBeChatCommand } from "@misty/agent-kit/composer/chatCommands";
import type { TerminalAgentId } from "@features/agents";
import {
  composeComposerMenus,
  useAtMentionMenu,
  useSlashCommandMenu,
} from "@features/agents/composerControls";
import { openSideQuestion, parseSideQuestionCommand } from "@features/agents/transcript";
import type { useChatCommands } from "./composer/useChatCommands";
import type { useBuildThreadSender } from "./useBuildThreadSend";
import { wordsFor, type ChatFile } from "./workspaces/chatFiles";
import { resolveTargetDeviceChoice } from "./workspaces/elsewhere/deviceHandoff";
import { ThreadComposer } from "./workspaces/ThreadComposer";
import type { useChatReply } from "./workspaces/UseChatReply";
import { useSessionDraft } from "./workspaces/useSessionDraft";

/**
 * A thread's message box with its `/` and `@` lists. What is being written lives here and not in the
 * thread's view, so a key draws only the box again and never the messages above it.
 */
export function BuildThreadComposer({
  scope,
  threadId,
  spaceId,
  folder,
  hostId,
  elsewhere,
  engine,
  canAsk,
  commands,
  reply,
  files,
  sending,
  deliverPrompt,
  textareaRef,
  ...composer
}: {
  scope: string;
  threadId: string;
  spaceId?: string;
  folder?: string;
  /** The computer the folder is on, when that isn't this one. */
  hostId?: string;
  /** The chat's agent works on another computer. */
  elsewhere: boolean;
  engine?: TerminalAgentId;
  /** An agent is there to take a message. */
  canAsk: boolean;
  commands: ReturnType<typeof useChatCommands>;
  reply: ReturnType<typeof useChatReply>;
  files: ChatFile[];
  sending: boolean;
  deliverPrompt: ReturnType<typeof useBuildThreadSender>["deliverPrompt"];
} & Omit<
  ComponentProps<typeof ThreadComposer>,
  "value" | "setDraft" | "popup" | "onKeyDown" | "onSubmit" | "attachedChips"
>) {
  const [draft, setDraft] = useSessionDraft(scope, threadId, threadId);
  const readingCommand = useRef(false);
  const slashMenu = useSlashCommandMenu({
    value: draft,
    onChange: setDraft,
    textareaRef,
    engine,
    folder: folder ?? "",
    hostId,
    workspaceId: threadId,
    disabled: !engine,
    builtIn: commands.builtIn,
  });
  const atMenu = useAtMentionMenu({
    value: draft,
    onChange: setDraft,
    textareaRef,
    folder,
    conversationId: threadId,
    spaceId,
    disabled: sending,
  });
  const menus = composeComposerMenus(slashMenu, atMenu);

  const submit = () => {
    const { targetHost } = resolveTargetDeviceChoice({
      conversationId: threadId,
      registrySessionId: threadId,
      folder,
      scope,
    });
    const words = wordsFor(draft, files, "text", {
      elsewhere: elsewhere || targetHost !== "local",
    });
    // What can't be sent yet stays in the box, with the words it answers.
    if (!words || !canAsk) return;
    if (!files.length) {
      const side = parseSideQuestionCommand(draft);
      if (side) {
        setDraft("");
        openSideQuestion(threadId, side.question);
        return;
      }
    }
    if (sending) return;
    const deliver = () => {
      const message = atMenu.withMentions(reply.takeReply(words));
      atMenu.clearMentions();
      void deliverPrompt(message, { draft: reply.quote ? message : draft, files });
    };
    if (files.length || !mayBeChatCommand(draft)) {
      deliver();
      return;
    }
    // A second press while it is read would do it twice.
    if (readingCommand.current) return;
    readingCommand.current = true;
    void commands
      .run(draft)
      .then((done) => done || deliver())
      .finally(() => {
        readingCommand.current = false;
      });
  };

  return (
    <ThreadComposer
      {...composer}
      value={draft}
      setDraft={setDraft}
      textareaRef={textareaRef}
      popup={menus.popup}
      onKeyDown={menus.onKeyDown}
      onSubmit={submit}
      attachedChips={reply.chip}
    />
  );
}
