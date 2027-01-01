import { useEffect, useState } from "react";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";

/** Questions that still reach whoever asked. One past its time is gone, because nobody hears the answer. */
export function useOpenQuestions(questions: readonly BotApprovalQuestion[]) {
  const [now, setNow] = useState(() => Date.now());
  const open = questions.filter(
    (question) => question.state === "pending" && !(Date.parse(question.expires_at) <= now),
  );
  const next = Math.min(...open.map((question) => Date.parse(question.expires_at) || Infinity));
  useEffect(() => {
    if (!Number.isFinite(next)) return;
    const wait = Math.min(Math.max(next - Date.now(), 0) + 50, 60_000);
    const timer = window.setTimeout(() => setNow(Date.now()), wait);
    return () => window.clearTimeout(timer);
  }, [next, now]);
  return open;
}
