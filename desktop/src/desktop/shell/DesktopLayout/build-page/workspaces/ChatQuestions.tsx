import { useEffect, useState } from "react";
import { MessageCircleQuestion } from "lucide-react";
import { BackButton, Button, ComposerStatusRow, Text } from "@misty-ui/desktop";
import { OwnerQuestion, useActionQuestions, useOpenQuestions } from "@/features/agents";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { refreshWaiting, useBotChats } from "@/desktop/shell/DesktopLayout/bots/botChats";

/** What the agent of this chat asks its owner, wherever the agent runs, one question at a time. */
export function ChatQuestions({ conversationId, name }: { conversationId: string; name: string }) {
  const waiting = useBotChats((state) => state.waiting);
  const questions = useOpenQuestions(
    waiting.flatMap(({ bot_id, question }) =>
      !bot_id && question?.session_id === conversationId ? [question] : [],
    ),
  );
  const [currentId, setCurrentId] = useState("");
  // Put away to read the chat. A question that comes later still shows.
  const [hiddenIds, setHiddenIds] = useState<ReadonlySet<string>>(new Set());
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

  if (!questions.length) return null;
  const count = questions.length;
  const index = Math.max(
    0,
    questions.findIndex(({ id }) => id === currentId),
  );
  const hidden = questions.every(({ id }) => hiddenIds.has(id));
  const go = (to: number) => setCurrentId(questions[to]!.id);
  return (
    <>
      {hidden ? (
        <ComposerStatusRow
          icon={MessageCircleQuestion}
          actions={
            <Button size="sm" variant="quiet" onClick={() => setHiddenIds(new Set())}>
              Show
            </Button>
          }
        >
          {count === 1
            ? `${name} is waiting for your answer`
            : `${name} is waiting for ${count} answers`}
        </ComposerStatusRow>
      ) : null}
      {/* Every question stays in place, so what was chosen or typed is there after going to another one. */}
      {questions.map((question, position) => (
        <div key={question.id} hidden={hidden || position !== index}>
          <OwnerQuestion
            question={question}
            name={name}
            onAnswered={() => void refreshWaiting().catch(() => undefined)}
          />
        </div>
      ))}
      {hidden ? null : (
        <div className="flex items-center justify-end gap-1">
          {count > 1 ? (
            <>
              <Text size="meta" tone="muted" className="mr-auto" aria-live="polite">
                {`${index + 1} of ${count}`}
              </Text>
              {index > 0 ? (
                <BackButton label="Previous question" onClick={() => go(index - 1)} />
              ) : null}
              {index < count - 1 ? (
                <Button size="sm" variant="quiet" onClick={() => go(index + 1)}>
                  Next
                </Button>
              ) : null}
            </>
          ) : null}
          <Button
            size="sm"
            variant="quiet"
            onClick={() => setHiddenIds(new Set(questions.map(({ id }) => id)))}
          >
            Hide
          </Button>
        </div>
      )}
    </>
  );
}
