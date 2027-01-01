import type { ComponentProps } from "react";
import { useSessionDraft } from "./useSessionDraft";
import { useSlashCommandMenu } from "@features/agents/composerControls";
import { openSideQuestion, parseSideQuestionCommand } from "@features/agents/transcript";
import { ThreadComposer } from "./ThreadComposer";

/** The composer of a chat, with its slash commands and side questions. */
export function WorkspaceSessionComposer({
  scope,
  workspaceId,
  target,
  conversationId,
  engine,
  hasFiles,
  submitDraft,
  textareaRef,
  ...composer
}: {
  scope: string;
  workspaceId: string;
  target: string;
  conversationId: string;
  engine?: string;
  hasFiles: boolean;
  submitDraft: (draft: string) => void;
} & Omit<
  ComponentProps<typeof ThreadComposer>,
  "value" | "setDraft" | "onKeyDown" | "popup" | "onSubmit"
>) {
  const [draft, setDraft] = useSessionDraft(scope, workspaceId, target);
  const slashMenu = useSlashCommandMenu({
    value: draft,
    onChange: setDraft,
    textareaRef,
    engine,
    folder: "",
  });

  const submitWithSideQuestion = () => {
    if (!hasFiles) {
      const side = parseSideQuestionCommand(draft);
      if (side) {
        setDraft("");
        openSideQuestion(conversationId, side.question);
        return;
      }
    }
    submitDraft(draft);
  };

  return (
    <ThreadComposer
      {...composer}
      value={draft}
      setDraft={setDraft}
      textareaRef={textareaRef}
      onKeyDown={slashMenu.onKeyDown}
      popup={slashMenu.popup}
      onSubmit={submitWithSideQuestion}
    />
  );
}
