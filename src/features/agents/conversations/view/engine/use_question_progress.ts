// Adapted from T3 Code pendingUserInput.ts and ComposerPendingUserInputPanel.tsx
// (3230a8a3, MIT © 2026 T3 Tools Inc.).
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { Question } from "@/features/agents/turns/turn_item_types";

export function useQuestionProgress(
  questions: readonly Question[],
  isAnswered: (question: Question) => boolean,
  disabled: boolean,
) {
  // null is the full form. It also serves as the final review before Answer.
  const [page, setPage] = useState<number | null>(null);
  const [collapsed, setCollapsed] = useState(false);
  const [editing, setEditing] = useState(false);
  const optionsRef = useRef<HTMLDivElement>(null);
  const timer = useRef<number | null>(null);
  const index = Math.max(0, Math.min(page ?? 0, questions.length - 1));
  const active = questions[index];
  const guided = page !== null;
  const isLast = index >= questions.length - 1;
  const cancel = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  }, []);

  useLayoutEffect(() => cancel, [active?.id, disabled, cancel]);

  function move(to: number | null) {
    cancel();
    const owner = optionsRef.current?.ownerDocument;
    const hadFocus = owner && optionsRef.current?.contains(owner.activeElement);
    flushSync(() => {
      setEditing(false);
      setPage(to);
    });
    // A keyed question change removes the focused control. Never move focus
    // from a different card, another window, or a dialog that has just opened.
    const options = optionsRef.current;
    if (!hadFocus || !options || owner.activeElement !== owner.body) return;
    (
      options.querySelector<HTMLElement>('[aria-checked="true"]') ??
      options.querySelector<HTMLElement>("button:enabled, input:enabled")
    )?.focus();
  }

  return {
    active,
    index,
    guided,
    isLast,
    optionsRef,
    collapsed,
    editing,
    setEditing,
    cancel,
    complete: questions.every(isAnswered),
    canAdvance: Boolean(active && isAnswered(active)),
    toggleCollapse() {
      cancel();
      setEditing(false);
      setCollapsed(!collapsed);
    },
    toggleGuide: () => move(guided ? null : 0),
    back: () => move(index - 1),
    next: () => move(isLast ? null : index + 1),
    afterSelection(question: Question) {
      cancel();
      if (disabled || collapsed || !guided || question.multiple || question !== active || isLast)
        return;
      timer.current = window.setTimeout(() => move(index + 1), 200);
    },
  };
}
