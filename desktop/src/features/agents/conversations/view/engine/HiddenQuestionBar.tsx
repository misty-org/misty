import { MessageCircleQuestion } from "lucide-react";
import { Button, ComposerStatusRow } from "@misty-ui/desktop";
import { showQuestion, useHiddenQuestions } from "./questionDrafts";

/** Brings back what an agent asked, after it was put away to read the chat. */
export function HiddenQuestionBar({ conversationId }: { conversationId?: string }) {
  const hidden = useHiddenQuestions(conversationId);
  return hidden.map(({ key, count, page }) => (
    <ComposerStatusRow
      key={key}
      icon={MessageCircleQuestion}
      actions={
        <Button size="sm" variant="quiet" onClick={() => showQuestion(key)}>
          Show
        </Button>
      }
    >
      {count === 1
        ? "The agent is waiting for your answer"
        : page === null
          ? `The agent is waiting for ${count} answers`
          : `The agent is waiting for your answer, question ${page + 1} of ${count}`}
    </ComposerStatusRow>
  ));
}
