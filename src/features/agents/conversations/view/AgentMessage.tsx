import { memo, useMemo } from "react";
import { Link } from "react-router-dom";
import { Flag } from "lucide-react";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { MistyMessageAttachments } from "@/features/agents/conversations/composer/MistyMessageAttachments";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { LinkPreviews } from "@/features/files";
import { Button, ChannelMessage, Text } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { messageStamp, PersonFace, useYou, YouFace } from "./AgentChatFaces";
import { splitLedger, type LedgerRow } from "@/features/agents/checkpoints/ledger";
import { AgentAnsweredQuestions } from "@/features/agents/plans/AgentAnsweredQuestions";
import { AgentMessageChecklist } from "@/features/agents/plans/AgentChecklist";
import { AgentProgress, runningOutput } from "@/features/agents/progress/AgentProgress";
import { continuationEvent } from "@/features/agents/progress/continuation_event";
import { splitUnfinished } from "@/features/agents/progress/unfinished";
import { useMessageProgress } from "@/features/agents/progress/use_message_progress";
import { AgentMessageFrame, replyDetails } from "./AgentMessageActions";
import { AgentNotebookCard } from "./AgentNotebookCard";
import { AgentRunOutcome } from "./AgentRunOutcome";
import { GrantCards } from "./grants/GrantCard";
import { EngineThinking } from "./engine/EngineThinking";
import { EngineAsks, useEngineTurn } from "./engine/EngineTurnParts";
import { EngineHelpers, mistyHelper } from "./engine/EngineHelpers";
import { useSideThread } from "./side_thread";
import { EngineTasks } from "./engine/EngineTodos";
import { turnPhrase } from "@/features/agents/progress/turn_model";
import { LiveStatus } from "./status/LiveStatus";
import { CollapsibleText, EarlierReply } from "./AgentTranscriptParts";
import { visibleConversationContent } from "./conversation_turns";
import { currentFailureWords, splitFailure } from "./failure_summary";
import { splitReplyQuote } from "./reply_quote";
import { replyOpened } from "./agent_typing";

type AgentMessageProps = {
  conversationId?: string;
  agent?: AgentProfile;
  message: GlobalAiMessage;
  steps?: GlobalAiMessage[];
  retryPrompt?: string;
  working: boolean;
  onRetry: (prompt: string) => void;
  onResume?: (messageId: string, rows: LedgerRow[], only?: string[]) => void;
  onLedgerChange?: (messageId: string, rows: LedgerRow[]) => void;
  onEdit?: (text: string) => void;
  onReply?: (quote: string, mine: boolean) => void;
};

export const AgentMessage = memo(AgentMessageView, (previous, next) => {
  const { steps: previousSteps, ...previousRest } = previous;
  const { steps: nextSteps, ...nextRest } = next;
  const keys = Object.keys(nextRest) as (keyof typeof nextRest)[];
  return (
    keys.length === Object.keys(previousRest).length &&
    keys.every((key) => previousRest[key] === nextRest[key]) &&
    (previousSteps?.length ?? 0) === (nextSteps?.length ?? 0) &&
    (nextSteps ?? []).every((step, index) => previousSteps?.[index] === step)
  );
});

function AgentMessageView(props: AgentMessageProps) {
  const message = props.message;
  const progress = useMessageProgress(message);
  const shown = visibleConversationContent(message.content, message.role);
  const visible = message.state === "failed" ? currentFailureWords(shown) : shown;
  const ledger = useMemo(
    () => (message.role === "assistant" ? splitLedger(message.content).rows : []),
    [message.content, message.role],
  );
  const ended =
    message.role === "assistant" && (message.state === "failed" || message.state === "canceled");
  const { answer, remaining } = ended
    ? splitUnfinished(visible)
    : { answer: visible, remaining: [] };
  const failed =
    ended && !remaining.length && message.state === "failed" ? splitFailure(visible) : undefined;
  const content = failed
    ? failed.answer
    : ended && !remaining.length && message.state !== "canceled"
      ? ""
      : answer;
  const failure = failed ? failed.reason : "";
  const live = message.state === "pending" || message.state === "streaming";
  const engineTurn = useEngineTurn(
    message.role === "assistant" ? message.invocationId : undefined,
    live,
  );
  const sideThread = useSideThread((state) => state.open);
  const engineHelpers = engineTurn?.helpers.length ? engineTurn.helpers : undefined;
  const helpers = engineHelpers ?? (message.subagents ?? []).map(mistyHelper);
  const openHelperId =
    sideThread?.kind === "helper" && sideThread.messageId === message.id
      ? sideThread.helperId
      : undefined;
  const shownProgress = helpers.length
    ? progress?.filter(
        (item) => item.type !== "tool" || !helpers.some((helper) => helper.id === item.id),
      )
    : progress;
  const thinking = engineTurn?.thinking.trim() ? engineTurn.thinking : (message.reasoning ?? "");
  const answering = engineTurn ? engineTurn.answering || engineTurn.ended || !live : true;
  const status = turnPhrase({
    progress,
    engine: engineTurn,
    writing: Boolean(content),
    waitingOnApp: message.appRequest?.state === "pending",
  });
  if (
    !content &&
    !ended &&
    !progress?.length &&
    !message.reasoning &&
    !message.appRequest &&
    !message.notebook &&
    !message.subagents?.length &&
    message.state !== "pending" &&
    message.state !== "streaming"
  )
    return null;
  if (message.role === "user") {
    if (message.source === "goal_continuation")
      return (
        <Text
          as="p"
          bare
          size="caption"
          tone="muted"
          className="mt-4 flex items-center justify-center gap-1.5"
        >
          <Flag aria-hidden="true" />
          Continued toward the goal
        </Text>
      );
    if (continuationEvent(content, message.source)) return null;
    const reply = splitReplyQuote(content);
    return <YouMessage {...props} content={content} reply={reply} />;
  }
  if (live && !props.steps?.length && !replyOpened(message, engineTurn)) return null;
  const stamp = messageStamp(message.createdAt);
  return (
    <AgentMessageFrame
      conversationId={props.conversationId}
      engine={props.agent?.engine}
      message={message}
      text={content}
      working={props.working}
      retryPrompt={props.retryPrompt}
      onRetry={props.onRetry}
      onReply={props.onReply}
      live={live}
      render={(bar, active, reactions) => (
        <ChannelMessage
          className="agent-message-assistant"
          data-state={message.state}
          data-message-id={message.id}
          avatar={<AgentAvatar agent={props.agent} />}
          name={props.agent?.name || "Misty"}
          time={stamp.time}
          timeFull={live ? stamp.full : replyDetails(message, stamp.full)}
          dateTime={message.createdAt}
          tools={bar}
          active={active}
        >
          <div className="min-w-0 max-w-209">
            {props.steps?.map((step) => (
              <EarlierReply key={step.id} message={step} />
            ))}
            {shownProgress?.length ? (
              <AgentProgress
                items={shownProgress}
                live={live}
                thinking={thinking ? { text: thinking, answering } : undefined}
              />
            ) : thinking ? (
              <EngineThinking text={thinking} answering={answering} />
            ) : null}
            <EngineHelpers
              helpers={helpers}
              openId={openHelperId}
              onOpen={(helper) =>
                useSideThread.getState().show({
                  kind: "helper",
                  conversationId: props.conversationId ?? "",
                  messageId: message.id,
                  runId: engineHelpers ? message.invocationId : undefined,
                  helperId: helper.id,
                })
              }
            />
            {engineTurn && message.invocationId ? (
              <EngineAsks
                runId={message.invocationId}
                turn={engineTurn}
                conversationId={props.conversationId}
                onSend={(prompt) => props.onRetry(prompt)}
              />
            ) : null}
            {message.folderGrants?.length ? (
              <GrantCards
                conversationId={props.conversationId}
                message={message}
                working={props.working}
                retryPrompt={props.retryPrompt}
                onRetry={props.onRetry}
              />
            ) : null}
            {message.notebook ? <AgentNotebookCard notebook={message.notebook} /> : null}
            {content && !live ? (
              <Text bare as="div" tone="default" className="mt-3 first:mt-0">
                <MistyMarkdown size="body">{content}</MistyMarkdown>
                <LinkPreviews text={content} />
              </Text>
            ) : null}
            {message.notes?.length && !live
              ? message.notes.map((note) => (
                  <Text key={note} as="p" bare size="meta" tone="muted" wrap className="mt-2">
                    {note}
                  </Text>
                ))
              : null}
            <AgentMessageChecklist
              conversationId={props.conversationId}
              invocationId={message.invocationId}
              running={live}
              hold={message.appRequest?.state === "pending" ? "waiting_for_you" : undefined}
            />
            {engineTurn?.todos.length ? (
              <EngineTasks todos={engineTurn.todos} note={engineTurn.todosNote} live={live} />
            ) : null}
            {live && !status.talking ? (
              <LiveStatus
                phrase={
                  message.runBy ? `${status.phrase} on ${message.runBy}'s computer` : status.phrase
                }
                waiting={status.waiting}
                since={status.since}
                tokens={message.usage?.output}
                output={runningOutput(progress)}
              />
            ) : null}
            {ended ? (
              <AgentRunOutcome
                message={message}
                remaining={remaining}
                failure={failure}
                retryPrompt={props.retryPrompt}
                working={props.working}
                onRetry={props.onRetry}
                ledger={ledger}
                conversationId={props.conversationId}
                onResume={
                  props.onResume && ((rows, only) => props.onResume?.(message.id, rows, only))
                }
                onLedgerChange={
                  props.onLedgerChange && ((rows) => props.onLedgerChange?.(message.id, rows))
                }
              />
            ) : null}
            {message.citations?.length ? (
              <div className="mt-3 flex flex-wrap gap-1.5">
                {message.citations.map((citation) => (
                  <Button key={citation.id} asChild size="sm" className="font-normal">
                    <Link to={citation.href}>{citation.title}</Link>
                  </Button>
                ))}
              </div>
            ) : null}
            {props.conversationId ? (
              <AgentAnsweredQuestions
                conversationId={props.conversationId}
                invocationId={message.invocationId}
              />
            ) : null}
            {reactions}
          </div>
        </ChannelMessage>
      )}
    />
  );
}

function YouMessage(
  props: AgentMessageProps & { content: string; reply: ReturnType<typeof splitReplyQuote> },
) {
  const { message, reply } = props;
  const you = useYou();
  const someoneElse = message.author && !message.author.mine ? message.author : undefined;
  const stamp = messageStamp(message.createdAt);
  return (
    <AgentMessageFrame
      conversationId={props.conversationId}
      engine={props.agent?.engine}
      message={message}
      text={props.content}
      working={props.working}
      resendable={
        !someoneElse && props.content === message.content.trim() && !message.attachments?.length
      }
      onRetry={props.onRetry}
      onEdit={someoneElse ? undefined : props.onEdit}
      onReply={props.onReply}
      render={(bar, active, reactions) => (
        <ChannelMessage
          className="agent-message-user"
          data-message-id={message.id}
          avatar={someoneElse ? <PersonFace person={someoneElse} /> : <YouFace you={you} />}
          name={someoneElse ? someoneElse.name : you.name}
          time={stamp.time}
          timeFull={stamp.full}
          dateTime={message.createdAt}
          tools={bar}
          active={active}
        >
          <Text bare as="div" size="body" tone="default" className="max-w-[72ch]">
            <MistyMessageAttachments attachments={message.attachments} />
            {reply.quote ? (
              <blockquote className="m-0 mb-2 border-l-2 pl-2.5">
                <Text
                  as="p"
                  size="meta"
                  tone="muted"
                  lines={3}
                  className="max-h-[3lh] leading-normal whitespace-pre-wrap"
                >
                  {reply.quote}
                </Text>
              </blockquote>
            ) : null}
            <CollapsibleText text={reply.body} />
          </Text>
          {reactions}
        </ChannelMessage>
      )}
    />
  );
}
