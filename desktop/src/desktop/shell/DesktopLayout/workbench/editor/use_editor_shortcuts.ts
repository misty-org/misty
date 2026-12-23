import type { KeyboardEvent } from "react";
import type { EditorBlockId } from "@/features/editor";
import {
  invokeShortcutCommand,
  shortcutBindingMatches,
  useShortcutHandler,
} from "@/features/shortcuts";

/** The key that shows or hides each block. */
export const EDITOR_BLOCK_COMMANDS: Record<EditorBlockId, string> = {
  files: "chat.files",
  changes: "chat.changes",
  history: "workspace.show_history",
  problems: "workspace.show_problems",
  terminal: "chat.terminal",
  browser: "chat.browser",
  simulator: "workspace.show_simulator",
  agent: "workspace.show_agent",
};

// Work leaves these to the page around the code. Here the code is the page.
const FROM_CODE = [
  "workspace.show_explorer",
  "workspace.show_changes",
  "workspace.show_simulator",
  "workspace.search_files",
];

export function useEditorShortcuts({
  focused,
  toggleBlock,
  quickOpen,
}: {
  focused: boolean;
  toggleBlock(block: EditorBlockId): void;
  quickOpen(): void;
}) {
  const block = EDITOR_BLOCK_COMMANDS;
  useShortcutHandler(block.files, () => toggleBlock("files"), focused);
  useShortcutHandler(block.changes, () => toggleBlock("changes"), focused);
  useShortcutHandler(block.history, () => toggleBlock("history"), focused);
  useShortcutHandler(block.problems, () => toggleBlock("problems"), focused);
  useShortcutHandler(block.terminal, () => toggleBlock("terminal"), focused);
  useShortcutHandler(block.browser, () => toggleBlock("browser"), focused);
  useShortcutHandler(block.agent, () => toggleBlock("agent"), focused);

  /** Goes on the page, ahead of the code surface, which otherwise keeps every key. */
  return (event: KeyboardEvent) => {
    const key = event.nativeEvent;
    if (
      !focused ||
      key.isComposing ||
      key.keyCode === 229 ||
      key.getModifierState("AltGraph") ||
      !(key.metaKey || key.ctrlKey || key.altKey) ||
      document.documentElement.dataset.shortcutCapture === "true" ||
      !(event.target instanceof Element) ||
      !event.target.closest(".cm-editor") ||
      event.target.closest("[role=dialog],[role=menu]")
    )
      return;
    const open = shortcutBindingMatches("workspace.quick_open", key);
    const command = FROM_CODE.find((id) => shortcutBindingMatches(id, key));
    if (!open && !command) return;
    event.preventDefault();
    event.stopPropagation();
    if (key.repeat) return;
    if (open) quickOpen();
    else invokeShortcutCommand(command!, "palette");
  };
}
