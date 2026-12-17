// Adapted from T3 Code apps/web/src/components/chat/composerCommandKey.ts at 3230a8a3.
// MIT © 2026 T3 Tools Inc.
import type { KeyboardEvent } from "react";
import {
  listContinuationForEnter,
  listIndentForTab,
  listOutdentForTab,
} from "./composer_list_continuation";

/** Only consume a newline key, never the selected send shortcut. */
export function applyComposerListKey(
  event: KeyboardEvent<HTMLTextAreaElement>,
  draft: string,
  setDraft: (next: string) => void,
  requiresModifier = false,
): boolean {
  if (
    event.defaultPrevented ||
    event.ctrlKey ||
    event.metaKey ||
    event.altKey ||
    event.nativeEvent.isComposing ||
    event.keyCode === 229
  )
    return false;
  const newline = event.key === "Enter" && (event.shiftKey || requiresModifier);
  if (!newline && event.key !== "Tab") return false;
  const input = event.currentTarget;
  const { value, selectionStart: start, selectionEnd: end } = input;
  if (value !== draft || (newline && start !== end)) return false;
  const edit = newline
    ? listContinuationForEnter(value, start)
    : event.shiftKey
      ? listOutdentForTab(value, start, end)
      : listIndentForTab(value, start, end);
  if (!edit) return false;
  event.preventDefault();
  const next = value.slice(0, edit.start) + edit.replacement + value.slice(edit.end);
  setDraft(next);
  requestAnimationFrame(() => {
    if (input.ownerDocument.activeElement === input && input.value === next) {
      input.setSelectionRange(edit.cursorAfter, edit.cursorAfter);
    }
  });
  return true;
}
