import { notify } from "@misty/ui";
import { useAgentBrowser } from "./agent-browser/agent_browser_store";
import { useFilesStore } from "./context-panel/files/files_store";
import { useSidePanel, type ChatPane } from "./context-panel/side_panel_store";

/** Opens a tool in the side panel beside the chat the person is working in. */
export const openTool = (pane: ChatPane) => useSidePanel.getState().open(pane);

/** Opens the person's own browser tabs, whichever agent's page was up. */
export function openPersonBrowser() {
  useAgentBrowser.setState(({ chats }) => ({
    chats: Object.fromEntries(
      Object.entries(chats).map(([id, chat]) => [id, { ...chat, expanded: false }]),
    ),
  }));
  openTool("browser");
}

/** Opens an absolute path in the focused workspace. False when it lies outside its folder. */
export type FileOpener = (path: string, line?: number) => boolean;
let focusedOpener: FileOpener | undefined;
export function focusFileOpener(open: FileOpener) {
  focusedOpener = open;
  return () => {
    if (focusedOpener === open) focusedOpener = undefined;
  };
}
export const openInWorkspace: FileOpener = (path, line) => focusedOpener?.(path, line) ?? false;

/** Opens a file in the focused workspace's editor, else in the chat's own Files. */
export function openFileTool(path: string, line?: number) {
  if (focusedOpener) {
    if (!focusedOpener(path, line))
      notify({ message: "That file is outside this workspace’s folder." });
    return;
  }
  void useFilesStore.getState().openFile(path);
  openTool("files");
}
