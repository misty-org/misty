import type { KeyboardEvent as ReactKeyEvent, RefObject } from "react";
import { shortcutBindingMatches, useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";

const command = "chat.stop_run";

// The same callback as the visible Stop action retains the exact turn target.
// Escape must first pass through dictation, suggestions, Vim and IME handling.
export function useComposerStopShortcut(
  textarea: RefObject<HTMLTextAreaElement | null>,
  stop: (() => void) | undefined,
) {
  const label = useShortcutLabel(command);
  const enabled = () => {
    const field = textarea.current;
    return Boolean(
      stop &&
      field &&
      field === document.activeElement &&
      !field.disabled &&
      !field.readOnly &&
      !field.value &&
      document.documentElement.dataset.shortcutCapture !== "true" &&
      !field.closest(
        "[hidden],[inert],[aria-hidden=true],[data-tab-kept],.xterm,.cm-editor,[data-browser-shortcuts]",
      ) &&
      !document.querySelector(
        "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-layer-portal]:not([data-state=closed])",
      ),
    );
  };
  const run = (event: KeyboardEvent) => {
    if (
      !stop ||
      !enabled() ||
      event.target !== textarea.current ||
      event.defaultPrevented ||
      event.repeat ||
      event.isComposing ||
      event.keyCode === 229 ||
      event.getModifierState("AltGraph")
    )
      return false;
    stop();
    return true;
  };
  // Modified user assignments are dispatched during normal shortcut capture.
  useShortcutHandler(command, ({ event }) => run(event), enabled);
  return {
    label: stop ? label : undefined,
    onKeyDown(event: ReactKeyEvent<HTMLTextAreaElement>) {
      // Unmodified keys in editors belong to the editor, including remapped letters.
      if (
        event.key !== "Escape" ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        !shortcutBindingMatches(command, event.nativeEvent) ||
        !run(event.nativeEvent)
      )
        return false;
      event.preventDefault();
      event.stopPropagation();
      return true;
    },
  };
}
