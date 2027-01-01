import {
  useCallback,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { cn, Pressable, Spinner, Surface, Text } from "@misty-ui/desktop";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import { visibleConversationContent } from "@misty/agent-kit/conversation/conversationTurns";
import { splitReplyQuote } from "@misty/agent-kit/conversation/replyQuote";
import { firstMarkdownPlainLine } from "@features/agents/tools/orchestration/markdownPlainLine";

/** Minimum turns before the subtle left-edge jump strip appears (zero clutter on short chats). */
export const MINIMAP_MIN_TURNS = 4;

/** Minimum pane width before showing the jump strip so ultra-narrow splits stay unobstructed. */
const MINIMAP_MIN_PANE_WIDTH = 340;

/** From this pane width there is room for the strip beside the centered text, not only in its margin. */
const MINIMAP_ROOMY_PANE_WIDTH = 960;

/** A mark's height, and about half of the card's, to keep the card inside a short pane. */
const TICK_HEIGHT = 10;
const CARD_HALF_HEIGHT = 84;

const sentFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export interface ChatTurnMinimapItem {
  readonly key: string;
  readonly turnIndex: number;
  readonly messageId: string;
  readonly promptPreview: string;
  readonly replyPreview: string;
  readonly sentAt?: string;
  readonly state: "working" | "failed" | "stopped" | "done";
}

interface TurnSummarySource {
  readonly key: string;
  readonly prompt?: GlobalAiMessage;
  readonly answer?: GlobalAiMessage;
}

/** The words of a message without its Markdown, enough to fill the card. */
function plainWords(raw: string): string {
  return raw
    .replace(/```[\s\S]*?(?:```|$)/g, "\n")
    .slice(0, 600)
    .split("\n")
    .map((line) => firstMarkdownPlainLine(line, { skipLine: /^[\s|:-]*$/ }))
    .filter(Boolean)
    .join(" ")
    .replace(/\s+/g, " ")
    .slice(0, 320);
}

function promptSnippet(prompt: GlobalAiMessage | undefined, turnIndex: number): string {
  if (!prompt) return `Turn ${turnIndex + 1}`;
  if (prompt.source === "by_itself") return "Automatic continuation";
  const visible = visibleConversationContent(prompt.content, "user");
  const { body, quote } = splitReplyQuote(visible);
  const text = plainWords(body || quote || "");
  if (text) return text;
  if (prompt.attachments?.length) {
    return prompt.attachments.length === 1
      ? `Attached ${prompt.attachments[0]!.name || "a file"}`
      : `Attached ${prompt.attachments.length} files`;
  }
  return `Turn ${turnIndex + 1}`;
}

function replySnippet(answer: GlobalAiMessage | undefined): string {
  if (!answer) return "";
  if (answer.state === "pending" || answer.state === "streaming") return "Working";
  if (answer.state === "failed") return "Failed";
  if (answer.state === "canceled") return "Stopped";
  const visible = visibleConversationContent(answer.content, "assistant");
  return plainWords(visible);
}

function turnState(answer: GlobalAiMessage | undefined): ChatTurnMinimapItem["state"] {
  if (!answer) return "done";
  if (answer.state === "pending" || answer.state === "streaming") return "working";
  if (answer.state === "failed") return "failed";
  if (answer.state === "canceled") return "stopped";
  return "done";
}

const minimapPromptCache = new WeakMap<GlobalAiMessage, { turnIndex: number; text: string }>();
const minimapReplyCache = new WeakMap<
  GlobalAiMessage,
  { preview: string; state: ChatTurnMinimapItem["state"] }
>();

export function buildMinimapItems(turns: readonly TurnSummarySource[]): ChatTurnMinimapItem[] {
  return turns.map((turn, turnIndex) => {
    let promptPreview: string;
    if (turn.prompt) {
      const cached = minimapPromptCache.get(turn.prompt);
      if (cached && cached.turnIndex === turnIndex) {
        promptPreview = cached.text;
      } else {
        promptPreview = promptSnippet(turn.prompt, turnIndex);
        minimapPromptCache.set(turn.prompt, { turnIndex, text: promptPreview });
      }
    } else {
      promptPreview = promptSnippet(undefined, turnIndex);
    }

    let replyPreview: string;
    let state: ChatTurnMinimapItem["state"];
    if (turn.answer) {
      const cached = minimapReplyCache.get(turn.answer);
      if (cached) {
        replyPreview = cached.preview;
        state = cached.state;
      } else {
        replyPreview = replySnippet(turn.answer);
        state = turnState(turn.answer);
        minimapReplyCache.set(turn.answer, { preview: replyPreview, state });
      }
    } else {
      replyPreview = "";
      state = "done";
    }

    return {
      key: turn.key,
      turnIndex,
      messageId: turn.prompt?.id ?? turn.answer?.id ?? turn.key,
      promptPreview,
      replyPreview,
      sentAt: turn.prompt?.createdAt ?? turn.answer?.createdAt,
      state,
    };
  });
}

function resolveTickWindow(
  activeIndex: number,
  total: number,
  maxVisible: number,
): { start: number; end: number } {
  if (total <= maxVisible) return { start: 0, end: total };
  const half = Math.floor(maxVisible / 2);
  let start = Math.max(0, activeIndex - half);
  let end = start + maxVisible;
  if (end > total) {
    end = total;
    start = Math.max(0, end - maxVisible);
  }
  return { start, end };
}

function clamp(index: number, count: number): number {
  return Math.max(0, Math.min(index, count - 1));
}

function sentText(sentAt: string | undefined): string {
  const at = sentAt ? new Date(sentAt) : undefined;
  return at && !Number.isNaN(at.getTime()) ? sentFormat.format(at) : "";
}

function TurnCard({
  item,
  count,
  busy,
}: {
  readonly item: ChatTurnMinimapItem;
  readonly count: number;
  readonly busy: boolean;
}) {
  return (
    <Surface tone="card" edge="hairline" radius="xl" floating className="grid gap-1.5 px-3.5 py-3">
      <Text size="control" weight="medium" tone="bright" lines={2}>
        {item.promptPreview}
      </Text>
      {item.replyPreview ? (
        <Text
          size="meta"
          tone={item.state === "failed" || item.state === "working" ? item.state : "muted"}
          lines={3}
        >
          {item.replyPreview}
        </Text>
      ) : null}
      <span className="flex items-center justify-between gap-3">
        <span className="flex shrink-0 items-center gap-2">
          <Text size="caption" tone="muted" className="tabular-nums">
            {item.turnIndex + 1} of {count}
          </Text>
          {busy ? <Spinner label="Loading earlier turns" /> : null}
        </span>
        <Text size="caption" tone="muted" className="tabular-nums">
          {sentText(item.sentAt)}
        </Text>
      </span>
    </Surface>
  );
}

/**
 * Shows the turns past the marks in view, without moving the chat. It keeps its place when there
 * are none left that way, so the pointer stays on the strip and the marks don't jump back.
 */
function MoreTurns({
  way,
  more,
  roomy,
  onPoint,
  onMove,
}: {
  readonly way: "up" | "down";
  readonly more: boolean;
  readonly roomy: boolean;
  readonly onPoint: () => void;
  readonly onMove: () => void;
}) {
  return (
    <Text bare tone="muted">
      <Pressable
        wash={more ? "text" : undefined}
        tabIndex={-1}
        aria-hidden={!more}
        aria-label={way === "up" ? "Show earlier turns" : "Show later turns"}
        className={cn(
          "absolute left-0 flex h-5 items-center justify-center opacity-0 transition-opacity",
          way === "up" ? "bottom-full" : "top-full",
          roomy ? "w-6" : "w-4",
          more ? "group-hover/turns:opacity-100" : "cursor-default",
        )}
        // Focus stays where it was: the keyboard has the arrow keys, Home and End.
        onMouseDown={(event) => event.preventDefault()}
        onMouseEnter={onPoint}
        onClick={more ? onMove : undefined}
      >
        {way === "up" ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
      </Pressable>
    </Text>
  );
}

/**
 * A mark for each turn at the chat's left edge. Pointing at one shows a card with what was asked
 * and answered, and clicking it goes there.
 */
export function ChatTurnMinimap({
  items,
  activeIndex,
  viewportHeight,
  viewportWidth,
  olderCount = 0,
  busy = false,
  onOpen,
  onSelectTurn,
}: {
  readonly items: readonly ChatTurnMinimapItem[];
  readonly activeIndex: number;
  readonly viewportHeight: number;
  readonly viewportWidth: number;
  /** How many of the first items aren't loaded in the chat yet. */
  readonly olderCount?: number;
  /** Earlier turns are being read, or loaded to go to one. */
  readonly busy?: boolean;
  readonly onOpen?: () => void;
  readonly onSelectTurn: (turnIndex: number) => void;
}) {
  // Both are counted from the first loaded turn, so they stay on their turn when earlier ones come
  // in above. `anchor` is the turn the marks were moved to, by an arrow or the arrow keys.
  const [cursor, setCursor] = useState<number | null>(null);
  const [anchor, setAnchor] = useState<number | null>(null);
  const regionRef = useRef<HTMLDivElement | null>(null);
  const focusCursor = useRef(false);

  const resolvedActive = clamp(activeIndex, items.length);
  const cursorIndex = cursor === null ? null : clamp(cursor + olderCount, items.length);

  const show = useCallback(
    (index: number) => {
      setCursor(index - olderCount);
      onOpen?.();
    },
    [olderCount, onOpen],
  );

  const close = useCallback(() => {
    setCursor(null);
    setAnchor(null);
  }, []);

  // The mark the arrow keys went to may only just have come into view.
  useLayoutEffect(() => {
    if (!focusCursor.current) return;
    focusCursor.current = false;
    regionRef.current
      ?.querySelector<HTMLElement>(`[data-minimap-turn="${cursorIndex}"]`)
      ?.focus({ preventScroll: true });
  });

  const usableHeight = Math.max(144, Math.min(420, (viewportHeight || 640) - 180));
  const maxVisibleTicks = Math.max(8, Math.min(36, Math.floor(usableHeight / TICK_HEIGHT)));
  const center = anchor === null ? resolvedActive : clamp(anchor + olderCount, items.length);
  const tickWindow = useMemo(
    () => resolveTickWindow(center, items.length, maxVisibleTicks),
    [center, items.length, maxVisibleTicks],
  );
  const railItems = useMemo(
    () => items.slice(tickWindow.start, tickWindow.end),
    [items, tickWindow.start, tickWindow.end],
  );

  const pointAtArrow = () => {
    setCursor(null);
    onOpen?.();
  };

  /** Moves the marks by all but two of what is in view, so it's clear where they went on from. */
  const move = (way: -1 | 1) => {
    const start = clamp(tickWindow.start + way * (maxVisibleTicks - 2), items.length);
    setAnchor(start + Math.floor(maxVisibleTicks / 2) - olderCount);
  };

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLElement>) => {
    if (event.key === "Escape" && cursorIndex !== null) {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    const from = cursorIndex ?? resolvedActive;
    const targets: Partial<Record<string, number>> = {
      ArrowDown: from + 1,
      ArrowUp: from - 1,
      Home: 0,
      End: items.length - 1,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    const next = clamp(target, items.length);
    if (next < tickWindow.start || next >= tickWindow.end) setAnchor(next - olderCount);
    focusCursor.current = true;
    show(next);
  };

  if (items.length < MINIMAP_MIN_TURNS) return null;
  if (viewportWidth > 0 && viewportWidth < MINIMAP_MIN_PANE_WIDTH) return null;

  // On the left, clear of the scrollbar. Answers start there, so in a narrow pane it stays thinner
  // than the text's margin and never covers a word.
  const roomy = viewportWidth >= MINIMAP_ROOMY_PANE_WIDTH;

  // Position the jump strip centered vertically in the visible viewport above the composer dock.
  const visibleHeight = (viewportHeight || 640) - 96;
  const railTop = Math.max(56, Math.round(visibleHeight / 2));

  /** How far the card moves off its mark's middle to stay inside the pane. */
  const cardShift = (slot: number) => {
    const middle = railTop + (slot - (railItems.length - 1) / 2) * TICK_HEIGHT;
    const lowest = visibleHeight - CARD_HALF_HEIGHT;
    return Math.max(CARD_HALF_HEIGHT, Math.min(middle, lowest)) - middle;
  };

  return (
    <div
      className={cn(
        "pointer-events-none absolute top-0 flex items-center",
        roomy ? "left-2" : "left-0",
      )}
      style={{ height: railTop * 2 }}
    >
      <div
        ref={regionRef}
        data-find-ignore=""
        data-slot="chat-turn-minimap"
        role="navigation"
        aria-label="Conversation turns"
        className="group/turns pointer-events-auto relative flex flex-col items-start py-1 select-none"
        onMouseLeave={close}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget)) close();
        }}
        onKeyDown={handleKeyDown}
      >
        {items.length > maxVisibleTicks ? (
          <>
            <MoreTurns
              way="up"
              more={tickWindow.start > 0}
              roomy={roomy}
              onPoint={pointAtArrow}
              onMove={() => move(-1)}
            />
            <MoreTurns
              way="down"
              more={tickWindow.end < items.length}
              roomy={roomy}
              onPoint={pointAtArrow}
              onMove={() => move(1)}
            />
          </>
        ) : null}
        {railItems.map((item, slot) => {
          const isActive = item.turnIndex === resolvedActive;
          const isCursor = item.turnIndex === cursorIndex;
          const shift = cardShift(slot);
          const tickTone =
            item.state === "working"
              ? "working"
              : item.state === "failed"
                ? "failed"
                : isActive || isCursor
                  ? "bright"
                  : "muted";
          return (
            <div key={item.key} className="relative">
              <Pressable
                data-minimap-turn={item.turnIndex}
                tabIndex={item.turnIndex === (cursorIndex ?? resolvedActive) ? 0 : -1}
                aria-label={`Jump to turn ${item.turnIndex + 1}: ${item.promptPreview}`}
                aria-current={isActive ? "location" : undefined}
                className={cn(
                  "flex h-2.5 items-center justify-start",
                  roomy ? "w-6 pl-0.5" : "w-4 pl-1",
                )}
                onMouseEnter={() => show(item.turnIndex)}
                onFocus={() => show(item.turnIndex)}
                onClick={() => {
                  setAnchor(null);
                  onSelectTurn(item.turnIndex);
                }}
              >
                <Text bare tone={tickTone} className="block">
                  <span
                    aria-hidden="true"
                    className={cn(
                      "block h-0.5 rounded-full bg-current transition-all",
                      isActive
                        ? cn("opacity-100", roomy ? "w-4" : "w-2.5")
                        : isCursor
                          ? cn("opacity-85", roomy ? "w-3.5" : "w-2")
                          : cn("opacity-40", roomy ? "w-2" : "w-1.5"),
                    )}
                  />
                </Text>
              </Pressable>
              {isCursor ? (
                <div
                  className={cn(
                    "pointer-events-none absolute inset-y-0 left-full z-[var(--stack-float)] flex items-center pl-2",
                    roomy ? "w-80" : "w-72",
                  )}
                  style={{ top: shift, bottom: -shift }}
                >
                  <div className="min-w-0 flex-1">
                    <TurnCard item={item} count={items.length} busy={busy} />
                  </div>
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}
