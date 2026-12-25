import { createContext } from "react";
import { notify } from "@misty/ui";
import { useFilesStore } from "./context-panel/files/files_store";
import { useSidePanel, type ChatPane } from "./context-panel/side_panel_store";

/** A page that lays the chat's tools out itself, such as the Editor's blocks. */
export interface ToolHost {
  /** The tools the page shows. The side panel never draws these beside its chat. */
  panes: ReadonlySet<ChatPane>;
  show(pane: ChatPane): void;
}

/** Set around a chat that lives inside such a page. */
export const ToolHostContext = createContext<ToolHost | null>(null);

let focusedHost: ToolHost | undefined;
/** Makes `host` answer for its tools while its page has the focus. */
export function focusToolHost(host: ToolHost) {
  focusedHost = host;
  return () => {
    if (focusedHost === host) focusedHost = undefined;
  };
}

/** Whether the focused page draws this tool itself, in a block of its own. */
export const hostsTool = (pane: ChatPane) => Boolean(focusedHost?.panes.has(pane));

/** Opens a tool where the person is working: the focused page's own, else the side panel. */
export function openTool(pane: ChatPane) {
  if (focusedHost?.panes.has(pane)) focusedHost.show(pane);
  else useSidePanel.getState().open(pane);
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
