import { Fragment, memo, useMemo } from "react";
import { Text } from "@misty/ui";
import type { GlobalAiConversation } from "@misty/work/conversation/conversation_types";
import { AgentMessage } from "./AgentMessage";
import { AgentWelcome } from "./AgentWelcome";
import type { AgentProfile } from "@/shared/schemas";
import { SummarizedDivider } from "./AgentTranscriptParts";
import { conversationTurns } from "@misty/work/conversation/conversation_turns";

const transcriptClass = [
  "agent-transcript flex min-h-full w-full flex-col pt-4 pb-6",
  "[&_:is(p,li,a,pre)]:[overflow-wrap:anywhere] [&_pre]:max-w-full [&_pre]:overflow-x-auto",
].join(" ");

export const AgentConversationView = memo(function AgentConversationView(props: {
  personal?: boolean;
  conversation?: GlobalAiConversation;
  agent?: AgentProfile;
  working: boolean;
  onRetry: (prompt: string) => void;
  onEdit?: (text: string) => void;
  onReply?: (quote: string, mine: boolean) => void;
}) {
  const messages = props.conversation?.messages;
  const turns = useMemo(() => conversationTurns(messages ?? []), [messages]);
  if (!props.conversation?.messages.length) {
    return (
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
    );
  }

  return (
    <div className={`${transcriptClass} ${props.personal ? "justify-start" : "justify-end"}`}>
      {props.personal ? null : (
        <AgentWelcome agent={props.agent} line="This is the start of the conversation." />
      )}
      <div className="flex flex-col">
        {turns.map((turn) => {
          const handlers = {
            personal: props.personal,
            conversationId: props.conversation?.id,
            agent: props.agent,
            working: props.working,
            onRetry: props.onRetry,
            onEdit: props.onEdit,
            onReply: props.onReply,
          };
          return (
            <Fragment key={turn.key}>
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
  );
});
