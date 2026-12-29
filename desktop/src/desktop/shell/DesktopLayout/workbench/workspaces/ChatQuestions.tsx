import { useEffect } from "react";
import { OwnerQuestion, useActionQuestions, useOpenQuestions } from "@/features/agents";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { refreshWaiting, useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";

/** What the agent of this chat asks its owner, wherever the agent runs. */
export function ChatQuestions({ conversationId, name }: { conversationId: string; name: string }) {
  const waiting = useBotChats((state) => state.waiting);
  const questions = useOpenQuestions(
    waiting.flatMap(({ bot_id, question }) =>
      !bot_id && question?.session_id === conversationId ? [question] : [],
    ),
  );
  // The panel over the window leaves this chat's questions to the chat while it is on screen. Work stays open behind
  // another page, where nobody sees them.
  const shown = useWorkspaceViewShown();
  useEffect(() => {
    if (!shown) return;
    useActionQuestions.setState({ openChat: conversationId });
    return () =>
      useActionQuestions.setState((state) =>
        state.openChat === conversationId ? { openChat: "" } : state,
      );
  }, [conversationId, shown]);
  return questions.map((question) => (
    <OwnerQuestion
      key={question.id}
      question={question}
      name={name}
      onAnswered={() => void refreshWaiting().catch(() => undefined)}
    />
  ));
}
