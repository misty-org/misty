import { createPort } from "./seams";

type WorkspaceTitleHook = (tabId: string | undefined, title: string) => void;

const noop: WorkspaceTitleHook = () => undefined;

export const workspaceViewTitlePort = createPort<WorkspaceTitleHook>("workspaceViewTitle");

export function useWorkspaceViewTitleSafe(tabId: string | undefined, title: string): void {
  const hook = workspaceViewTitlePort.maybe() ?? noop;
  hook(tabId, title);
}
