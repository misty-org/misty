import { notify } from "@misty-ui/desktop";
import { useFilesStore } from "./context-panel/files/filesStore";
import { useSidePanel, type ChatPane } from "./context-panel/sidePanelStore";

/** Opens a tool in the side panel beside the chat the person is working in. */
export const openTool = (pane: ChatPane) => useSidePanel.getState().open(pane);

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
export { reloadFolderGrants } from "./context-panel/AgentFolders";
export { openPathInEditor, useInstalledEditors } from "./context-panel/editor/FavoriteEditor";
export { InlineDiffEditor } from "./context-panel/panes/InlineDiffEditor";
export { default as PortsPane, type PortShellRef } from "./context-panel/panes/PortsPane";
