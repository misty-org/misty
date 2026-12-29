import type { WorkspaceView } from "@/features/app-windows";
import { openWorkPage } from "../space_navigation";

/** Where in Automations a tab is. `bots` is what each Bot does by itself. */
export const workflowViews = [
  "chat",
  "workflow",
  "integrations",
  "tables",
  "files",
  "knowledge",
  "secrets",
  "logs",
  "bots",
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
  const view = query.get("view") as WorkflowView | null;
  // A Bot's chat links to what it does at set times with its own ID.
  if (query.has("bot") || query.has("automation")) return { view: "bots", id: "" };
  return { view: view && workflowViews.includes(view) ? view : "chat", id: query.get("id") ?? "" };
}

const stay = (_: WorkspaceView) => undefined;

export const openPlace = (
  place: { view: WorkflowView; id?: string },
  onOpen: (view: WorkspaceView) => void = stay,
) => openWorkPage(workflowsPath(place), onOpen);
