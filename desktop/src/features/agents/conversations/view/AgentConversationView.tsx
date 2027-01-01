import { Fragment, memo, useLayoutEffect, useMemo, useRef, type ReactNode } from "react";
import { Badge, Text } from "@misty-ui/desktop";
import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@misty/agent-kit/conversation/conversationTypes";
import { conversationTurns } from "@misty/agent-kit/conversation/conversationTurns";
import { AgentMessage } from "./AgentMessage";
import { AgentWelcome } from "./AgentWelcome";
import type { AgentProfile } from "@shared/schemas";
import { NewMessagesDivider, SummarizedDivider } from "./AgentTranscriptParts";
import { useOlderOutline, type OlderMessages } from "./olderOutline";
import { useNewLine } from "./readPosition";
import { waitingAgentsLabel } from "@features/agents/runs/threads/waitingAgents";
import { useTurnItemsStore } from "@features/agents/turns/turnItemsStore";
import { useChatFindStore } from "@features/agents/chat-find/findStore";
import { AllStepsContext } from "./allSteps";
import { buildMinimapItems, ChatTurnMinimap, MINIMAP_MIN_TURNS } from "./ChatTurnMinimap";
import {
  estimateMessageRowHeight,
  usePaintedChatRows,
  type PaintedChatRow,
} from "./usePaintedChatRows";

// Without `shrink-0` a long chat shrinks to its scroller and spills past the room kept for the composer.
const transcriptClass = [
  "agent-transcript relative flex min-h-full w-full shrink-0 flex-col pt-4 pb-6",
  "[&_:is(p,li,a,pre)]:[overflow-wrap:anywhere] [&_pre]:max-w-full [&_pre]:overflow-x-auto",
].join(" ");

function isLiveMessage(message: GlobalAiMessage | undefined): boolean {
  return message?.state === "pending" || message?.state === "streaming";
}

function MeasuredChatRow({
  rowKey,
  index,
  registerRow,
  children,
}: {
  readonly rowKey: string;
  readonly index: number;
  readonly registerRow: (key: string, index: number, node: HTMLDivElement | null) => void;
  readonly children: ReactNode;
}) {
  const nodeRef = useRef<HTMLDivElement | null>(null);
  useLayoutEffect(() => {
    const node = nodeRef.current;
    registerRow(rowKey, index, node);
    return () => registerRow(rowKey, index, null);
  }, [rowKey, index, registerRow]);
  return (
    <div ref={nodeRef} data-chat-row-key={rowKey}>
      {children}
    </div>
  );
}

export const AgentConversationView = memo(function AgentConversationView(props: {
  personal?: boolean;
  conversation?: GlobalAiConversation;
  agent?: AgentProfile;
  working: boolean;
  onRetry: (prompt: string) => void;
  onEdit?: (text: string) => void;
  onReply?: (quote: string, mine: boolean) => void;
  onNewThread?: (quote: string) => void;
  onFork?: (message: GlobalAiMessage) => void;
  /** What stands right under a turn, such as the cards of a Bot's job. Keep it the same between renders. */
  afterTurn?: (turn: { promptId?: string; answerId?: string }) => ReactNode;
  /** How many agents this conversation waits for before it goes on by itself. */
  waitingAgents?: number;
  /** Lets the outline reach what isn't loaded yet. Keep it the same between renders. */
  older?: OlderMessages;
  /** Keeps every step, its output and the reasoning open. */
  showAllSteps?: boolean;
}) {
  const conversationId = props.conversation?.id;
  const messages = props.conversation?.messages;
  const turns = useMemo(() => conversationTurns(messages ?? []), [messages]);
  const showAllSteps = props.showAllSteps ?? false;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  // Track turns holding active approvals, open questions, or open plans so windowing never unmounts them.
  const interactiveKey = useTurnItemsStore((state) => state.interactiveKey);
  const interactiveRunIds = useMemo(
    () => new Set(interactiveKey ? interactiveKey.split("\0") : []),
    [interactiveKey],
  );

  // Suspend windowing while ChatFind is open for this conversation so every loaded match,
  // regex hit, history recall, and older-page load count sees the complete transcript DOM.
  const findKey = useChatFindStore((state) => state.key);
  const findOpenForChat = Boolean(
    findKey &&
    (!conversationId || findKey.endsWith(`:${conversationId}`) || findKey === conversationId),
  );

  type TurnEntry = (typeof turns)[number];
  interface RowDescriptor {
    readonly row: PaintedChatRow;
    readonly turn: TurnEntry;
    readonly showAfterAndCompacted: boolean;
  }

  const rowDescriptors = useMemo<RowDescriptor[]>(() => {
    const list: RowDescriptor[] = [];
    const lastTurnIndex = turns.length - 1;
    turns.forEach((turn, turnIndex) => {
      const isLastTurn = turnIndex === lastTurnIndex;
      const runId = turn.answer?.invocationId;
      const hasInteractive = Boolean(runId && interactiveRunIds.has(runId));
      const hasTail = Boolean(turn.answer);
      if (turn.prompt) {
        list.push({
          turn,
          showAfterAndCompacted: !hasTail,
          row: {
            key: `p:${turn.prompt.id}`,
            turnKey: turn.key,
            turnIndex,
            messageId: turn.prompt.id,
            kind: "prompt",
            pinned: isLiveMessage(turn.prompt) || (isLastTurn && props.working),
            estimatedHeight: estimateMessageRowHeight(turn.prompt, {
              hasCompacted: !hasTail && Boolean(turn.compacted),
              detailed: showAllSteps,
            }),
          },
        });
      }
      if (turn.answer) {
        list.push({
          turn,
          showAfterAndCompacted: true,
          row: {
            key: `a:${turn.answer.id}`,
            turnKey: turn.key,
            turnIndex,
            messageId: turn.answer.id,
            kind: "answer",
            pinned: isLiveMessage(turn.answer) || hasInteractive || (isLastTurn && props.working),
            estimatedHeight: estimateMessageRowHeight(turn.answer, {
              stepCount: turn.steps.length,
              hasCompacted: Boolean(turn.compacted),
              detailed: showAllSteps,
            }),
          },
        });
      }
    });
    return list;
  }, [turns, interactiveRunIds, props.working, showAllSteps]);

  const paintedRows = useMemo(() => rowDescriptors.map((entry) => entry.row), [rowDescriptors]);

  const painted = usePaintedChatRows({
    conversationId,
    rows: paintedRows,
    viewModeKey: showAllSteps ? "all" : "default",
    suspendVirtualization: findOpenForChat,
    containerRef,
    listRef,
  });

  const newLineAbove = useNewLine(conversationId, messages);
  const outline = useOlderOutline(conversationId, messages, props.older, painted.jumpToMessage);
  const olderCount = outline.turns.length;
  const minimapItems = useMemo(
    () =>
      turns.length + olderCount >= MINIMAP_MIN_TURNS
        ? buildMinimapItems([...outline.turns, ...turns])
        : [],
    [olderCount, outline.turns, turns],
  );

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

  const sharedHandlers = {
    personal: props.personal,
    conversationId,
    agent: props.agent,
    working: props.working,
    onRetry: props.onRetry,
    onEdit: props.onEdit,
    onReply: props.onReply,
    onNewThread: props.onNewThread,
    onFork: props.onFork,
  };

  const renderDescriptor = (descriptor: RowDescriptor) => {
    const { turn, row, showAfterAndCompacted } = descriptor;
    return (
      <>
        {row.messageId === newLineAbove ? (
          <div className="mx-auto mt-4 w-full max-w-209 px-4">
            <NewMessagesDivider />
          </div>
        ) : null}
        {row.kind === "prompt" && turn.prompt ? (
          <AgentMessage message={turn.prompt} {...sharedHandlers} />
        ) : null}
        {row.kind === "answer" && turn.answer ? (
          <AgentMessage
            message={turn.answer}
            steps={turn.steps}
            retryPrompt={turn.prompt?.source === "by_itself" ? undefined : turn.prompt?.content}
            {...sharedHandlers}
          />
        ) : null}
        {showAfterAndCompacted
          ? props.afterTurn?.({ promptId: turn.prompt?.id, answerId: turn.answer?.id })
          : null}
        {showAfterAndCompacted && turn.compacted ? (
          <div className="mx-auto mt-4 w-full max-w-209 px-4">
            <SummarizedDivider />
          </div>
        ) : null}
      </>
    );
  };

  return (
    <AllStepsContext.Provider value={showAllSteps}>
      <div
        ref={containerRef}
        className={`${transcriptClass} ${props.personal ? "justify-start" : "justify-end"}`}
      >
        {minimapItems.length >= MINIMAP_MIN_TURNS ? (
          <div
            data-find-ignore=""
            className="pointer-events-none sticky top-0 z-[var(--stack-sticky)] h-0 w-full overflow-visible"
          >
            <ChatTurnMinimap
              items={minimapItems}
              olderCount={olderCount}
              activeIndex={olderCount + painted.activeTurnIndex}
              viewportHeight={painted.viewportHeight}
              viewportWidth={painted.viewportWidth}
              busy={outline.busy}
              onOpen={outline.open}
              onSelectTurn={(index) =>
                index < olderCount
                  ? outline.goTo(minimapItems[index]!.messageId)
                  : painted.jumpToTurn(index - olderCount)
              }
            />
          </div>
        ) : null}

        {props.personal ? null : (
          <AgentWelcome agent={props.agent} line="This is the start of the conversation." />
        )}

        <div ref={listRef} className="flex flex-col">
          {painted.segments.map((segment) => {
            if (segment.type === "spacer") {
              return (
                <div
                  key={segment.key}
                  aria-hidden="true"
                  data-chat-spacer=""
                  style={{ height: segment.height }}
                />
              );
            }
            const descriptor = rowDescriptors[segment.index];
            if (!descriptor) return null;
            if (!painted.virtualized) {
              return <Fragment key={segment.row.key}>{renderDescriptor(descriptor)}</Fragment>;
            }
            return (
              <MeasuredChatRow
                key={segment.row.key}
                rowKey={segment.row.key}
                index={segment.index}
                registerRow={painted.registerRow}
              >
                {renderDescriptor(descriptor)}
              </MeasuredChatRow>
            );
          })}
          {props.waitingAgents ? (
            <div className="mx-auto mt-2 w-full max-w-209 px-4" role="status">
              <Badge tone="blue">{waitingAgentsLabel(props.waitingAgents)}</Badge>
            </div>
          ) : null}
        </div>
      </div>
    </AllStepsContext.Provider>
  );
});
