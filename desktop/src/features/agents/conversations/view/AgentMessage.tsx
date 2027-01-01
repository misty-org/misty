import { memo, useContext, useEffect, useMemo, useState } from "react";
import { MistyMarkdown } from "@features/agents/runs/markdown/MistyMarkdown";
import { MistyMessageAttachments } from "@features/agents/conversations/composer/MistyMessageAttachments";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import { LinkPreviews } from "@features/files/access";
import { AgentTurn, Text, isOutgoingConversationMessage } from "@misty-ui/desktop";
import type { AgentProfile } from "@shared/schemas";
import { messageStamp, PersonFace, useYou } from "./AgentChatFaces";
import { AgentProgress, runningOutput } from "@features/agents/progress/AgentProgress";
import { continuationEvent } from "@misty/agent-kit/conversation/continuationEvent";
import { splitUnfinished } from "@misty/agent-kit/progress/unfinished";
import { ProjectFolder } from "@features/agents/progress/projectFolder";
import { useMessageProgress } from "@features/agents/progress/useMessageProgress";
import { useChatFolders } from "@features/agents/shared-folders/chatFolder";
import { replyDetails } from "@misty/agent-kit/conversation/replyDetails";
import {
  AgentMessageFrame,
  useMessageTurnActions,
  type TurnTruncatePreview,
} from "./AgentMessageActions";
import { InlineMessageEditor } from "./InlineMessageEditor";
import { AgentRunOutcome } from "./AgentRunOutcome";
import { EngineThinking } from "./engine/EngineThinking";
import { EngineAsks } from "./engine/EngineTurnParts";
import { EngineHelpers } from "./engine/EngineHelpers";
import { TaskParentContext, useOpenHelper } from "./openHelper";
import { turnPhrase } from "@misty/agent-kit/progress/turnModel";
import { LiveStatus } from "./status/LiveStatus";
import { CollapsibleText, EarlierReply } from "./AgentTranscriptParts";
import { visibleConversationContent } from "@misty/agent-kit/conversation/conversationTurns";
import { currentFailureWords, splitFailure } from "@misty/agent-kit/conversation/failureSummary";
import { splitReplyQuote, withReplyQuote } from "@misty/agent-kit/conversation/replyQuote";
import { WentOnMessage } from "./WentOnMessage";
import { TurnItemsBody, useTurnItemsView } from "@features/agents/turns/TurnItemsBody";
import { useTurnView } from "@features/agents/turns/turnItemsStore";
import { answerOf } from "@misty/agent-kit/turns/turnItems";
import { ForceStopCard } from "@features/agents/turns/ForceStopCard";
import { engineDisplayName } from "@features/agents/personal/engineDisplayName";

type AgentMessageProps = {
  personal?: boolean;
  conversationId?: string;
  agent?: AgentProfile;
  message: GlobalAiMessage;
  steps?: GlobalAiMessage[];
  retryPrompt?: string;
  working: boolean;
  onRetry: (prompt: string) => void;
  onEdit?: (text: string) => void;
  onReply?: (quote: string, mine: boolean) => void;
  onNewThread?: (quote: string) => void;
  onFork?: (message: GlobalAiMessage) => void;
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
  const activity = useMessageProgress(message);
  const shown = visibleConversationContent(message.content, message.role);
  const visible = message.state === "failed" ? currentFailureWords(shown) : shown;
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
  const view = useTurnView(message.role === "assistant" ? message.invocationId : undefined, live);
  const opened = useOpenHelper((state) => state.open);
  const taskParent = useContext(TaskParentContext);
  const chatFolder = useChatFolders((state) =>
    props.conversationId ? state.byConversation[props.conversationId]?.path : undefined,
  );
  const folder = useContext(ProjectFolder) ?? chatFolder;
  const items = useMemo(() => view?.items ?? [], [view]);
  const body = useTurnItemsView(items);
  const itemized = items.length > 0 && Boolean(message.invocationId);
  const helpers = view?.helpers ?? [];
  const openHelperId =
    opened &&
    opened.frame === taskParent?.scope &&
    opened.conversationId === props.conversationId &&
    opened.runId === message.invocationId &&
    opened.messageId === message.id
      ? opened.helperId
      : undefined;
  const helperRows = (
    <EngineHelpers
      helpers={helpers}
      openId={openHelperId}
      onOpen={(helper, alternate) =>
        useOpenHelper.getState().show(
          {
            frame: taskParent?.scope,
            conversationId: props.conversationId ?? "",
            messageId: message.id,
            runId: message.invocationId,
            helperId: helper.id,
          },
          alternate,
        )
      }
    />
  );
  const shownProgress = helpers.length
    ? activity?.filter(
        (item) => item.type !== "tool" || !helpers.some((helper) => helper.id === item.id),
      )
    : activity;
  const itemAnswer = useMemo(
    () => (itemized && !live ? answerOf(items) : ""),
    [itemized, live, items],
  );
  const thinking = view?.thinking.trim() ? view.thinking : (message.reasoning ?? "");
  const answering = view ? view.answering || !live : true;
  const status = turnPhrase({
    progress: activity,
    engine: view,
    writing: Boolean(content.trim()),
    folder,
  });
  const parsedCreatedAt = Date.parse(message.createdAt);
  const startedAt = Number.isFinite(parsedCreatedAt) ? parsedCreatedAt : undefined;
  if (
    !itemized &&
    !content &&
    !ended &&
    !activity?.length &&
    !message.reasoning &&
    message.state !== "pending" &&
    message.state !== "streaming"
  )
    return null;
  if (message.role === "user") {
    if (message.source === "by_itself") return <WentOnMessage message={message} />;
    if (continuationEvent(content, message.source)) return null;
    const reply = splitReplyQuote(content);
    return <YouMessage {...props} content={content} reply={reply} />;
  }
  const stamp = messageStamp(message.createdAt, undefined, true);
  return (
    <AgentMessageFrame
      conversationId={props.conversationId}
      engine={props.agent?.engine}
      message={message}
      text={content || itemAnswer}
      working={props.working}
      onRetry={props.onRetry}
      onReply={props.onReply}
      onNewThread={props.onNewThread}
      onFork={props.onFork}
      retryPrompt={props.retryPrompt}
      live={live}
      render={(bar, active) => (
        <AgentTurn
          className="agent-message-assistant"
          data-parent-run={message.invocationId}
          data-state={message.state ?? "completed"}
          data-message-id={message.id}
          name={props.agent?.name || "Misty"}
          time={stamp.time}
          timeFull={live ? stamp.full : replyDetails(message, stamp.full)}
          dateTime={message.createdAt}
          tools={bar}
          active={active}
        >
          <ProjectFolder value={folder}>
            <div className="flex min-w-0 flex-col gap-3">
              {props.steps?.map((step) => (
                <EarlierReply key={step.id} message={step} />
              ))}
              {itemized && message.invocationId ? (
                <TurnItemsBody
                  conversationId={props.conversationId}
                  runId={message.invocationId}
                  view={body}
                  live={live}
                  working={props.working}
                  startedAt={startedAt}
                  engine={view}
                  tokens={message.usage?.output}
                  helpers={helperRows}
                  asks={
                    view ? (
                      <EngineAsks
                        runId={message.invocationId}
                        turn={view}
                        conversationId={props.conversationId}
                        onSend={(prompt) => props.onRetry(prompt)}
                      />
                    ) : null
                  }
                />
              ) : (
                <>
                  {shownProgress?.length ? (
                    <AgentProgress
                      items={shownProgress}
                      live={live}
                      thinking={thinking ? { text: thinking, answering } : undefined}
                    />
                  ) : thinking ? (
                    <EngineThinking text={thinking} answering={answering} />
                  ) : null}
                  {helperRows}
                  {view && message.invocationId ? (
                    <EngineAsks
                      runId={message.invocationId}
                      turn={view}
                      conversationId={props.conversationId}
                      onSend={(prompt) => props.onRetry(prompt)}
                    />
                  ) : null}
                </>
              )}
              {content && !itemized ? (
                <Text bare as="div" tone="default">
                  <div data-assistant-citation-source="reply">
                    <MistyMarkdown size="body" streaming={live}>
                      {content}
                    </MistyMarkdown>
                  </div>
                  {!live && !ended && <LinkPreviews text={content} />}
                </Text>
              ) : null}
              {itemAnswer && !ended ? <LinkPreviews text={itemAnswer} /> : null}
              {live && !itemized && !status.talking ? (
                <LiveStatus
                  phrase={status.phrase}
                  kind={status.waiting ? "question" : status.kind}
                  waiting={status.waiting}
                  retrying={Boolean(view?.retry)}
                  since={status.since ?? startedAt}
                  tokens={message.usage?.output}
                  output={runningOutput(activity)}
                />
              ) : null}
              <ForceStopCard
                runId={message.invocationId}
                stopped={message.state === "canceled"}
                engineName={props.agent?.engine ? engineDisplayName(props.agent.engine) : ""}
              />
              {ended ? (
                <AgentRunOutcome
                  compact={props.personal && Boolean(content || itemAnswer || failure)}
                  message={message}
                  remaining={remaining}
                  failure={failure}
                  retryPrompt={props.retryPrompt}
                  working={props.working}
                  onRetry={props.onRetry}
                />
              ) : null}
            </div>
          </ProjectFolder>
        </AgentTurn>
      )}
    />
  );
}

function YouMessage(
  props: AgentMessageProps & { content: string; reply: ReturnType<typeof splitReplyQuote> },
) {
  const { message, reply } = props;
  const you = useYou();
  const turnActions = useMessageTurnActions();
  const someoneElse = message.author && !message.author.mine ? message.author : undefined;
  const viewerUserId = you.id || (message.author?.mine ? message.author.id : "__viewer__");
  const authorUserId = message.author ? message.author.id : viewerUserId;
  const outgoing = isOutgoingConversationMessage(
    { role: "human", userId: authorUserId },
    viewerUserId,
  );
  const stamp = messageStamp(message.createdAt, undefined, true);
  const canInlineEdit = !someoneElse && Boolean(turnActions?.onEditTurn);

  const [editing, setEditing] = useState(false);
  const [impact, setImpact] = useState<TurnTruncatePreview | null>(null);

  useEffect(() => {
    if (editing && props.working) setEditing(false);
  }, [editing, props.working]);

  const startInlineEdit = () => {
    if (!canInlineEdit || props.working) return;
    setImpact(null);
    setEditing(true);
    if (turnActions?.inspectTurnImpact) {
      void turnActions
        .inspectTurnImpact(message)
        .then((next) => setImpact(next))
        .catch(() => undefined);
    }
  };

  return (
    <AgentMessageFrame
      conversationId={props.conversationId}
      engine={props.agent?.engine}
      message={message}
      text={props.content}
      working={props.working}
      someoneElse={Boolean(someoneElse)}
      editing={editing}
      resendable={
        !someoneElse && props.content === message.content.trim() && !message.attachments?.length
      }
      onRetry={props.onRetry}
      onEdit={someoneElse ? undefined : props.onEdit}
      onStartInlineEdit={canInlineEdit ? startInlineEdit : undefined}
      onReply={props.onReply}
      onNewThread={props.onNewThread}
      render={(bar, active) => (
        <AgentTurn
          variant="prompt"
          className="agent-message-user"
          outgoing={outgoing}
          data-message-id={message.id}
          avatar={someoneElse ? <PersonFace person={someoneElse} /> : undefined}
          name={someoneElse ? someoneElse.name : you.name}
          time={stamp.time}
          timeFull={stamp.full}
          dateTime={message.createdAt}
          tools={bar}
          active={active}
        >
          <Text bare as="div" size="body" tone="default">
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
            {editing && turnActions?.onEditTurn ? (
              <InlineMessageEditor
                initialText={reply.body}
                impact={impact}
                onCancel={() => setEditing(false)}
                onSubmit={async (nextText, options) => {
                  const finalPrompt = reply.quote
                    ? withReplyQuote(reply.quote, nextText)
                    : nextText;
                  await turnActions.onEditTurn?.(message, finalPrompt, options);
                  setEditing(false);
                }}
              />
            ) : (
              <CollapsibleText text={reply.body} />
            )}
          </Text>
        </AgentTurn>
      )}
    />
  );
}
