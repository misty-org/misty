import { useEffect, useState } from "react";
import { ExternalLink } from "lucide-react";
import { Button, Text } from "@misty-ui/desktop";
import { cardAfterAlways, signInPlace, type BotAnswer } from "@misty/agent-kit/bots/botAnswers";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import { OwnerQuestion } from "@features/agents";
import type { StoredBotRecord } from "@features/agents/sessions";
import { finishBotSiteSignIn, openBotSiteSignIn } from "@api/native/agentControl";
import { changeBot } from "./botCards";
import type { BotComputer } from "./useComputers";

/** The sign-in page the owner opened from the panel over the window, for the Bot's chat to go on with. */
const handedOver = new Map<string, string>();
export const handOverSignIn = (questionId: string, tabId: string) =>
  handedOver.set(questionId, tabId);

/** One thing a Bot asks its owner: an answer, or that they sign in to a website themselves. */
export function QuestionCard({
  question,
  bot,
  computer,
  onAnswered,
  onSignInPage,
  onSwitchAgent,
}: {
  question: BotApprovalQuestion;
  bot: StoredBotRecord;
  computer: BotComputer;
  onAnswered(id: string): void;
  /** Puts the sign-in page on screen, or takes it away when it is empty. */
  onSignInPage(tabId: string): void;
  /** Switches the chosen agent on a start-agent question. */
  onSwitchAgent?(engineId: string): Promise<void> | void;
}) {
  const [page, setPage] = useState("");
  const show = (tabId: string) => {
    setPage(tabId);
    onSignInPage(tabId);
  };
  useEffect(() => {
    const opened = handedOver.get(question.id);
    if (!opened) return;
    handedOver.delete(question.id);
    setPage(opened);
    onSignInPage(opened);
  }, [question.id, onSignInPage]);
  const owner = { accountId: bot.account || "local", botId: bot.botId };

  if (question.kind !== "sign_in")
    return (
      <OwnerQuestion
        question={question}
        name={bot.name}
        onAnswered={onAnswered}
        availableAgents={computer.engines}
        onSwitchAgent={onSwitchAgent}
        beforeAnswer={async (answer: BotAnswer) => {
          if (answer !== "allowed_always") return;
          const card = cardAfterAlways(bot.card, question);
          await changeBot(bot.botId, { card }, `Always allow this for ${bot.name}`);
        }}
      />
    );

  const { origin, site } = signInPlace(question);
  const open = async () => {
    show((await openBotSiteSignIn({ ...owner, origin })).tabId);
  };
  const finish = async (done: boolean) => {
    if (page) await finishBotSiteSignIn({ ...owner, tabId: page, done });
    show("");
  };
  return (
    <OwnerQuestion
      question={question}
      name={bot.name}
      onAnswered={onAnswered}
      actions={({ busy, run, answer }) => (
        <>
          <Button
            disabled={busy}
            onClick={() =>
              run(async () => {
                await finish(false);
                await answer("refused");
              })
            }
          >
            Skip
          </Button>
          {!computer.here || !origin ? null : page ? (
            <Button
              variant="primary"
              disabled={busy}
              onClick={() =>
                run(async () => {
                  await finish(true);
                  await answer("allowed_once");
                })
              }
            >
              Done
            </Button>
          ) : (
            <Button variant="primary" icon={ExternalLink} disabled={busy} onClick={() => run(open)}>
              Sign in
            </Button>
          )}
        </>
      )}
    >
      <Text size="meta" tone="muted" wrap>
        {!origin
          ? "Misty wasn’t told which website this is, so there is no page to open. Skip it, and ask again."
          : !computer.here
            ? `Open Misty on ${computer.name || "the Bot’s computer"} to sign in to ${site}.`
            : page
              ? `Sign in on the page beside this chat. ${bot.name} can’t see it, and goes on when you press Done.`
              : `You sign in yourself. ${bot.name} never sees your password.`}
      </Text>
    </OwnerQuestion>
  );
}
