import type { EditorBlockId } from "@/features/editor";
import { useShortcutHandler } from "@/features/shortcuts";
import { browserAvailable } from "@/shared/platform/os";

export function useEditorBlockShortcuts(
  toggleBlock: (block: EditorBlockId) => void,
  shown: boolean,
) {
  useShortcutHandler("workspace.show_explorer", () => toggleBlock("files"), shown);
  useShortcutHandler("workspace.show_changes", () => toggleBlock("changes"), shown);
  useShortcutHandler("chat.toggle_files", () => toggleBlock("files"), shown);
  useShortcutHandler("chat.toggle_changes", () => toggleBlock("changes"), shown);
  useShortcutHandler("chat.toggle_terminal", () => toggleBlock("terminal"), shown);
  useShortcutHandler(
    "chat.toggle_browser",
    () => {
      if (browserAvailable()) toggleBlock("browser");
    },
    shown,
  );
}
