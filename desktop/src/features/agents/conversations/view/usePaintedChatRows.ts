import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import { commitScrollPosition } from "@misty-ui/desktop";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";

/** Chats longer than this row count mount only viewport rows + overscan + pinned rows. */
export const VIRTUALIZE_ROW_THRESHOLD = 24;

/** Vertical overscan above and below the scroll viewport so fast scrolling stays seamless. */
const OVERSCAN_PX = 1400;

/** Tail rows mounted immediately on initial open before first layout measurement. */
const INITIAL_TAIL_ROWS = 18;

/** Fallback viewport height used before ResizeObserver reports the real scroller height. */
const FALLBACK_VIEWPORT_HEIGHT = 900;

/** Maximum distance from scroll bottom still treated as pinned to the end. */
const END_THRESHOLD_PX = 12;

/** Bounded cache of per-conversation measured row heights so tab switches stay instant. */
const MAX_CACHED_CONVERSATIONS = 24;
const conversationHeightCaches = new Map<string, Map<string, number>>();

function heightCacheFor(conversationKey: string): Map<string, number> {
  const existing = conversationHeightCaches.get(conversationKey);
  if (existing) {
    // Refresh LRU order.
    conversationHeightCaches.delete(conversationKey);
    conversationHeightCaches.set(conversationKey, existing);
    return existing;
  }
  const fresh = new Map<string, number>();
  conversationHeightCaches.set(conversationKey, fresh);
  if (conversationHeightCaches.size > MAX_CACHED_CONVERSATIONS) {
    const oldest = conversationHeightCaches.keys().next().value;
    if (oldest !== undefined) conversationHeightCaches.delete(oldest);
  }
  return fresh;
}

export interface PaintedChatRow {
  readonly key: string;
  readonly turnKey: string;
  readonly turnIndex: number;
  readonly messageId: string;
  readonly kind: "prompt" | "answer";
  /** Pinned rows stay mounted outside the viewport (streaming, open questions/plans, jump target). */
  readonly pinned: boolean;
  readonly estimatedHeight: number;
}

export type PaintedSegment =
  | { readonly type: "spacer"; readonly key: string; readonly height: number }
  | { readonly type: "row"; readonly index: number; readonly row: PaintedChatRow };

export function estimateMessageRowHeight(
  message: GlobalAiMessage,
  options?: { stepCount?: number; hasCompacted?: boolean; detailed?: boolean },
): number {
  const content = message.content ?? "";
  const lineBreaks = (content.match(/\n/g) ?? []).length;
  const wrappedLines = Math.max(1, Math.ceil(content.length / 78) + lineBreaks);
  if (message.role === "user") {
    const attachmentHeight = (message.attachments?.length ?? 0) * 96;
    const base = 76 + Math.min(wrappedLines, 14) * 22 + attachmentHeight;
    return Math.max(72, Math.min(560, base));
  }
  const progressCount = (message.progress?.length ?? 0) + (options?.stepCount ?? 0);
  const progressHeight = progressCount * (options?.detailed ? 88 : 26);
  const reasoningHeight = message.reasoning ? (options?.detailed ? 140 : 32) : 0;
  const compactedHeight = options?.hasCompacted ? 44 : 0;
  const textHeight = Math.min(wrappedLines, 32) * 24;
  return Math.max(
    88,
    Math.min(1200, 96 + textHeight + progressHeight + reasoningHeight + compactedHeight),
  );
}

export function findTranscriptScroller(element: HTMLElement | null): HTMLElement | null {
  for (let current = element?.parentElement ?? null; current; current = current.parentElement) {
    const style = window.getComputedStyle(current);
    if (/(auto|scroll|overlay)/.test(style.overflowY)) return current;
  }
  return null;
}

function buildOffsets(
  rows: readonly PaintedChatRow[],
  cache: Map<string, number>,
  viewModeKey: string,
): Float64Array {
  const offsets = new Float64Array(rows.length + 1);
  for (let i = 0; i < rows.length; i += 1) {
    const row = rows[i]!;
    const measured = cache.get(`${viewModeKey}:${row.key}`);
    offsets[i + 1] = offsets[i]! + (measured ?? row.estimatedHeight);
  }
  return offsets;
}

/** First index `i` in `[0, count - 1]` whose bottom `offsets[i + 1]` is `>= target`. */
function lowerBoundRow(offsets: Float64Array, count: number, target: number): number {
  if (count <= 0) return 0;
  let low = 0;
  let high = count - 1;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (offsets[mid + 1]! < target) low = mid + 1;
    else high = mid;
  }
  return low;
}

/** First index `i` in `[0, count]` whose top `offsets[i]` is `> target`. */
function upperBoundRow(offsets: Float64Array, count: number, target: number): number {
  if (count <= 0) return 0;
  let low = 0;
  let high = count;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (offsets[mid]! <= target) low = mid + 1;
    else high = mid;
  }
  return low;
}

function measureListTop(listEl: HTMLElement | null, scroller: HTMLElement): number {
  if (!listEl) return 0;
  const listRect = listEl.getBoundingClientRect();
  const scrollerRect = scroller.getBoundingClientRect();
  return Math.max(0, listRect.top - scrollerRect.top + scroller.scrollTop);
}

interface WindowRange {
  readonly start: number;
  readonly end: number;
}

function initialWindow(count: number): WindowRange {
  if (count <= VIRTUALIZE_ROW_THRESHOLD) return { start: 0, end: count };
  return { start: Math.max(0, count - INITIAL_TAIL_ROWS), end: count };
}

export function usePaintedChatRows(options: {
  readonly conversationId: string | undefined;
  readonly rows: readonly PaintedChatRow[];
  readonly viewModeKey: string;
  readonly suspendVirtualization: boolean;
  readonly containerRef: RefObject<HTMLElement | null>;
  readonly listRef: RefObject<HTMLElement | null>;
}) {
  const { conversationId, rows, viewModeKey, suspendVirtualization, containerRef, listRef } =
    options;
  const conversationKey = conversationId || "__ephemeral__";
  const heightCache = useMemo(() => heightCacheFor(conversationKey), [conversationKey]);

  const [scroller, setScroller] = useState<HTMLElement | null>(null);
  const [viewport, setViewport] = useState({ width: 0, height: 0 });
  const [windowRange, setWindowRange] = useState<WindowRange>(() => initialWindow(rows.length));
  const [activeTurnIndex, setActiveTurnIndex] = useState(() =>
    rows.length ? rows[rows.length - 1]!.turnIndex : 0,
  );
  const [atEnd, setAtEnd] = useState(true);
  const [pinnedJumpKey, setPinnedJumpKey] = useState<string | null>(null);
  const [layoutVersion, setLayoutVersion] = useState(0);

  // Track conversation / prepend / append transitions in React state (StrictMode-safe) so
  // prepending older pages shifts the window synchronously in the same render as `scrollTop`.
  const [tracked, setTracked] = useState(() => ({
    conversationKey,
    firstKey: rows[0]?.key ?? "",
    count: rows.length,
  }));

  const currentFirstKey = rows[0]?.key ?? "";
  if (
    tracked.conversationKey !== conversationKey ||
    tracked.firstKey !== currentFirstKey ||
    tracked.count !== rows.length
  ) {
    const prevConversation = tracked.conversationKey;
    const prevFirstKey = tracked.firstKey;
    const prevCount = tracked.count;
    setTracked({
      conversationKey,
      firstKey: currentFirstKey,
      count: rows.length,
    });

    if (prevConversation !== conversationKey) {
      const next = initialWindow(rows.length);
      if (windowRange.start !== next.start || windowRange.end !== next.end) {
        setWindowRange(next);
      }
      const lastTurn = rows.length ? rows[rows.length - 1]!.turnIndex : 0;
      if (activeTurnIndex !== lastTurn) setActiveTurnIndex(lastTurn);
      if (!atEnd) setAtEnd(true);
      if (pinnedJumpKey !== null) setPinnedJumpKey(null);
    } else if (prevFirstKey && currentFirstKey && prevFirstKey !== currentFirstKey) {
      const shifted = rows.findIndex((row) => row.key === prevFirstKey);
      if (shifted > 0) {
        const nextStart = Math.min(rows.length, windowRange.start + shifted);
        const nextEnd = Math.min(rows.length, windowRange.end + shifted);
        if (nextStart !== windowRange.start || nextEnd !== windowRange.end) {
          setWindowRange({ start: nextStart, end: nextEnd });
        }
      }
    } else if (prevCount !== rows.length) {
      const grew = rows.length > prevCount;
      if (grew && atEnd) {
        const nextStart = Math.max(
          0,
          rows.length - Math.max(INITIAL_TAIL_ROWS, windowRange.end - windowRange.start),
        );
        if (windowRange.start !== nextStart || windowRange.end !== rows.length) {
          setWindowRange({ start: nextStart, end: rows.length });
        }
        const lastTurn = rows.length ? rows[rows.length - 1]!.turnIndex : 0;
        if (activeTurnIndex !== lastTurn) setActiveTurnIndex(lastTurn);
      } else if (windowRange.end > rows.length) {
        const nextEnd = rows.length;
        const nextStart = Math.min(windowRange.start, nextEnd);
        if (windowRange.start !== nextStart || windowRange.end !== nextEnd) {
          setWindowRange({ start: nextStart, end: nextEnd });
        }
      }
    }
  }

  const virtualized = !suspendVirtualization && rows.length > VIRTUALIZE_ROW_THRESHOLD;

  const offsets = useMemo(
    () => buildOffsets(rows, heightCache, viewModeKey),
    // `layoutVersion` triggers recomputation when ResizeObserver records new row heights.
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the cache is changed in place, so its version stands for it
    [rows, heightCache, viewModeKey, layoutVersion],
  );

  // Refs shared with scroll and ResizeObserver callbacks (updated in layout effect).
  const rowsRef = useRef(rows);
  const offsetsRef = useRef(offsets);
  const viewModeKeyRef = useRef(viewModeKey);
  const heightCacheRef = useRef(heightCache);
  const scrollerRef = useRef(scroller);
  const atEndRef = useRef(atEnd);
  useLayoutEffect(() => {
    rowsRef.current = rows;
    offsetsRef.current = offsets;
    viewModeKeyRef.current = viewModeKey;
    heightCacheRef.current = heightCache;
    scrollerRef.current = scroller;
    atEndRef.current = atEnd;
  });
  const firstVisibleRowRef = useRef(0);
  const jumpingRef = useRef(false);
  const jumpTimerRef = useRef<number | null>(null);
  const jumpRafRef = useRef<number | null>(null);

  // Discover the scroll ancestor once mounted.
  useLayoutEffect(() => {
    const found = findTranscriptScroller(containerRef.current);
    setScroller((current) => (current === found ? current : found));
  }, [containerRef, conversationKey]);

  // A long chat keeps the reader's place itself when a row above changes height. The browser's own
  // correction on top of that moves the page twice, which can add and remove the same rows forever.
  useLayoutEffect(() => {
    if (!scroller || !virtualized) return;
    scroller.style.overflowAnchor = "none";
    return () => {
      scroller.style.overflowAnchor = "";
    };
  }, [scroller, virtualized]);

  // Compute visible slice and active turn from current scroll position.
  const syncFromScroll = useCallback(() => {
    const el = scrollerRef.current;
    const currentRows = rowsRef.current;
    if (!el || currentRows.length === 0) return;

    const clientHeight = el.clientHeight || FALLBACK_VIEWPORT_HEIGHT;
    const maxScrollTop = Math.max(0, el.scrollHeight - clientHeight);
    const isAtEnd =
      maxScrollTop <= END_THRESHOLD_PX || el.scrollTop >= maxScrollTop - END_THRESHOLD_PX;
    atEndRef.current = isAtEnd;
    setAtEnd((prev) => (prev === isAtEnd ? prev : isAtEnd));

    const currentOffsets = offsetsRef.current;
    const listTop = measureListTop(listRef.current, el);
    const relativeScrollTop = Math.max(0, el.scrollTop - listTop);

    const firstVisible = lowerBoundRow(currentOffsets, currentRows.length, relativeScrollTop);
    firstVisibleRowRef.current = firstVisible;

    // Active turn indicator for the minimap: last turn when following bottom, otherwise
    // the turn crossing the upper third of the viewport.
    const nextActiveTurn = isAtEnd
      ? currentRows[currentRows.length - 1]!.turnIndex
      : currentRows[
          lowerBoundRow(
            currentOffsets,
            currentRows.length,
            relativeScrollTop + Math.min(160, clientHeight * 0.28),
          )
        ]!.turnIndex;
    setActiveTurnIndex((prev) => (prev === nextActiveTurn ? prev : nextActiveTurn));

    if (currentRows.length <= VIRTUALIZE_ROW_THRESHOLD) {
      setWindowRange((prev) =>
        prev.start === 0 && prev.end === currentRows.length
          ? prev
          : { start: 0, end: currentRows.length },
      );
      return;
    }

    const start = lowerBoundRow(
      currentOffsets,
      currentRows.length,
      Math.max(0, relativeScrollTop - OVERSCAN_PX),
    );
    const end = upperBoundRow(
      currentOffsets,
      currentRows.length,
      relativeScrollTop + clientHeight + OVERSCAN_PX,
    );
    const clampedEnd = Math.min(currentRows.length, Math.max(start + 1, end));
    setWindowRange((prev) =>
      prev.start === start && prev.end === clampedEnd ? prev : { start, end: clampedEnd },
    );
  }, [listRef]);

  // Observe scroller scroll events and viewport size changes.
  useEffect(() => {
    if (!scroller) return;
    let rafId = 0;
    const schedule = () => {
      if (rafId) return;
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        syncFromScroll();
      });
    };

    const updateViewport = () => {
      const nextWidth = Math.round(scroller.clientWidth);
      const nextHeight = Math.round(scroller.clientHeight);
      if (nextWidth <= 0 && nextHeight <= 0) return;
      setViewport((prev) =>
        prev.width === nextWidth && prev.height === nextHeight
          ? prev
          : { width: nextWidth, height: nextHeight },
      );
      schedule();
    };

    updateViewport();
    scroller.addEventListener("scroll", schedule, { passive: true });
    scroller.addEventListener("misty:scroll-position", schedule, { passive: true });
    const resizeObserver =
      typeof ResizeObserver === "undefined" ? null : new ResizeObserver(updateViewport);
    resizeObserver?.observe(scroller);

    return () => {
      scroller.removeEventListener("scroll", schedule);
      scroller.removeEventListener("misty:scroll-position", schedule);
      resizeObserver?.disconnect();
      if (rafId) cancelAnimationFrame(rafId);
    };
  }, [scroller, syncFromScroll]);

  // Re-sync active turn and window whenever rows or view mode change.
  useEffect(() => {
    if (!scroller) return;
    const frame = requestAnimationFrame(syncFromScroll);
    return () => cancelAnimationFrame(frame);
  }, [scroller, rows, viewModeKey, syncFromScroll]);

  // Shared ResizeObserver measuring every mounted chat row for accurate spacers & scroll anchoring.
  const elementMetaRef = useRef(new WeakMap<Element, { key: string; index: number }>());
  const rowElementsRef = useRef(new Map<string, HTMLDivElement>());
  const rowObserverRef = useRef<ResizeObserver | null>(null);
  const versionRafRef = useRef(0);

  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      const el = scrollerRef.current;
      // Ignore measurements while the pane/tab is hidden (`display: none`).
      if (el && el.clientHeight === 0) return;
      const cache = heightCacheRef.current;
      const modePrefix = `${viewModeKeyRef.current}:`;
      const currentRows = rowsRef.current;
      let changed = false;
      let anchorDelta = 0;

      for (const entry of entries) {
        const meta = elementMetaRef.current.get(entry.target);
        if (!meta) continue;
        const boxHeight = entry.borderBoxSize?.[0]?.blockSize ?? entry.contentRect.height;
        const measured = Math.round(boxHeight);
        if (measured <= 0) continue;

        const cacheKey = `${modePrefix}${meta.key}`;
        const prev = cache.get(cacheKey) ?? currentRows[meta.index]?.estimatedHeight ?? measured;
        if (Math.abs(measured - prev) < 1) continue;

        cache.set(cacheKey, measured);
        changed = true;

        // If a row strictly above the visible viewport resolves to a different height while
        // the user is reading history (not following bottom), shift scrollTop by the delta so
        // the messages on screen stay completely stationary.
        if (
          el &&
          !atEndRef.current &&
          !jumpingRef.current &&
          meta.index < firstVisibleRowRef.current
        ) {
          anchorDelta += measured - prev;
        }
      }

      if (anchorDelta !== 0 && el) {
        el.scrollTop = Math.max(0, el.scrollTop + anchorDelta);
        commitScrollPosition(el);
      }

      if (changed && !versionRafRef.current) {
        versionRafRef.current = requestAnimationFrame(() => {
          versionRafRef.current = 0;
          setLayoutVersion((v) => v + 1);
          syncFromScroll();
        });
      }
    });

    rowObserverRef.current = observer;
    for (const node of rowElementsRef.current.values()) {
      observer.observe(node);
    }

    return () => {
      observer.disconnect();
      rowObserverRef.current = null;
      if (versionRafRef.current) {
        cancelAnimationFrame(versionRafRef.current);
        versionRafRef.current = 0;
      }
    };
  }, [syncFromScroll]);

  const registerRow = useCallback((key: string, index: number, node: HTMLDivElement | null) => {
    const existing = rowElementsRef.current.get(key);
    if (existing && existing !== node) {
      rowObserverRef.current?.unobserve(existing);
      rowElementsRef.current.delete(key);
    }
    if (!node) return;
    elementMetaRef.current.set(node, { key, index });
    rowElementsRef.current.set(key, node);
    rowObserverRef.current?.observe(node);
  }, []);

  // Clean up any jump settle timers on unmount.
  useEffect(() => {
    return () => {
      if (jumpTimerRef.current !== null) window.clearTimeout(jumpTimerRef.current);
      if (jumpRafRef.current !== null) cancelAnimationFrame(jumpRafRef.current);
    };
  }, []);

  const jumpToRowIndex = useCallback(
    (targetIndex: number) => {
      const currentRows = rowsRef.current;
      const el = scrollerRef.current;
      if (!el || targetIndex < 0 || targetIndex >= currentRows.length) return;

      const targetRow = currentRows[targetIndex]!;
      const isLastTurn =
        targetRow.turnIndex === currentRows[currentRows.length - 1]!.turnIndex &&
        targetIndex === currentRows.length - 1;

      if (jumpTimerRef.current !== null) window.clearTimeout(jumpTimerRef.current);
      if (jumpRafRef.current !== null) cancelAnimationFrame(jumpRafRef.current);

      jumpingRef.current = true;
      setPinnedJumpKey(targetRow.key);
      setActiveTurnIndex(targetRow.turnIndex);

      const listTop = measureListTop(listRef.current, el);
      const estimatedTop = Math.max(0, listTop + offsetsRef.current[targetIndex]! - 16);
      el.scrollTop = isLastTurn ? el.scrollHeight : estimatedTop;
      commitScrollPosition(el);

      // Immediately move the window around the jump target so surrounding turns mount in one commit.
      if (currentRows.length > VIRTUALIZE_ROW_THRESHOLD) {
        const half = Math.ceil(INITIAL_TAIL_ROWS / 2);
        const start = Math.max(0, targetIndex - half);
        const end = Math.min(currentRows.length, targetIndex + half);
        setWindowRange({ start, end });
      }

      // Refine alignment once the target row is mounted and laid out.
      const refine = (remainingAttempts: number) => {
        jumpRafRef.current = requestAnimationFrame(() => {
          jumpRafRef.current = null;
          const scrollerNow = scrollerRef.current;
          if (!scrollerNow) return;
          const targetEl =
            rowElementsRef.current.get(targetRow.key) ??
            scrollerNow.querySelector<HTMLElement>(
              `[data-message-id="${CSS.escape(targetRow.messageId)}"]`,
            );
          if (targetEl) {
            const scrollerRect = scrollerNow.getBoundingClientRect();
            const targetRect = targetEl.getBoundingClientRect();
            const delta = targetRect.top - scrollerRect.top - 16;
            if (Math.abs(delta) > 4) {
              scrollerNow.scrollTop = Math.max(0, scrollerNow.scrollTop + delta);
              commitScrollPosition(scrollerNow);
            }
          }
          if (remainingAttempts > 1) {
            refine(remainingAttempts - 1);
          } else {
            syncFromScroll();
            jumpTimerRef.current = window.setTimeout(() => {
              jumpTimerRef.current = null;
              jumpingRef.current = false;
              setPinnedJumpKey(null);
            }, 220);
          }
        });
      };
      refine(2);
    },
    [listRef, syncFromScroll],
  );

  const jumpToTurn = useCallback(
    (turnIndex: number) => {
      const idx = rowsRef.current.findIndex((row) => row.turnIndex === turnIndex);
      if (idx >= 0) jumpToRowIndex(idx);
    },
    [jumpToRowIndex],
  );

  const jumpToMessage = useCallback(
    (messageId: string) => {
      const idx = rowsRef.current.findIndex((row) => row.messageId === messageId);
      if (idx >= 0) jumpToRowIndex(idx);
    },
    [jumpToRowIndex],
  );

  const segments = useMemo<PaintedSegment[]>(() => {
    if (!virtualized) {
      return rows.map((row, index) => ({ type: "row", index, row }));
    }
    const result: PaintedSegment[] = [];
    let spacerStart = -1;
    let spacerHeight = 0;

    const flushSpacer = (endIndex: number) => {
      if (spacerStart >= 0 && spacerHeight > 0) {
        result.push({
          type: "spacer",
          key: `spacer:${spacerStart}:${endIndex}`,
          height: Math.round(spacerHeight),
        });
      }
      spacerStart = -1;
      spacerHeight = 0;
    };

    for (let i = 0; i < rows.length; i += 1) {
      const row = rows[i]!;
      const mounted =
        (i >= windowRange.start && i < windowRange.end) || row.pinned || row.key === pinnedJumpKey;
      if (mounted) {
        flushSpacer(i);
        result.push({ type: "row", index: i, row });
      } else {
        if (spacerStart < 0) spacerStart = i;
        spacerHeight += offsets[i + 1]! - offsets[i]!;
      }
    }
    flushSpacer(rows.length);
    return result;
  }, [virtualized, rows, windowRange.start, windowRange.end, pinnedJumpKey, offsets]);

  return {
    scroller,
    virtualized,
    segments,
    activeTurnIndex,
    atEnd,
    viewportWidth: viewport.width,
    viewportHeight: viewport.height,
    registerRow,
    jumpToTurn,
    jumpToMessage,
  };
}
