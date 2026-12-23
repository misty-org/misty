import { create } from "zustand";
import { readAPIAccountId } from "@/api/client/session";
import { currentProfile, currentWindowId } from "@/features/app-windows";
import { globalScopeKey } from "@/desktop/shell/DesktopLayout/shell_modes";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { getWorkspaceCatalog, workspacePath } from "./catalog";
import { leaveWorkspaceSession } from "./workspace_session_view";

// In memory only: the text waits here until its workspace's composer takes it.
// Nothing is sent until the person sends it.
const useWaiting = create<Record<string, string>>(() => ({}));
const waitingKey = (scope: string, id: string) => JSON.stringify([scope, id]);

export function currentWorkScope() {
  return globalScopeKey(readAPIAccountId(), currentProfile().id, currentWindowId());
}

export function workDraftTargets() {
  return getWorkspaceCatalog(currentWorkScope())
    .items.filter((item) => !item.archived)
    .map(({ id, name }) => ({ id, name }));
}

export function openWorkDraft(id: string, text: string) {
  const scope = currentWorkScope();
  if (!workDraftTargets().some((item) => item.id === id))
    throw Error("This workspace is no longer open. Choose another one.");
  leaveWorkspaceSession(scope, id, true);
  useWaiting.setState({ [waitingKey(scope, id)]: text });
  requestOpenRoute(workspacePath(null, id));
}

export function queueWaitingDraft(scope: string, id: string, text: string) {
  const key = waitingKey(scope, id);
  useWaiting.setState((state) => ({
    ...state,
    [key]: state[key]?.trim() ? `${state[key]}\n\n${text}` : text,
  }));
}

export const useWaitingDraft = (scope: string, id: string) =>
  useWaiting((state) => state[waitingKey(scope, id)]);

export function takeWaitingDraft(scope: string, id: string) {
  const key = waitingKey(scope, id);
  const text = useWaiting.getState()[key];
  if (text !== undefined) useWaiting.setState(({ [key]: _taken, ...rest }) => rest, true);
  return text;
}
