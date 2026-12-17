// Adapted from T3 Code apps/web/src/components/chat/composerCommandKey.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc.
import { useLayoutEffect, useRef, type KeyboardEvent } from "react";
import {
  stepComposerPromptHistory,
  type PromptHistory,
  type PromptHistoryPosition,
} from "./thread_prompt_history";

export function useThreadPromptHistory(input: {
  scope: string;
  read?: () => PromptHistory;
  setText: (text: string) => void;
  reportError: (message: string) => void;
}) {
  const position = useRef<PromptHistoryPosition | null>(null);
  const pending = useRef<symbol | null>(null);
  const enabled = !!input.read;
  useLayoutEffect(
    () => () => {
      pending.current = null;
      position.current = null;
    },
    [input.scope, enabled],
  );

  return (event: KeyboardEvent<HTMLTextAreaElement>) => {
    const { read } = input;
    if (
      !read ||
      event.defaultPrevented ||
      event.nativeEvent.isComposing ||
      event.keyCode === 229 ||
      event.shiftKey ||
      event.altKey ||
      event.metaKey ||
      event.ctrlKey
    )
      return false;
    const target = event.currentTarget;
    const backward = event.key === "ArrowUp";
    if (!backward && event.key !== "ArrowDown") return false;
    if (target.selectionStart !== target.selectionEnd) return false;
    const currentPrompt = target.value;
    const edge = backward
      ? currentPrompt.slice(0, target.selectionStart)
      : currentPrompt.slice(target.selectionEnd);
    if (edge.includes("\n")) return false;
    if (position.current?.recalled !== currentPrompt) position.current = null;
    const active = position.current;
    if (!active && currentPrompt.length) return false;
    const direction = backward ? "backward" : "forward";
    const step = (history: PromptHistory) => {
      const next = stepComposerPromptHistory({
        direction,
        entries: history.entries,
        position: active,
        currentPrompt,
      });
      if (!next) return false;
      position.current = next.position;
      input.setText(next.prompt);
      return true;
    };
    if (!backward) pending.current = null;
    else if (pending.current) {
      event.preventDefault();
      return true;
    }
    const history = read();
    if (step(history)) {
      event.preventDefault();
      return true;
    }
    if (!backward || !history.loadEarlier) return false;
    event.preventDefault();
    // One press loads at most one older page. A pending read never replaces a
    // newly typed draft or moves focus back from another control or thread.
    const request = Symbol();
    pending.current = request;
    const stillHere = () =>
      pending.current === request &&
      position.current === active &&
      target.isConnected &&
      target.ownerDocument.activeElement === target &&
      target.value === currentPrompt;
    void history
      .loadEarlier()
      .then(() => {
        if (stillHere()) step(read());
      })
      .catch(() => {
        if (stillHere()) input.reportError("Couldn't load earlier prompts.");
      })
      .finally(() => {
        if (pending.current === request) pending.current = null;
      });
    return true;
  };
}
