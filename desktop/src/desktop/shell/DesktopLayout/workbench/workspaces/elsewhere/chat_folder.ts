import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import type { WorkspaceFolder } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_folder";

/**
 * Where a chat's agent works. A folder on another computer counts before it was opened, also while that
 * computer is away, so the chat never loses which one runs it.
 */
export const chatFolder = (opened: WorkspaceFolder | undefined, linked: string | undefined) =>
  opened?.path ?? (parseRemoteFolder(linked) ? linked : undefined);
