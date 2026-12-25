import { memo, useContext, useMemo } from "react";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { MistyMessageAttachments } from "@/features/agents/conversations/composer/MistyMessageAttachments";
import type { GlobalAiMessage } from "@misty/work/conversation/conversation_types";
import { LinkPreviews } from "@/features/files";
import { ChannelMessage, Text, isOutgoingConversationMessage } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentPicture";
import { messageStamp, PersonFace, useYou, YouFace } from "./AgentChatFaces";
import { AgentAnsweredQuestions } from "@/features/agents/plans/AgentAnsweredQuestions";
import { AgentMessageChecklist } from "@/features/agents/plans/AgentChecklist";
import { AgentProgress, runningOutput } from "@/features/agents/progress/AgentProgress";
import { continuationEvent } from "@misty/work/conversation/continuation_event";
import { splitUnfinished } from "@misty/work/progress/unfinished";
import { ProjectFolder } from "@/features/agents/progress/project_folder";
import { useMessageProgress } from "@/features/agents/progress/use_message_progress";
import { useChatFolders } from "@/features/agents/shared-folders/chat_folder";
import { replyDetails } from "@misty/work/conversation/reply_details";
import { AgentMessageFrame } from "./AgentMessageActions";
import { AgentRunOutcome } from "./AgentRunOutcome";
import { EngineThinking } from "./engine/EngineThinking";
import { EngineAsks } from "./engine/EngineTurnParts";
import { EngineHelpers } from "./engine/EngineHelpers";
import { TaskParentContext, useOpenHelper } from "./open_helper";
import { turnPhrase } from "@misty/work/progress/turn_model";
import { LiveStatus } from "./status/LiveStatus";
import { CollapsibleText, EarlierReply } from "./AgentTranscriptParts";
import { visibleConversationContent } from "@misty/work/conversation/conversation_turns";
import { currentFailureWords, splitFailure } from "@misty/work/conversation/failure_summary";
import { splitReplyQuote } from "@misty/work/conversation/reply_quote";
import { replyOpened } from "./agent_typing";
import { TurnItemsBody, useTurnItemsView } from "@/features/agents/turns/TurnItemsBody";
import { useTurnView } from "@/features/agents/turns/turn_items_store";
import { answerOf } from "@misty/work/turns/turn_items";
import { ForceStopCard } from "@/features/agents/turns/ForceStopCard";
import { engineDisplayName } from "@/features/agents/personal/engine_display_name";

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
    writing: Boolean(content),
    folder,
  });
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
    if (continuationEvent(content, message.source)) return null;
    const reply = splitReplyQuote(content);
    return <YouMessage {...props} content={content} reply={reply} />;
  }
  const ready =
    !live ||
    helpers.length > 0 ||
    Boolean(
      props.steps?.some(
        (step) => step.progress?.length || visibleConversationContent(step.content, step.role),
      ) ||
      (itemized
        ? body.segments.length || body.cards.length || body.thinking
        : content || thinking.trim()) ||
      replyOpened(message, view),
    );
  const stamp = messageStamp(message.createdAt);
  const checklist = (
    <AgentMessageChecklist
      conversationId={props.conversationId}
      invocationId={message.invocationId}
      running={live}
    />
  );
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
      render={(bar, active) => (
        <ChannelMessage
          ready={ready}
          outgoing={isOutgoingConversationMessage(
            { role: "agent", userId: message.author?.id ?? null },
            null,
          )}
          className="agent-message-assistant"
          data-parent-run={message.invocationId}
          data-state={message.state ?? "completed"}
          data-message-id={message.id}
          avatar={<AgentAvatar agent={props.agent} compact />}
          name={props.agent?.name || "Misty"}
          time={stamp.time}
          timeFull={live ? stamp.full : replyDetails(message, stamp.full)}
          dateTime={message.createdAt}
          tools={bar}
          active={active}
        >
          <ProjectFolder value={folder}>
            <div className="min-w-0 max-w-209">
              {props.steps?.map((step) => (
                <EarlierReply key={step.id} message={step} />
              ))}
              {itemized && message.invocationId ? (
                <TurnItemsBody
                  conversationId={props.conversationId}
                  runId={message.invocationId}
                  view={body}
                  live={live}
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
                  extras={checklist}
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
                <Text bare as="div" tone="default" className="mt-3 first:mt-0">
                  <div data-assistant-citation-source="reply">
                    <MistyMarkdown size="body">{content}</MistyMarkdown>
                  </div>
                  {!live && !ended && <LinkPreviews text={content} />}
                </Text>
              ) : null}
              {itemAnswer && !ended ? <LinkPreviews text={itemAnswer} /> : null}
              {itemized ? null : checklist}
              {live && !itemized && !status.talking ? (
                <LiveStatus
                  phrase={status.phrase}
                  kind={status.waiting ? "question" : status.kind}
                  waiting={status.waiting}
                  retrying={Boolean(view?.retry)}
                  since={status.since}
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
              {props.conversationId ? (
                <AgentAnsweredQuestions
                  conversationId={props.conversationId}
                  invocationId={message.invocationId}
                />
              ) : null}
            </div>
          </ProjectFolder>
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
  const viewerUserId = you.id || (message.author?.mine ? message.author.id : "__viewer__");
  const authorUserId = message.author ? message.author.id : viewerUserId;
  const outgoing = isOutgoingConversationMessage(
    { role: "human", userId: authorUserId },
    viewerUserId,
  );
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
      render={(bar, active) => (
        <ChannelMessage
          className="agent-message-user"
          outgoing={outgoing}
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
        </ChannelMessage>
      )}
    />
  );
}
