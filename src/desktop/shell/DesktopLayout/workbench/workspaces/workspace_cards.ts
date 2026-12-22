import { openWorkspaceSession } from "./open_workspace_session";
import { useCheckoutReports } from "./workspace_checkout_status";
// Bind Orca's worktree cards to the current window's verified inventory.
// The workspace catalog never stores a terminal title, agent name or path.
import { useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { notify, type ResourceSession } from "@misty/ui";
import { readResourceSessions, controlResourceSession, useTerminalLive } from "@/features/agents";
import {
  failureText,
  type WorktreeInfo,
  type LinkedRepository,
} from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { listenWorkspaceSessionExits, stopWorkspaceSession } from "./use_workspace_sessions";
import { useWorkspaceFolders } from "./workspace_folder";
import { sessionIds, sessionKey, sessionsChanged, onSessionsChanged } from "./workspace_sessions";
import type { WorkspaceCatalog } from "./catalog";

export interface WorkspaceCardInfo {
  path?: string;
  branch?: string;
  sessions: ResourceSession[];
  reveal(session: ResourceSession): Promise<boolean>;
  stop(session: ResourceSession): Promise<void>;
}

type Repository = LinkedRepository & { worktrees: WorktreeInfo[] };
const noRepositories: Repository[] = [];
type Inventory = { signature: string; rows: ResourceSession[] };

export function useWorkspaceCards(
  scope: string,
  catalog: WorkspaceCatalog,
  repositories: Repository[] = noRepositories,
) {
  const folders = useWorkspaceFolders(scope || undefined);
  const reports = useCheckoutReports((state) => (scope ? state.reports : undefined));
  const owner = useMemo(() => ({ scope }), [scope]);
  const [revision, invalidate] = useReducer((value: number) => value + 1, 0);
  const visible = useMemo(
    () =>
      !scope
        ? []
        : catalog.items
            .filter((row) => !row.archived)
            .map((row) => ({
              id: row.id,
              projectId: row.projectId,
              key: sessionKey(scope, row.id),
            })),
    [catalog, scope],
  );
  useEffect(() => {
    if (!visible.length) return;
    return onSessionsChanged(new Set(visible.map((row) => row.key)), invalidate);
  }, [visible]);
  const { sessions, generation } = useMemo(
    () => ({
      generation: revision,
      sessions: visible.map(({ id, projectId, key }) => ({ id, projectId, ids: sessionIds(key) })),
    }),
    [visible, revision],
  );
  const signature =
    scope && sessions.some((row) => row.ids.length) ? JSON.stringify([scope, sessions]) : "";
  const live = useTerminalLive((state) => (scope ? state.byId : null));
  const [inventory, setInventory] = useState<Inventory>();
  const active = useRef<typeof owner | null>(null);
  useLayoutEffect(() => {
    active.current = owner;
    return () => {
      active.current = null;
    };
  }, [owner]);
  useEffect(() => {
    if (!signature) return;
    let current = true;
    let sequence = 0;
    const refresh = () => {
      const call = ++sequence;
      const next = (rows: ResourceSession[]) => {
        if (current && sequence === call) setInventory({ signature, rows });
      };
      void readResourceSessions(scope).then(next, () => next([]));
    };
    refresh();
    window.addEventListener("focus", refresh);
    const stopListening = listenWorkspaceSessionExits(refresh);
    return () => {
      current = false;
      window.removeEventListener("focus", refresh);
      stopListening?.();
    };
  }, [scope, signature, generation]);
  return useMemo(() => {
    const result = new Map<string, WorkspaceCardInfo>();
    if (!scope) return result;
    const index = new Map(
      (inventory?.signature === signature ? inventory.rows : []).map((item) => [item.id, item]),
    );
    const allTrees = new Map(
      repositories.flatMap((repo) => repo.worktrees.map((tree) => [tree.path, tree] as const)),
    );
    const byPath = new Map<string, { branch?: string }>();
    const byId = new Map<string, { branch?: string }>();
    for (const report of reports?.values() ?? []) {
      if (report.scope !== scope) continue;
      byPath.set(report.path, report);
      byId.set(report.workspaceId, report);
    }
    const projectPaths = new Map(repositories.map((repo) => [repo.id, repo.path]));
    const reveal = async (id: string, session: ResourceSession) => {
      const key = sessionKey(scope, id);
      const current = () => active.current === owner && sessionIds(key).includes(session.id);
      if (!current()) return false;
      try {
        await controlResourceSession(scope, session, "reveal", current);
        if (!current()) return false;
        openWorkspaceSession(scope, id, session);
        return true;
      } catch (error) {
        if (current()) notify({ tone: "error", message: failureText(error) });
        return false;
      } finally {
        if (current()) sessionsChanged(key);
      }
    };
    const rank = { blocked: 0, working: 1, idle: 2, unknown: 3 };
    for (const { id, projectId, ids } of sessions) {
      const path = folders?.[id] ?? (projectId ? projectPaths.get(projectId) : undefined);
      const tree = path ? allTrees.get(path) : undefined;
      const report = path ? byPath.get(path) : byId.get(id);
      const branch = report
        ? report.branch
        : tree?.branch?.replace(/^refs\/heads\//, "") ||
          (tree?.detached ? "Detached HEAD" : undefined);
      const rows = [...new Set(ids)].flatMap((sessionId) => {
        const item = index.get(sessionId);
        if (!item) return [];
        const status = live?.[sessionId];
        return status
          ? [
              {
                ...item,
                agent: status.agent,
                state: status.state,
                label: status.customLabel || item.label,
              },
            ]
          : [item];
      });
      rows.sort((a, b) => rank[a.state] - rank[b.state]);
      result.set(id, {
        path,
        branch,
        sessions: rows,
        reveal: (session) => reveal(id, session),
        stop: (session) =>
          stopWorkspaceSession(
            scope,
            sessionKey(scope, id),
            session,
            () => active.current === owner,
          ),
      });
    }
    return result;
  }, [scope, folders, live, sessions, inventory, signature, repositories, reports, owner]);
}
