import { createContext, type ReactNode } from "react";
import type { ChatPane } from "./side_panel_store";

/** A Toolkit tool drawn for the workspace around the chat, in place of the chat's own. */
export interface WorkspaceTool {
  render(tabId?: string): ReactNode;
  /** Keeps it mounted behind the other tools, for a form someone is filling in. */
  keep?: boolean;
  /** Its own tabs in the panel's one row, such as each open terminal. */
  tabs?: {
    items: readonly { id: string; label: string }[];
    active?: string;
    select(id: string): void;
    close(id: string): void;
  };
  /** Picking the tool again while it is open, such as for another terminal. */
  again?(): void;
}

export type WorkspaceTools = Partial<Record<ChatPane, WorkspaceTool>>;

/** Empty outside a workspace, where every tool belongs to the chat. */
export const WorkspaceToolsContext = createContext<WorkspaceTools>({});
