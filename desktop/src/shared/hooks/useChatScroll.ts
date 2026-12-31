import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { observeScrollContent, observeScrollIntent } from "@misty-ui/desktop";
import { flushChatScroll, readChatScroll, rememberChatScroll } from "./chatScrollMemory";

const bottomThreshold = 2;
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
  manualPaging?: boolean;
  targetId?: string;
  /** First render only, after explicit links and saved reading positions. */
  initialId?: string;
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
  const [element, scrollRef] = useState<HTMLDivElement | null>(null);
  const latest = useRef(options);
  latest.current = options;
  const { memoryKey, ready } = options;
  const state = useRef({
    stick: true,
    top: 0,
    end: 0,
    movingUp: (): boolean => false,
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

  const recordPosition = useCallback(() => {
    const current = state.current;
    if (!element || current.restoring) return;
    // A downward scroll can reach the previous end just as new text arrives.
    const reachedEnd =
      !current.stick &&
      element.scrollTop > current.top &&
      element.scrollTop >= current.end - bottomThreshold;
    current.top = element.scrollTop;
    current.end = element.scrollHeight - element.clientHeight;
    current.stick = reachedEnd || distanceFromBottom(element) <= bottomThreshold;
    current.anchor = current.stick ? undefined : topAnchor(element);
    const place = current.stick
      ? { bottom: true }
      : current.anchor
        ? { bottom: false, ...current.anchor }
        : undefined;
    if (place) rememberChatScroll(latest.current.memoryKey, place);
    if (!latest.current.manualPaging && element.scrollTop <= topThreshold) void loadMore();
  }, [element, loadMore]);

  const onScroll = useCallback(() => {
    const current = state.current;
    if (!element || !ready || current.restoring || !element.clientHeight) return;
    if (element.scrollTop === current.top) return;
    // Collapsing tool output can clamp scrollTop before the reply grows again.
    // Only a reader moving up can release a transcript that is following the end.
    if (current.stick && (element.scrollTop >= current.top || !current.movingUp())) return;
    recordPosition();
  }, [element, ready, recordPosition]);

  useLayoutEffect(() => {
    if (!element?.isConnected || !ready) return;
    const current = state.current;
    let cancelled = false;
    current.targetDone = "";
    current.stick = true;
    current.anchor = undefined;
    current.restoring = true;
    current.filledFor = -1;

    const finish = () => {
      current.restoring = false;
      element.style.visibility = "";
      recordPosition();
    };
    const toBottom = () => {
      element.scrollTop = element.scrollHeight;
    };

    const adjust = () => {
      if (current.restoring || !element.clientHeight) return;
      // The user may have moved before the browser dispatches the scroll event.
      onScroll();
      if (current.stick) {
        if (distanceFromBottom(element) > bottomThreshold) element.scrollTop = element.scrollHeight;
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
      current.top = element.scrollTop;
      current.end = element.scrollHeight - element.clientHeight;
      const size = latest.current.size;
      if (
        !latest.current.manualPaging &&
        element.scrollHeight <= element.clientHeight &&
        current.filledFor !== size
      ) {
        current.filledFor = size;
        void loadMore();
      }
    };
    const place = readChatScroll(memoryKey);
    const target = latest.current.targetId;
    const initialId = latest.current.initialId;
    const wantedId =
      target ||
      (place && !place.bottom ? place.id : undefined) ||
      (initialId && findMessage(element, initialId) ? initialId : undefined);
    const begin = () => {
      const stop = observeScrollContent(element, adjust);
      const intent = observeScrollIntent(element, recordPosition);
      current.movingUp = intent.movingUp;
      return () => {
        intent.disconnect();
        stop();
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
  }, [element, memoryKey, ready, loadMore, onScroll, recordPosition]);

  useLayoutEffect(() => {
    const current = state.current;
    const target = options.targetId;
    if (!element || !options.ready || current.restoring || !target) return;
    if (current.targetDone === target) return;
    const node = findMessage(element, target);
    if (!node) return;
    current.targetDone = target;
    node.scrollIntoView({ block: "center" });
    recordPosition();
  }, [element, options.targetId, options.size, options.ready, recordPosition]);

  return { scrollRef, onScroll };
}
