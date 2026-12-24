import type { Terminal } from "@xterm/xterm";
import { hiddenPanel } from "./terminal_dom";

type Viewer = () => Terminal | null;
const viewers = new Map<string, Viewer>();

/** Lets words from outside the terminal be pasted into it while it is on screen. */
export function registerTerminalViewer(id: string, viewer: Viewer) {
  viewers.set(id, viewer);
  return {
    dispose: () => {
      if (viewers.get(id) === viewer) viewers.delete(id);
    },
  };
}

/**
 * Pastes `text` into a terminal the person can see. It never presses Enter: the agent may still be
 * asking whether to trust the folder. False when the program there isn't ready for a paste.
 */
export function pasteIntoTerminal(id: string, text: string): boolean {
  const term = viewers.get(id)?.();
  if (!term?.element?.isConnected || term.element.closest(hiddenPanel)) return false;
  if (!term.modes.bracketedPasteMode) return false;
  term.paste(text.replaceAll("\u001b", ""));
  term.focus();
  return true;
}
