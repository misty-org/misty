import { Button, QuestionPanel } from "@misty-ui/desktop";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import { closeActionQuestion } from "@features/agents";
import { useBotsStore } from "@features/agents/sessions";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { botsPath, refreshWaiting } from "./botChats";
import { useBotControllerStore } from "./botController";
import { handOverSignIn, QuestionCard } from "./BotQuestions";
import { computerOf, useComputers } from "./useComputers";

/** What a Bot asks while its chat isn't on screen: the same card, over the window. */
export default function FloatingBotQuestion({ question }: { question: BotApprovalQuestion }) {
  const bot = useBotsStore((state) => state.botsById[question.bot_id]);
  const computers = useComputers();
  const chat = question.session_id || bot?.sessionId || "";
  const openChat = () => requestOpenRoute(botsPath({ bot: question.bot_id, chat }));
  if (!bot)
    return (
      <QuestionPanel
        label="A Bot asks"
        title={question.summary || question.action}
        actions={
          <Button variant="primary" onClick={openChat}>
            Open its chat
          </Button>
        }
      />
    );
  return (
    <QuestionCard
      question={question}
      bot={bot}
      computer={computerOf(computers, bot.defaultDeviceId)}
      onAnswered={(id) => {
        closeActionQuestion(id);
        useBotControllerStore.getState().removeQuestion(chat, id);
        void refreshWaiting().catch(() => undefined);
      }}
      // The page needs room, so the owner signs in beside the Bot's chat.
      onSignInPage={(tabId) => {
        if (!tabId) return;
        handOverSignIn(question.id, tabId);
        openChat();
      }}
    />
  );
}
