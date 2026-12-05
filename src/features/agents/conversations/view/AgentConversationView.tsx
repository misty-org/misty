import { Fragment, memo, useEffect, useMemo } from "react";
import { ChannelDivider, Text } from "@misty/ui";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";
import type { LedgerRow } from "@/features/agents/checkpoints/ledger";
import { LessonObjectives } from "@/features/agents/tutor/lessons/LessonObjectives";
import { AgentMessage } from "./AgentMessage";
import { AgentWelcome } from "./AgentWelcome";
import type { AgentProfile } from "@/shared/schemas";
import { SummarizedDivider } from "./AgentTranscriptParts";
import { conversationTurns } from "./conversation_turns";
import { keptMessages, loadThreadTurns, rewound, useThreadTurns } from "./thread_rewind";
import { MessageDeleteHost } from "./MessageDeleteHost";

const transcriptClass = [
  "agent-transcript flex min-h-full w-full flex-col justify-end pt-4 pb-6",
  "[&_:is(p,li,a,pre)]:[overflow-wrap:anywhere] [&_pre]:max-w-full [&_pre]:overflow-x-auto",
].join(" ");

export const AgentConversationView = memo(function AgentConversationView(props: {
  conversation?: GlobalAiConversation;
  agent?: AgentProfile;
  working: boolean;
  onRetry: (prompt: string) => void;
  onResume?: (messageId: string, rows: LedgerRow[], only?: string[]) => void;
  onLedgerChange?: (messageId: string, rows: LedgerRow[]) => void;
  onEdit?: (text: string) => void;
  onReply?: (quote: string, mine: boolean) => void;
}) {
  const messages = props.conversation?.messages;
  const turns = useMemo(() => conversationTurns(messages ?? []), [messages]);
  const conversationId = props.conversation?.id ?? "";
  const threadTurns = useThreadTurns((state) => state.byThread[conversationId]);
  const lastReply = messages?.findLast((message) => message.role === "assistant");
  const settledKey = `${lastReply?.id ?? ""}:${lastReply?.state ?? ""}`;
  useEffect(() => {
    if (conversationId) void loadThreadTurns(conversationId);
  }, [conversationId, settledKey]);
  const rewoundFrom = rewound(threadTurns)
    ? messages?.[keptMessages(messages ?? [], threadTurns).length]
    : undefined;
  if (!props.conversation?.messages.length) {
    return (
      <MessageDeleteHost>
        <div className="grid min-h-full place-items-center px-8 py-20 text-center">
          <div className="max-w-sm">
            <Text
              weight="semibold"
              size="title"
              bare
              as="h3"
              tone="bright"
              className="m-0 tracking-tight"
            >
              What can I help with?
            </Text>
            <Text size="control" bare as="p" tone="muted" className="mb-0 mt-2 leading-relaxed">
              Ask a question, create a drawing, update a task, or hand Misty a larger piece of work.
            </Text>
          </div>
        </div>
      </MessageDeleteHost>
    );
  }

  return (
    <MessageDeleteHost>
      <div className={transcriptClass}>
        {props.conversation.hasOlderMessages ? null : (
          <AgentWelcome
            agent={props.agent}
            line={`This is the beginning of this thread with ${props.agent?.name || "Misty"}.`}
          />
        )}
        <div className="flex flex-col">
          <div className="px-4 empty:hidden">
            <LessonObjectives conversationId={props.conversation.id} />
          </div>
          {turns.map((turn) => {
            const handlers = {
              conversationId: props.conversation?.id,
              agent: props.agent,
              working: props.working,
              onRetry: props.onRetry,
              onResume: props.onResume,
              onLedgerChange: props.onLedgerChange,
              onEdit: props.onEdit,
              onReply: props.onReply,
            };
            return (
              <Fragment key={turn.key}>
                {rewoundFrom &&
                (turn.prompt?.id === rewoundFrom.id || turn.answer?.id === rewoundFrom.id) ? (
                  <div className="px-4">
                    <ChannelDivider label="Rewound to here" />
                  </div>
                ) : null}
                {turn.prompt && <AgentMessage message={turn.prompt} {...handlers} />}
                {turn.answer && (
                  <AgentMessage
                    message={turn.answer}
                    steps={turn.steps}
                    retryPrompt={turn.prompt?.content}
                    {...handlers}
                  />
                )}
                {turn.compacted && (
                  <div className="mt-4 px-4">
                    <SummarizedDivider />
                  </div>
                )}
              </Fragment>
            );
          })}
        </div>
      </div>
    </MessageDeleteHost>
  );
});
