import type { WorkspaceView } from "@/features/app-windows";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
import { buildThreadPath } from "@/desktop/shell/DesktopLayout/build-page/build_threads";

/** Where in Automations a tab is. */
export const workflowViews = [
  "chat",
  "workflow",
  "tables",
  "files",
  "knowledge",
  "accounts",
  "secrets",
  "logs",
] as const;
export type WorkflowView = (typeof workflowViews)[number];

export interface WorkflowPlace {
  view: WorkflowView;
  /** The open workflow, table, knowledge base or run. */
  id: string;
}

export function workflowsPath({ view, id }: { view: WorkflowView; id?: string }): string {
  const query = new URLSearchParams({ view });
  if (id) query.set("id", id);
  return `/automations?${query.toString()}`;
}

export function workflowsPlace(route: string): WorkflowPlace {
  const query = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "");
  const asked = query.get("view");
  // Accounts were on a page of every service. Links to it still open them.
  const view = (asked === "integrations" ? "accounts" : asked) as WorkflowView | null;
  return { view: view && workflowViews.includes(view) ? view : "chat", id: query.get("id") ?? "" };
}

const stay = (_: WorkspaceView) => undefined;

export const openPlace = (
  place: { view: WorkflowView; id?: string },
  onOpen: (view: WorkspaceView) => void = stay,
) => openWorkPage(workflowsPath(place), onOpen);

/** Opens a chat in Build. */
export const openChat = (id: string) => openWorkPage(buildThreadPath(id), stay);
