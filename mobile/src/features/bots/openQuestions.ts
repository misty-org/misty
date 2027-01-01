import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import { useEffect, useState } from "react";

/** Whether an answer still reaches whoever asked. */
export const isOpenQuestion = (question: Pick<BotApprovalQuestion, "state" | "expires_at">, now: number) => question.state === "pending" && !(Date.parse(question.expires_at) <= now);

/** The questions that still reach whoever asked. One past its time goes, because nobody hears the answer. */
export function useOpenQuestions(questions: readonly BotApprovalQuestion[]) {
  const [now, setNow] = useState(() => Date.now());
  const open = questions.filter((question) => isOpenQuestion(question, now));
  const next = Math.min(...open.map((question) => Date.parse(question.expires_at) || Infinity));
  useEffect(() => {
    if (!Number.isFinite(next)) return;
    const timer = setTimeout(() => setNow(Date.now()), Math.min(Math.max(next - Date.now(), 0) + 50, 60_000));
    return () => clearTimeout(timer);
  }, [next, now]);
  return open;
}
