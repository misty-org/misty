import { useEffect } from "react";
import { terminalAPI, useTerminalLive } from "@/features/agents";
import { registerPluginWorkspaceBridge } from "@/features/plugins";
import { sessionDestination } from "./workspaces/open_workspace_session";
import { readResourceSessions } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { globalScopeKey, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import {
  getWorkspaceCatalog,
  replaceWorkspaceCatalog,
  type LocalWorkspaceEntry,
} from "./workspaces/catalog";

const HIDDEN_PROJECTS_KEY = "misty.plugin.hidden-projects.v1";

function readHiddenProjects(): Record<string, boolean> {
  if (typeof localStorage === "undefined") return {};
  try {
    const raw = localStorage.getItem(HIDDEN_PROJECTS_KEY);
    const parsed = raw ? JSON.parse(raw) : {};
    return parsed && typeof parsed === "object" && !Array.isArray(parsed)
      ? (parsed as Record<string, boolean>)
      : {};
  } catch {
    return {};
  }
}

export function useDesktopPluginBridge(): void {
  const { account, profile, windowId } = useNavigationOwner();

  useEffect(() => {
    if (!account) return;
    const scope = globalScopeKey(account, profile, windowId);
    return registerPluginWorkspaceBridge({
      async readWorkspaceContext(workspaceId) {
        const catalog = getWorkspaceCatalog(scope);
        const match =
          (workspaceId ? catalog.items.find((w) => w.id === workspaceId) : undefined) ??
          catalog.items.find((w) => !w.archived);
        const terminals = hasTauriInternals()
          ? (await terminalAPI.list().catch(() => [])).slice(0, 50).map((t) => ({
              id: t.id,
              ...(t.title ? { title: t.title } : {}),
            }))
          : [];
        return {
          workspaceId: match?.id ?? workspaceId ?? "worktree:default",
          branch: "main",
          displayName: match?.name ?? "Workspace",
          terminals,
        };
      },

      async listWorkspaces(includeStatus) {
        const catalog = getWorkspaceCatalog(scope);
        const activeItems = catalog.items.filter((item) => !item.archived);
        const liveMap =
          includeStatus && typeof useTerminalLive?.getState === "function"
            ? useTerminalLive.getState().byId
            : {};
        const liveCount = Object.keys(liveMap).length;
        const workspaces = activeItems.slice(0, 200).map((item) => ({
          id: item.id,
          kind: "worktree" as const,
          name: item.name,
          project: item.projectId ?? null,
          projectId: item.projectId ?? null,
          path: item.id,
          branch: null,
          hostId: "local",
          ...(includeStatus
            ? {
                status: {
                  state: "active" as const,
                  unread: false,
                  terminalCount: liveCount,
                  lastActivityAt: item.lastActivityAt || null,
                },
              }
            : {}),
        }));
        return { workspaces, truncated: activeItems.length > 200 };
      },

      async listProjects() {
        const catalog = getWorkspaceCatalog(scope);
        const hidden = readHiddenProjects();
        const seen = new Set<string>();
        const projects = catalog.items
          .filter((item) => !item.archived)
          .flatMap((item) => {
            const id = item.projectId ?? item.id;
            if (seen.has(id)) return [];
            seen.add(id);
            return [
              {
                id,
                name: item.name,
                kind: "git" as const,
                hostId: "local",
                path: id,
                hidden: Boolean(hidden[id]),
              },
            ];
          });
        return { projects: projects.slice(0, 200), truncated: projects.length > 200 };
      },

      async openWorkspace(workspaceId) {
        requestOpenRoute(`/work?workspace=${encodeURIComponent(workspaceId)}`);
        return true;
      },

      async renameWorkspace(workspaceId, name) {
        const trimmed = name.trim().slice(0, 80);
        if (!trimmed) return name;
        const catalog = getWorkspaceCatalog(scope);
        const nextItems = catalog.items.map((item) =>
          item.id === workspaceId ? { ...item, name: trimmed, lastActivityAt: Date.now() } : item,
        );
        replaceWorkspaceCatalog(scope, { ...catalog, items: nextItems });
        return trimmed;
      },

      async createWorkspace(input) {
        const id = `local-${crypto.randomUUID()}`;
        const now = Date.now();
        const entry: LocalWorkspaceEntry = {
          id,
          name: (input.name || "Workspace").trim().slice(0, 80),
          status: "in-progress",
          projectId: input.projectId || undefined,
          lastActivityAt: now,
          archived: false,
        };
        const catalog = getWorkspaceCatalog(scope);
        replaceWorkspaceCatalog(scope, { ...catalog, items: [entry, ...catalog.items] });
        if (input.open !== false) {
          requestOpenRoute(`/work?workspace=${encodeURIComponent(id)}`);
        }
        return { workspaceId: id };
      },

      async openEditorFile(workspaceId, path) {
        const params = new URLSearchParams({ workspace: workspaceId, file: path });
        requestOpenRoute(`/work?${params.toString()}`);
        return true;
      },

      async focusTerminal(terminalId) {
        const session = (await readResourceSessions(scope)).find((item) => item.id === terminalId);
        if (!session) return false;
        const route = sessionDestination(scope, session);
        if (!route) return false;
        requestOpenRoute(route);
        return true;
      },
    });
  }, [account, profile, windowId]);
}
