import type { ResourceSession } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import { workspacePath } from "./workspaces/catalog";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import { showWorkspaceSession, type WorkspaceSession } from "./workspaces/workspace_session_view";

interface Place {
  scope: string;
  workspaceId: string;
  onOpen(view: WorkspaceView): void;
}

const visit = ({ workspaceId, onOpen }: Place) =>
  openWorkPage(workspacePath(null, workspaceId), onOpen);

/** Opens a chat picked in the sidebar. */
export function openListedChat(chat: WorkspaceSession, place: Place) {
  showWorkspaceSession(place.scope, place.workspaceId, chat);
  visit(place);
}

/** Opens the terminal of an agent picked in the sidebar, beside its workspace. */
export async function openListedTerminal(
  terminal: ResourceSession,
  card: Pick<WorkspaceCardInfo, "reveal"> | undefined,
  place: Place,
) {
  if (await card?.reveal(terminal)) visit(place);
}
