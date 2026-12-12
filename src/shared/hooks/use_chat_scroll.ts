import { useCallback, useLayoutEffect, useRef } from "react";
import { flushChatScroll, readChatScroll, rememberChatScroll } from "./chat_scroll_memory";

const bottomThreshold = 48;
const topThreshold = 600;
const maxPages = 40;
const messageSelector = "[data-message-id]";

interface Anchor {
  id: string;
  offset: number;
}

interface ChatScrollOptions {
  memoryKey: string;
  ready: boolean;
  size: number;
  loadOlder?: () => Promise<unknown> | void;
  targetId?: string;
}

function distanceFromBottom(element: HTMLElement) {
  return element.scrollHeight - element.clientHeight - element.scrollTop;
}

function findMessage(element: HTMLElement, id: string) {
  return element.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(id)}"]`);
}

function topAnchor(element: HTMLElement): Anchor | undefined {
  const top = element.getBoundingClientRect().top;
  for (const node of element.querySelectorAll<HTMLElement>(messageSelector)) {
    const rect = node.getBoundingClientRect();
    if (rect.bottom > top + 1 && node.dataset.messageId)
      return { id: node.dataset.messageId, offset: rect.top - top };
  }
  return undefined;
}

const afterFrames = () =>
  new Promise<void>((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
  );

export function useChatScroll(options: ChatScrollOptions) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const latest = useRef(options);
  latest.current = options;
  const { memoryKey, ready } = options;
  const state = useRef({
    stick: true,
    restoring: false,
    anchor: undefined as Anchor | undefined,
    paging: false,
    filledFor: -1,
    targetDone: "",
  });

  const loadMore = useCallback(async () => {
    const run = latest.current.loadOlder;
    const current = state.current;
    if (!run || current.paging) return;
    current.paging = true;
    try {
      await run();
    } finally {
      current.paging = false;
    }
  }, []);

  const onScroll = useCallback(() => {
    const element = scrollRef.current;
    const current = state.current;
    if (!element || current.restoring) return;
    current.stick = distanceFromBottom(element) <= bottomThreshold;
    current.anchor = current.stick ? undefined : topAnchor(element);
    const place = current.stick
      ? { bottom: true }
      : current.anchor
        ? { bottom: false, ...current.anchor }
        : undefined;
    if (place) rememberChatScroll(latest.current.memoryKey, place);
    if (element.scrollTop <= topThreshold) void loadMore();
  }, [loadMore]);

  useLayoutEffect(() => {
    const element = scrollRef.current;
    if (!element || !ready) return;
    const current = state.current;
    let cancelled = false;
    let frame = 0;
    current.stick = true;
    current.anchor = undefined;
    current.restoring = true;
    current.filledFor = -1;

    const finish = () => {
      current.restoring = false;
      element.style.visibility = "";
      onScroll();
    };
    const toBottom = () => {
      element.scrollTop = element.scrollHeight;
    };

    const adjust = () => {
      frame = 0;
      if (current.restoring) return;
      if (current.stick) {
        if (distanceFromBottom(element) > 1) element.scrollTop = element.scrollHeight;
      } else if (current.anchor) {
        const node = findMessage(element, current.anchor.id);
        if (node) {
          const delta =
            node.getBoundingClientRect().top -
            element.getBoundingClientRect().top -
            current.anchor.offset;
          if (Math.abs(delta) > 0.5) element.scrollTop += delta;
        }
      }
      const size = latest.current.size;
      if (element.scrollHeight <= element.clientHeight && current.filledFor !== size) {
        current.filledFor = size;
        void loadMore();
      }
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(adjust);
    };

    const place = readChatScroll(memoryKey);
    const target = latest.current.targetId;
    const wantedId = target || (place && !place.bottom ? place.id : undefined);
    const begin = () => {
      const resizer = new ResizeObserver(schedule);
      const watch = () => {
        resizer.disconnect();
        resizer.observe(element);
        for (const child of element.children) resizer.observe(child);
      };
      watch();
      const watcher = new MutationObserver((records) => {
        if (records.some((record) => record.target === element)) watch();
        schedule();
      });
      watcher.observe(element, { childList: true, subtree: true, characterData: true });
      return () => {
        resizer.disconnect();
        watcher.disconnect();
      };
    };

    let stop: (() => void) | undefined;
    if (!wantedId) {
      toBottom();
      finish();
      stop = begin();
    } else {
      let pages = 0;
      const attempt = async () => {
        if (cancelled) return;
        const node = findMessage(element, wantedId);
        if (node) {
          if (target) {
            node.scrollIntoView({ block: "center" });
            current.targetDone = target;
          } else {
            element.scrollTop +=
              node.getBoundingClientRect().top -
              element.getBoundingClientRect().top -
              (place?.offset ?? 0);
          }
          finish();
          stop = begin();
          return;
        }
        if (!latest.current.loadOlder || pages++ >= maxPages) {
          toBottom();
          finish();
          stop = begin();
          return;
        }
        element.style.visibility = "hidden";
        try {
          await loadMore();
        } catch {
          pages = maxPages;
        }
        await afterFrames();
        void attempt();
      };
      void attempt();
    }

    return () => {
      cancelled = true;
      cancelAnimationFrame(frame);
      stop?.();
      if (!current.restoring) {
        const leaving = current.stick
          ? { bottom: true }
          : current.anchor
            ? { bottom: false, ...current.anchor }
            : undefined;
        if (leaving) rememberChatScroll(memoryKey, leaving);
      }
      current.restoring = false;
      element.style.visibility = "";
      flushChatScroll();
    };
  }, [memoryKey, ready, loadMore, onScroll]);

  useLayoutEffect(() => {
    const element = scrollRef.current;
    const current = state.current;
    const target = options.targetId;
    if (!element || !options.ready || current.restoring || !target) return;
    if (current.targetDone === target) return;
    const node = findMessage(element, target);
    if (!node) return;
    current.targetDone = target;
    node.scrollIntoView({ block: "center" });
    onScroll();
  }, [options.targetId, options.size, options.ready, onScroll]);

  return { scrollRef, onScroll };
}
