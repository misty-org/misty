import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Copy, MessagesSquare, Square, Volume2, X } from "lucide-react";
import {
  Badge,
  Button,
  FieldError,
  IconButton,
  Input,
  PaneLoading,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { MistyMarkdown } from "@features/agents/runs/markdown/MistyMarkdown";
import {
  ensureReadAloudProbed,
  stopReadAloud,
  toggleReadAloud,
  useIsReadingMessage,
  useReadAloudAvailable,
} from "./readAloud";
import {
  closeSideQuestion,
  executeSideQuestion,
  openSideQuestion,
  parseSideQuestionCommand,
  useSideQuestionStore,
  type RemoteSideQuestionRequest,
  type SideExchange,
  type SideHistoryTurn,
  type SideQuestionCommand,
} from "./sideQuestionStore";

export {
  closeSideQuestion,
  openSideQuestion,
  parseSideQuestionCommand,
  useSideQuestionStore,
  type RemoteSideQuestionRequest,
  type SideExchange,
  type SideHistoryTurn,
  type SideQuestionCommand,
};

export interface SideQuestionPanelProps {
  conversationId: string;
  workspaceId: string;
  account: string;
  title: string;
  folder?: string;
  spaceId?: string;
  engine?: string;
  agentId: string;
  runs: readonly ConversationTurn[];
  /** Whether the main thread currently has an active turn running. */
  mainWorking: boolean;
  /** Optional remote runner when the thread's checkout lives on another computer or SSH host. */
  runRemote?: (request: RemoteSideQuestionRequest) => Promise<{ text: string; error?: string }>;
}

/**
 * Compact side-question card for `/btw` and `/side` prompts (CHAT-23).
 * Executes in a forked (when idle) or ephemeral read-only side session so it never cancels,
 * queues onto, or mutates the main agent's running turn.
 */
export function SideQuestionPanel({
  conversationId,
  workspaceId,
  account,
  title,
  folder,
  spaceId,
  engine,
  agentId,
  runs,
  mainWorking,
  runRemote,
}: SideQuestionPanelProps) {
  const session = useSideQuestionStore((state) => state.byConversation[conversationId]);
  const [followUp, setFollowUp] = useState("");
  const abortRef = useRef<AbortController | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const readAloudAvailable = useReadAloudAvailable();

  const runningExchange = useMemo(
    () => session?.exchanges.find((item) => item.status === "running"),
    [session?.exchanges],
  );
  const latestAnswered = useMemo(
    () => [...(session?.exchanges ?? [])].reverse().find((item) => item.answer.trim()),
    [session?.exchanges],
  );
  const readAloudId = latestAnswered ? `side:${latestAnswered.id}` : "";
  const readingSide = useIsReadingMessage(readAloudId);

  useEffect(() => useSideQuestionStore.getState().addPanel(conversationId), [conversationId]);

  useEffect(() => {
    if (session?.open) ensureReadAloudProbed();
  }, [session?.open]);

  useEffect(() => {
    return () => {
      abortRef.current?.abort();
      abortRef.current = null;
    };
  }, [conversationId, session?.sideConversationId]);

  useEffect(() => {
    if (!session?.open) return;
    const node = bodyRef.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [session?.exchanges, session?.open]);

  useEffect(() => {
    if (session?.open && !session.pendingQuestion && !session.exchanges.length) {
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [
    session?.exchanges.length,
    session?.open,
    session?.pendingQuestion,
    session?.sideConversationId,
  ]);

  const ask = useCallback(
    async (rawQuestion: string) => {
      const question = rawQuestion.trim();
      if (!question) return;
      abortRef.current?.abort();
      const controller = new AbortController();
      abortRef.current = controller;
      try {
        await executeSideQuestion({
          conversationId,
          workspaceId,
          account,
          title,
          folder,
          spaceId,
          engine,
          agentId,
          runs,
          mainWorking,
          question,
          signal: controller.signal,
          runRemote,
        });
      } finally {
        if (abortRef.current === controller) abortRef.current = null;
      }
    },
    [
      account,
      agentId,
      conversationId,
      engine,
      folder,
      mainWorking,
      runRemote,
      runs,
      spaceId,
      title,
      workspaceId,
    ],
  );

  // Automatically dispatch any queued question from `/btw <question>` or `/side <question>`.
  useEffect(() => {
    if (!session?.open || !session.pendingQuestion) return;
    const next = useSideQuestionStore.getState().consumePending(conversationId);
    if (next) void ask(next);
  }, [ask, conversationId, session?.open, session?.pendingQuestion]);

  if (!session?.open) return null;

  const dismiss = () => {
    abortRef.current?.abort();
    abortRef.current = null;
    if (readingSide) void stopReadAloud();
    closeSideQuestion(conversationId);
  };

  const stopSide = () => {
    abortRef.current?.abort();
    abortRef.current = null;
  };

  const submitFollowUp = () => {
    const trimmed = followUp.trim();
    if (!trimmed || runningExchange) return;
    setFollowUp("");
    void ask(trimmed);
  };

  const handlePanelKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      dismiss();
    }
  };

  const handleInputKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      submitFollowUp();
    } else if (event.key === "Escape") {
      event.preventDefault();
      dismiss();
    }
  };

  const copyLatest = async () => {
    if (!latestAnswered?.answer.trim()) return;
    try {
      await navigator.clipboard.writeText(latestAnswered.answer);
      notify({ message: "Side answer copied." });
    } catch {
      notify({ tone: "error", message: "Couldn’t copy the side answer." });
    }
  };

  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="xl"
      raised
      role="region"
      aria-label="Side chat"
      className="flex min-w-0 flex-col gap-2.5 p-3"
      onKeyDown={handlePanelKeyDown}
    >
      <div className="flex min-w-0 items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <Text as="span" bare tone="muted" className="flex shrink-0 items-center">
            <MessagesSquare aria-hidden="true" />
          </Text>
          <Text as="span" bare size="control" weight="medium" tone="bright" className="shrink-0">
            Side chat
          </Text>
          {session.helper ? (
            <Text as="span" bare size="caption" tone="muted" className="truncate">
              {session.helper.title}
            </Text>
          ) : null}
          {session.mode === "forked" ? <Badge tone="blue">Forked</Badge> : null}
          {mainWorking ? (
            <Text as="span" bare size="caption" tone="muted">
              Main agent keeps running
            </Text>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {latestAnswered?.answer.trim() && !runningExchange && readAloudAvailable ? (
            <IconButton
              label={readingSide ? "Stop reading" : "Read answer aloud"}
              aria-pressed={readingSide}
              onClick={() =>
                void toggleReadAloud({
                  messageId: readAloudId,
                  conversationId,
                  text: latestAnswered.answer,
                })
              }
            >
              {readingSide ? <Square /> : <Volume2 />}
            </IconButton>
          ) : null}
          {latestAnswered?.answer.trim() ? (
            <IconButton label="Copy answer" onClick={() => void copyLatest()}>
              <Copy />
            </IconButton>
          ) : null}
          <IconButton size="sm" label="Close" onClick={dismiss}>
            <X />
          </IconButton>
        </div>
      </div>

      {session.exchanges.length > 0 ? (
        <div
          ref={bodyRef}
          className="misty-scrollbar-stable relative flex max-h-64 min-w-0 flex-col gap-3 overflow-y-auto pl-3 pr-1 before:pointer-events-none before:absolute before:inset-y-1 before:left-1 before:w-px before:rounded-full before:bg-control-active before:content-['']"
        >
          {session.exchanges.map((exchange) => (
            <div key={exchange.id} className="flex min-w-0 flex-col gap-1.5">
              <Surface tone="well" radius="md" className="px-2.5 py-1.5">
                <Text as="p" bare size="meta" tone="bright" wrap className="m-0">
                  {exchange.question}
                </Text>
              </Surface>
              {exchange.answer.trim() ? (
                <Text as="div" bare size="meta" tone="default" className="min-w-0">
                  <MistyMarkdown size="meta" streaming={exchange.status === "running"}>
                    {exchange.answer}
                  </MistyMarkdown>
                </Text>
              ) : exchange.status === "running" ? (
                <PaneLoading inline label="Waiting for reply" />
              ) : null}
              {exchange.error ? <FieldError message={exchange.error} /> : null}
              {exchange.status === "canceled" && !exchange.answer.trim() ? (
                <Text as="p" bare size="caption" tone="muted" wrap className="m-0">
                  Stopped before answering.
                </Text>
              ) : null}
            </div>
          ))}
        </div>
      ) : (
        <Text as="p" bare size="meta" tone="muted" wrap className="m-0">
          {session.helper
            ? "Ask about what this helper did without disturbing the main agent."
            : "Ask a quick side question using this conversation as context without disturbing the main agent."}
        </Text>
      )}

      <div className="flex min-w-0 items-center gap-2">
        <div className="min-w-0 flex-1">
          <Input
            wide
            ref={inputRef}
            value={followUp}
            disabled={Boolean(runningExchange)}
            onChange={(event) => setFollowUp(event.target.value)}
            onKeyDown={handleInputKeyDown}
            placeholder={session.exchanges.length > 0 ? "Ask a follow-up…" : "Ask a side question…"}
            aria-label="Side question"
          />
        </div>
        {runningExchange ? (
          <Button variant="quiet" onClick={stopSide}>
            Stop
          </Button>
        ) : (
          <Button variant="primary" disabled={!followUp.trim()} onClick={submitFollowUp}>
            Ask
          </Button>
        )}
      </div>
    </Surface>
  );
}
