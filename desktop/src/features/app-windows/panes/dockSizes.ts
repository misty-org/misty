import type { WorkspaceSurfaceId } from "@/features/app-windows/tabs/workspaceViews";

/** The least room a page needs in a pane of its own. */
export const minimumPaneSize = { width: 360, height: 240 };

/** How narrow a page gets before its pane scrolls sideways. */
export const pageContentWidth = (surface: WorkspaceSurfaceId) =>
  surface === "chats" || surface === "work" ? 720 : 360;
