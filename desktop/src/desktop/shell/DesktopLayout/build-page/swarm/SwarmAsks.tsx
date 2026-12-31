import { useMemo, useState } from "react";
import {
  Button,
  EmptyState,
  Input,
  PaneLoading,
  QuestionPanel,
  RowGroupStack,
  SectionHeading,
  Text,
} from "@misty-ui/desktop";
import {
  COORDINATOR,
  answerInSwarm,
  decideInSwarm,
  swarmAsks,
  type SwarmAsk,
  type SwarmDetails,
} from "@misty/work/build/swarms";
import { skippedAnswer } from "@misty/work/turns/questionAnswers";
import type { ItemOf } from "@misty/work/turns/turnItemTypes";
import { OwnerQuestion, useOpenQuestions } from "@/features/agents";
import { EngineQuestionCard } from "@/features/agents/transcript";
import { TurnApprovalCard } from "@/features/agents/transcript";
import { TurnAnswersContext, type TurnAnswers } from "@/features/agents/transcript";
import { refreshWaiting, useBotChats } from "@/desktop/shell/DesktopLayout/bots/botChats";
import { errorText } from "@/shared/lib/format";
import { partTitle, timeWords } from "./swarmWords";
import { useSwarmRead, type SwarmPlace } from "./useSwarms";

type Asked<K extends SwarmAsk["kind"]> = Extract<SwarmAsk, { kind: K }>;

/** Something only the owner can decide. It has the coordinator's or Misty's answers to pick, or takes one's own. */
function Decision({
  ask,
  from,
  onAnswer,
}: {
  ask: Asked<"decision">;
  from: string;
  onAnswer(answer: string): Promise<void>;
}) {
  const [own, setOwn] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const answer = (words: string) => {
    if (busy || !words.trim()) return;
    setBusy(true);
    setError("");
    onAnswer(words.trim()).catch((cause: unknown) => {
      setError(errorText(cause));
      setBusy(false);
    });
  };
  return (
    <QuestionPanel
      label={`${from} asks`}
      title={<Text wrap>{ask.text}</Text>}
      aside={timeWords(ask.at)}
      error={error}
      state="waiting"
      actions={
        <>
          {ask.options.map((option) => (
            <Button key={option} variant="secondary" disabled={busy} onClick={() => answer(option)}>
              {option}
            </Button>
          ))}
          {own.trim() ? (
            <Button variant="primary" disabled={busy} onClick={() => answer(own)}>
              Answer
            </Button>
          ) : null}
        </>
      }
    >
      <Input
        aria-label="Your answer"
        placeholder={ask.options.length ? "Something else" : "Your answer"}
        value={own}
        disabled={busy}
        onChange={(event) => setOwn(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.nativeEvent.isComposing) answer(own);
        }}
      />
    </QuestionPanel>
  );
}

const base = (ask: Asked<"approval" | "question">) => ({
  id: ask.id,
  threadId: ask.conversation,
  turnId: ask.conversation,
  ordinal: 0,
  status: "waiting" as const,
  requestId: ask.id,
});

/** What an agent asks, on the same card as in its chat, and answered the same way. */
function AgentAsk({ ask }: { ask: Asked<"approval" | "question"> }) {
  if (ask.kind === "approval" && ask.asked) {
    const item: ItemOf<"approval_request"> = {
      ...base(ask),
      type: "approval_request",
      ...ask.asked,
    };
    return <TurnApprovalCard runId={ask.conversation} item={item} />;
  }
  if (ask.kind === "question" && ask.asked) {
    const item: ItemOf<"input_request"> = {
      ...base(ask),
      type: "input_request",
      questions: ask.asked,
    };
    return (
      <EngineQuestionCard runId={ask.conversation} item={item} conversationId={ask.conversation} />
    );
  }
  return (
    <Text size="meta" tone="muted" wrap>
      This is too long to show here. Open the chat to answer it.
    </Text>
  );
}

/** Everything in a swarm that waits for its owner, from all its chats, in one place. */
export function SwarmAsks({
  place,
  swarm,
  live,
  onOpenChat,
  onAnswered,
}: {
  place: SwarmPlace;
  swarm: SwarmDetails;
  live: boolean;
  onOpenChat(conversation: string): void;
  onAnswered(): void;
}) {
  const { host, swarm: id } = place;
  const {
    data: asks,
    error,
    refresh,
  } = useSwarmRead(place, live ? "asks" : null, () => swarmAsks({ swarm: id }, host));
  const waiting = useBotChats((state) => state.waiting);
  const chats = useMemo(
    () => new Set([swarm.coordinator, ...swarm.plan.map((part) => part.conversation)]),
    [swarm.coordinator, swarm.plan],
  );
  // Misty's own questions are signed by this device, so their cards are the ones every page uses.
  const signed = useOpenQuestions(
    waiting.flatMap(({ bot_id, question }) =>
      !bot_id && question && chats.has(question.session_id) ? [question] : [],
    ),
  );
  const answers = useMemo<TurnAnswers>(() => {
    const engineOf = (conversation: string) =>
      swarm.plan.find((part) => part.conversation === conversation)?.engine ??
      swarm.coordinator_engine;
    const send = async (
      conversation: string,
      request: string,
      answer: Parameters<typeof answerInSwarm>[0]["answer"],
    ) => {
      await answerInSwarm({ swarm: id, conversation, id: request, answer }, host);
      void refresh();
      onAnswered();
    };
    return {
      mayAnswer: () => true,
      notesInComposer: false,
      answer: (conversation, request, decision) =>
        send(conversation, request, { kind: "approval", answer: decision }),
      answerQuestion: (conversation, request, given) =>
        send(
          conversation,
          request,
          given ? { kind: "input", answer: given } : skippedAnswer(engineOf(conversation)),
        ),
    };
  }, [host, id, onAnswered, refresh, swarm.coordinator_engine, swarm.plan]);

  if (!asks)
    return (
      <PaneLoading
        label="Reading what waits for you"
        what="what waits for you"
        error={error}
        onRetry={() => void refresh()}
      />
    );
  const shown = new Set(signed.map((question) => question.id));
  const other = asks.filter((ask) => ask.kind !== "misty" || !shown.has(ask.id));
  if (!other.length && !signed.length)
    return (
      <EmptyState
        title={swarm.at_limit ? "Raise the token limit to go on" : "Nothing waits for you"}
      />
    );
  const nameOf = (conversation: string) =>
    partTitle(
      swarm.plan.find((part) => part.conversation === conversation)?.id ?? COORDINATOR,
      swarm.plan,
    );
  const heading = (conversation: string) => (
    <SectionHeading
      kind="label"
      as="h3"
      title={nameOf(conversation)}
      action={{ label: "Open chat", onSelect: () => onOpenChat(conversation) }}
    />
  );
  return (
    <TurnAnswersContext.Provider value={answers}>
      <RowGroupStack>
        {other.map((ask) => (
          <section key={`${ask.kind} ${ask.id}`} className="grid gap-1.5">
            {ask.kind === "decision" ? (
              <>
                <SectionHeading kind="label" as="h3" title={partTitle(ask.part, swarm.plan)} />
                <Decision
                  ask={ask}
                  from={partTitle(ask.part, swarm.plan)}
                  onAnswer={async (answer) => {
                    await decideInSwarm({ swarm: id, id: ask.id, answer }, host);
                    void refresh();
                    onAnswered();
                  }}
                />
              </>
            ) : (
              <>
                {heading(ask.conversation)}
                {ask.kind === "misty" ? (
                  <Text size="control" wrap>
                    {ask.text || "Misty asks something in this chat."}
                  </Text>
                ) : (
                  <AgentAsk ask={ask} />
                )}
              </>
            )}
          </section>
        ))}
        {signed.map((question) => (
          <section key={question.id} className="grid gap-1.5">
            {heading(question.session_id)}
            <OwnerQuestion
              question={question}
              name={nameOf(question.session_id)}
              onAnswered={() => {
                void refreshWaiting().catch(() => undefined);
                void refresh();
                onAnswered();
              }}
            />
          </section>
        ))}
      </RowGroupStack>
    </TurnAnswersContext.Provider>
  );
}
