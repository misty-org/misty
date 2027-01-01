import { memo, useEffect, useMemo, useState, type ReactNode } from "react";
import { ArrowRight, CornerDownRight, RotateCcw, Wrench } from "lucide-react";
import { Badge, BotIcon, Button, Pressable, Text } from "@misty-ui/desktop";
import { splitReplyQuote } from "@misty/agent-kit/conversation/replyQuote";
import { MistyMessageAttachments } from "@features/agents/composerControls";
import { waitingAgentsLabel } from "@features/agents/transcript";
import type { GlobalAiMessage } from "@features/agents/transcript";
import { MistyMarkdown } from "@features/agents";

export const BOT_REACTION_EMOJIS = ["👍", "❤️", "🎉", "😂", "🤔", "👀"] as const;

type ReactionMap = Record<string, Record<string, { person: boolean; bot: boolean }>>;

function reactionsKey(chatId: string) {
  return `misty.bot.reactions:${chatId}`;
}

export function readBotReactions(chatId: string): ReactionMap {
  try {
    const raw = window.localStorage.getItem(reactionsKey(chatId));
    return raw ? (JSON.parse(raw) as ReactionMap) : {};
  } catch {
    return {};
  }
}

export function toggleBotReaction(chatId: string, messageId: string, emoji: string): ReactionMap {
  const map = readBotReactions(chatId);
  const forMsg = { ...(map[messageId] ?? {}) };
  const existing = forMsg[emoji] ?? { person: false, bot: false };
  const nextEntry = { ...existing, person: !existing.person };
  if (!nextEntry.person && !nextEntry.bot) delete forMsg[emoji];
  else forMsg[emoji] = nextEntry;
  const next = { ...map, [messageId]: forMsg };
  try {
    window.localStorage.setItem(reactionsKey(chatId), JSON.stringify(next));
  } catch {}
  return next;
}

const VIEW_PREF_KEY = "misty.bot.detailedView";

function readBotDetailedView(botId: string): boolean {
  try {
    const raw = window.localStorage.getItem(`${VIEW_PREF_KEY}:${botId}`);
    return raw === "true";
  } catch {
    return false;
  }
}

/** Whether a Bot's chat shows every step or only what was said, kept for each Bot. */
export function useBotDetailedView(botId: string) {
  const [saved, setSaved] = useState(() => ({ botId, detailed: readBotDetailedView(botId) }));
  let shown = saved;
  if (saved.botId !== botId) {
    shown = { botId, detailed: readBotDetailedView(botId) };
    setSaved(shown);
  }
  const setDetailed = (detailed: boolean) => {
    setSaved({ botId, detailed });
    try {
      window.localStorage.setItem(`${VIEW_PREF_KEY}:${botId}`, String(detailed));
    } catch {}
  };
  return { detailed: shown.detailed, setDetailed };
}

export interface ParsedNextStep {
  label: string;
  prompt: string;
}

type ExtractedNextSteps = {
  cleanContent: string;
  steps: ParsedNextStep[];
  botReactions: string[];
  quotedSnippet?: string;
};

const NEXT_STEPS_CACHE_MAX = 256;
const nextStepsCache = new Map<string, ExtractedNextSteps>();

/** Parses structured next-step buttons from an assistant message (JSON comment, fenced block, or bullet list). */
export function extractNextSteps(content: string): ExtractedNextSteps {
  const cached = nextStepsCache.get(content);
  if (cached) {
    nextStepsCache.delete(content);
    nextStepsCache.set(content, cached);
    return cached;
  }
  let clean = content;
  const steps: ParsedNextStep[] = [];
  const botReactions: string[] = [];

  // Parse bot-emitted reaction markers e.g. [react:👍]
  clean = clean.replace(/\[react:(👍|❤️|🎉|😂|🤔|👀)\]/g, (_m, emoji: string) => {
    if (!botReactions.includes(emoji)) botReactions.push(emoji);
    return "";
  });

  // Parse HTML comment JSON: <!-- next_steps: [{"label":"...","prompt":"..."}] -->
  clean = clean.replace(/<!--\s*next_steps:\s*(\[[\s\S]*?\])\s*-->/gi, (_m, jsonStr: string) => {
    try {
      const arr = JSON.parse(jsonStr) as Array<string | { label?: string; prompt?: string }>;
      for (const item of arr) {
        if (typeof item === "string" && item.trim()) {
          steps.push({ label: item.trim(), prompt: item.trim() });
        } else if (item && typeof item === "object") {
          const label = (item.label ?? item.prompt ?? "").trim();
          const prompt = (item.prompt ?? item.label ?? "").trim();
          if (label && prompt) steps.push({ label, prompt });
        }
      }
    } catch {}
    return "";
  });

  // Parse fenced ```next-steps block
  clean = clean.replace(/```next[-_]steps\s*\n([\s\S]*?)```/gi, (_m, block: string) => {
    for (const line of block.split("\n")) {
      const trimmed = line.replace(/^[-*•]\s*/, "").trim();
      if (trimmed) steps.push({ label: trimmed, prompt: trimmed });
    }
    return "";
  });

  // Extract leading multi-line or single-line reply blockquote using splitReplyQuote
  const { quote, body } = splitReplyQuote(clean.trimStart());
  const quotedSnippet = quote
    ? quote.replace(/^\[quote:[^\]]+\]\s*/i, "").trim() || undefined
    : undefined;
  if (quote) {
    clean = body;
  }

  const result: ExtractedNextSteps = {
    cleanContent: clean.trim(),
    steps: steps.slice(0, 4),
    botReactions,
    quotedSnippet,
  };
  nextStepsCache.set(content, result);
  if (nextStepsCache.size > NEXT_STEPS_CACHE_MAX) {
    const oldest = nextStepsCache.keys().next().value;
    if (oldest !== undefined) nextStepsCache.delete(oldest);
  }
  return result;
}

export function NextStepsActionGroup({
  steps,
  disabled,
  onSend,
}: {
  steps: readonly ParsedNextStep[];
  disabled?: boolean;
  onSend(prompt: string): void;
}) {
  if (steps.length === 0) return null;
  return (
    <div className="mt-2 flex flex-wrap gap-1.5">
      {steps.map((step, idx) => (
        <Button
          key={`${step.label}-${idx}`}
          variant="secondary"
          size="sm"
          icon={ArrowRight}
          disabled={disabled}
          onClick={() => onSend(step.prompt)}
        >
          {step.label}
        </Button>
      ))}
    </div>
  );
}

/** Simple bubble-based Bot transcript with folded tool work, 6-emoji reactions, clickable quotes, and next-step chips. */
export const BotSimpleBubbleTranscript = memo(function BotSimpleBubbleTranscript({
  chatId,
  botId,
  botName,
  botAvatar,
  messages,
  working,
  disabled,
  onSendPrompt,
  onReplyMessage,
  onRetry,
  afterTurn,
  waitingAgents,
  onExpandDetailed,
}: {
  chatId: string;
  botId: string;
  botName: string;
  botAvatar?: string | null;
  messages: readonly GlobalAiMessage[];
  working: boolean;
  disabled?: boolean;
  onSendPrompt(prompt: string): void;
  onReplyMessage?: (msg: GlobalAiMessage) => void;
  onRetry?: (prompt: string) => void;
  afterTurn?: (turn: { promptId?: string; answerId?: string }) => ReactNode;
  waitingAgents?: number;
  onExpandDetailed(): void;
}) {
  const [reactions, setReactions] = useState<ReactionMap>(() => readBotReactions(chatId));
  const [highlightedId, setHighlightedId] = useState<string | null>(null);
  const [pickerFor, setPickerFor] = useState<string | null>(null);

  useEffect(() => {
    setReactions(readBotReactions(chatId));
    setHighlightedId(null);
    setPickerFor(null);
  }, [chatId]);

  const visibleMessages = useMemo(
    () => messages.filter((m) => m.role === "user" || m.role === "assistant"),
    [messages],
  );

  const jumpToQuote = (snippet: string, currentIdx: number) => {
    const clean = snippet.toLowerCase().replace(/\s+/g, " ").trim().slice(0, 60);
    if (!clean) return;
    let target: GlobalAiMessage | undefined;
    for (let index = currentIdx - 1; index >= 0; index -= 1) {
      const candidate = visibleMessages[index];
      if (!candidate) continue;
      const normalized = candidate.content.toLowerCase().replace(/\s+/g, " ");
      if (normalized.includes(clean)) {
        target = candidate;
        break;
      }
    }
    if (!target) return;
    setHighlightedId(target.id);
    const node = document.querySelector(`[data-bot-msg-id="${CSS.escape(target.id)}"]`);
    node?.scrollIntoView({ behavior: "smooth", block: "center" });
    window.setTimeout(() => setHighlightedId((cur) => (cur === target.id ? null : cur)), 2000);
  };

  const handleReact = (messageId: string, emoji: string) => {
    setReactions(toggleBotReaction(chatId, messageId, emoji));
    setPickerFor(null);
  };

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-3 px-4 pb-6">
      {visibleMessages.map((msg, idx) => {
        const isUser = msg.role === "user";
        const parsed = extractNextSteps(msg.content || "");
        const toolCount = msg.progress?.filter((item) => item.type === "tool").length ?? 0;
        const storedReactions = reactions[msg.id] ?? {};
        const mergedEmojis = new Set<string>([
          ...Object.keys(storedReactions),
          ...parsed.botReactions,
        ]);
        const isLastAssistant = !isUser && idx === visibleMessages.length - 1;
        const highlighted = highlightedId === msg.id;
        const nextMsg = visibleMessages[idx + 1];
        const isTurnEnd = !nextMsg || nextMsg.role === "user";
        let turnPrompt: GlobalAiMessage | undefined;
        if (!isUser) {
          for (let back = idx - 1; back >= 0; back -= 1) {
            if (visibleMessages[back]?.role === "user") {
              turnPrompt = visibleMessages[back];
              break;
            }
          }
        }
        const retryPrompt =
          !isUser && turnPrompt && turnPrompt.source !== "by_itself"
            ? turnPrompt.content
            : undefined;
        const showFailedRetry = Boolean(
          onRetry && retryPrompt && (msg.state === "failed" || msg.retryable),
        );
        const turnExtras =
          isTurnEnd && afterTurn
            ? isUser
              ? afterTurn({ promptId: msg.id })
              : afterTurn({ promptId: turnPrompt?.id, answerId: msg.id })
            : null;

        return (
          <div key={msg.id} className="flex flex-col gap-2">
            <div
              data-bot-msg-id={msg.id}
              className={`group flex flex-col gap-1 transition-colors ${isUser ? "items-end" : "items-start"} ${
                highlighted ? "rounded-lg bg-tone-blue/10 p-1" : ""
              }`}
            >
              <div
                className={`flex max-w-[85%] items-end gap-2 ${isUser ? "flex-row-reverse" : ""}`}
              >
                {!isUser ? (
                  <BotIcon
                    state={working && isLastAssistant ? "working" : "idle"}
                    seed={botId}
                    variant={botAvatar || undefined}
                    className="mb-1 size-6 shrink-0"
                  />
                ) : null}
                <div
                  className={`flex flex-col gap-1.5 rounded-2xl px-3.5 py-2.5 ${
                    isUser
                      ? "bg-tone-blue/15 text-[var(--workbench-foreground)]"
                      : "border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover text-[var(--workbench-foreground)]"
                  }`}
                >
                  {parsed.quotedSnippet ? (
                    <Pressable
                      onClick={() => jumpToQuote(parsed.quotedSnippet!, idx)}
                      className="flex items-center gap-1.5 rounded-md border-l-2 border-tone-blue bg-pane/60 px-2 py-1 text-left hover:bg-pane"
                    >
                      <Text bare size="caption" tone="muted">
                        <CornerDownRight />
                      </Text>
                      <Text size="caption" tone="muted" lines={2} className="whitespace-pre-line">
                        {parsed.quotedSnippet}
                      </Text>
                    </Pressable>
                  ) : null}

                  {!isUser && toolCount > 0 ? (
                    <Pressable
                      onClick={onExpandDetailed}
                      className="flex items-center gap-1.5 self-start rounded-full border border-[var(--workbench-divider)] bg-pane px-2.5 py-0.5"
                    >
                      <Text bare size="caption" tone="muted">
                        <Wrench />
                      </Text>
                      <Text size="caption" tone="muted">
                        {toolCount === 1 ? "1 tool step folded" : `${toolCount} tool steps folded`}
                      </Text>
                    </Pressable>
                  ) : null}

                  {msg.attachments?.length ? (
                    <MistyMessageAttachments attachments={msg.attachments} />
                  ) : null}

                  <div className="min-w-0">
                    {parsed.cleanContent ? (
                      <MistyMarkdown size="body">{parsed.cleanContent}</MistyMarkdown>
                    ) : working && isLastAssistant ? (
                      <Text size="meta" tone="muted">
                        {botName} is working…
                      </Text>
                    ) : null}
                  </div>

                  {showFailedRetry ? (
                    <div className="mt-1 flex items-center gap-2">
                      <Button
                        size="sm"
                        variant="secondary"
                        icon={RotateCcw}
                        disabled={disabled || working}
                        onClick={() => onRetry!(retryPrompt!)}
                      >
                        Retry
                      </Button>
                    </div>
                  ) : null}

                  {!isUser && isLastAssistant && parsed.steps.length > 0 ? (
                    <NextStepsActionGroup
                      steps={parsed.steps}
                      disabled={disabled || working}
                      onSend={onSendPrompt}
                    />
                  ) : null}
                </div>
              </div>

              <div className={`flex items-center gap-1 px-8 ${isUser ? "justify-end" : ""}`}>
                {[...mergedEmojis].map((emoji) => {
                  const entry = storedReactions[emoji];
                  const botMarked = parsed.botReactions.includes(emoji) || Boolean(entry?.bot);
                  const personMarked = Boolean(entry?.person);
                  const count = (botMarked ? 1 : 0) + (personMarked ? 1 : 0);
                  return (
                    <Pressable
                      key={emoji}
                      onClick={() => handleReact(msg.id, emoji)}
                      className={`flex items-center gap-1 rounded-full border px-1.5 py-0.5 ${
                        personMarked
                          ? "border-tone-blue/60 bg-tone-blue/15"
                          : "border-[var(--workbench-divider)] bg-pane"
                      }`}
                    >
                      <Text bare size="caption">
                        {emoji}
                      </Text>
                      {count > 1 ? (
                        <Text bare size="caption" className="tabular-nums">
                          {count}
                        </Text>
                      ) : null}
                    </Pressable>
                  );
                })}

                <div className="flex items-center gap-1 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                  <Pressable
                    className="rounded-full px-1.5 py-0.5 hover:bg-row-hover"
                    onClick={() => setPickerFor((cur) => (cur === msg.id ? null : msg.id))}
                  >
                    <Text bare size="caption" tone="muted">
                      + React
                    </Text>
                  </Pressable>
                  {onReplyMessage ? (
                    <Pressable
                      className="rounded-full px-1.5 py-0.5 hover:bg-row-hover"
                      onClick={() => onReplyMessage(msg)}
                    >
                      <Text bare size="caption" tone="muted">
                        Quote
                      </Text>
                    </Pressable>
                  ) : null}
                  {onRetry && retryPrompt && !showFailedRetry ? (
                    <Pressable
                      disabled={disabled || working}
                      className="rounded-full px-1.5 py-0.5 hover:bg-row-hover"
                      onClick={() => onRetry(retryPrompt)}
                    >
                      <Text bare size="caption" tone="muted">
                        Retry
                      </Text>
                    </Pressable>
                  ) : null}
                </div>
              </div>

              {pickerFor === msg.id ? (
                <div className="mx-8 flex items-center gap-1 rounded-full border border-[var(--workbench-divider)] bg-pane px-2 py-1 shadow-sm">
                  {BOT_REACTION_EMOJIS.map((emoji) => (
                    <Pressable
                      key={emoji}
                      onClick={() => handleReact(msg.id, emoji)}
                      className="rounded-full px-1.5 py-0.5 hover:bg-row-hover"
                    >
                      <Text bare size="control">
                        {emoji}
                      </Text>
                    </Pressable>
                  ))}
                </div>
              ) : null}
            </div>
            {turnExtras}
          </div>
        );
      })}
      {waitingAgents ? (
        <div className="mt-1 flex justify-start" role="status">
          <Badge tone="blue">{waitingAgentsLabel(waitingAgents)}</Badge>
        </div>
      ) : null}
    </div>
  );
});
