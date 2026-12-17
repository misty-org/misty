// Adapted from Orca's worktree-jump/tabs/worktree-jump-palette-recent-inclusion,
// and file-actions/quick-open/use-quick-open-interaction. Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { registerShortcutHandler } from "@/features/shortcuts";
import type { SearchScope } from "@/shared/lib/scoped_search";
import { useSearchDialog } from "./search_store";
import { useEffect, useMemo, useLayoutEffect, useRef } from "react";
import { PanelsTopLeft } from "lucide-react";
import { workspaceStatus } from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import { fieldScore } from "@/features/search";
import {
  useWorkspaceCatalog,
  workspacePath,
  workspaceRouteId,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { icon } from "./SearchIcons";
import type { OpenIn, SearchHit } from "./search_types";

export interface QuickOpenSource {
  scope: string;
  spaceId: string | null;
  current?: string;
  tabs: readonly WorkspaceView[];
}

// During an account or Space switch the layout and the visible Space can settle
// at different times. Do not fall back to Personal or another window's history.
export function scoped(source: QuickOpenSource | undefined) {
  if (!source) return;
  try {
    const owner: unknown = JSON.parse(source.scope);
    if (
      Array.isArray(owner) &&
      owner.length === 4 &&
      owner.slice(0, 3).every((part) => typeof part === "string" && part) &&
      owner[3] === source.spaceId
    )
      return source;
  } catch {
    // A restored scope may predate per-window navigation.
  }
}
function updated(timestamp: number) {
  if (timestamp > 0 && Number.isFinite(timestamp) && timestamp < 8_640_000_000_000_000)
    return new Date(timestamp).toISOString();
}

export function useQuickOpenRows(
  input: QuickOpenSource | undefined,
  words: string,
  onOpen: (view: WorkspaceView) => void,
  openRoute: (route: string) => void,
  openIn: (route: string, place: OpenIn) => void,
) {
  const source = scoped(input);
  const { items } = useWorkspaceCatalog(source?.scope);
  const live = useRef<{ source: typeof source; items: typeof items } | undefined>(undefined);
  useLayoutEffect(() => {
    live.current = { source, items };
    return () => {
      live.current = undefined;
    };
  }, [source, items]);
  return useMemo(() => {
    if (!source) return [];
    const hits: SearchHit[] = [];
    const { tabs, current, spaceId } = source;
    const routeRoot = spaceId ? "/spaces/" + encodeURIComponent(spaceId) : "/home";
    const active = tabs.find((view) => view.id === current);
    const available = tabs.filter((view) => {
      const path = view.route.split(/[?#]/)[0]!;
      return !view.placeholder && (path === routeRoot || path.startsWith(routeRoot + "/"));
    });
    const existing = new Map(available.map((view) => [view.route, view]));
    // Reuse the immediately preceding tab when the user switches back, without
    // opening a second copy or using a stale id after a tab closes.
    function present(view: WorkspaceView) {
      const current = live.current?.source;
      if (!current || current.scope !== source?.scope) return;
      return current.tabs.find(
        (tab) => tab.id === view.id && tab.route === view.route && !tab.placeholder,
      );
    }
    function activate(view: WorkspaceView) {
      const tab = present(view);
      if (tab) onOpen(tab);
    }
    function availableWorkspace(id: string) {
      const current = live.current;
      return (
        current?.source &&
        current.source.scope === source?.scope &&
        current.items.some((item) => item.id === id && !item.archived)
      );
    }
    for (const item of items) {
      if (item.archived) continue;
      const route = workspacePath(spaceId, item.id);
      if (!words && active?.route === route) continue;
      const status = workspaceStatus(item.status);
      const match = words ? fieldScore(words, item.name, status.label, "Workspace") : 1;
      if (!match) continue;
      const tab = existing.get(route);
      hits.push({
        id: "workspace:" + item.id,
        kind: "workspaces",
        group: "Workspaces",
        title: item.name,
        detail: status.label,
        icon: icon(status.icon),
        match,
        updatedAt: updated(item.visitedAt ?? item.lastActivityAt),
        open: () => {
          if (availableWorkspace(item.id)) return tab ? activate(tab) : openRoute(route);
        },
        openIn: (place) => {
          if (availableWorkspace(item.id)) openIn(route, place);
        },
      });
    }
    for (const tab of available) {
      if ((!words && current === tab.id) || workspaceRouteId(tab.route) || !tab.title?.trim())
        continue;
      const match = words ? fieldScore(words, tab.title, "Open tab") : 1;
      if (!match) continue;
      hits.push({
        id: "open-tab:" + tab.id,
        kind: "workspaces",
        group: "Open tabs",
        title: tab.title,
        detail: "Open tab",
        icon: icon(PanelsTopLeft),
        match,
        updatedAt: updated(tab.lastFocusedAt),
        open: () => activate(tab),
        openIn: (place) => {
          if (present(tab)) openIn(tab.route, place);
        },
      });
    }
    return hits.sort(
      (a, b) =>
        b.match - a.match ||
        (Date.parse(b.updatedAt ?? "") || 0) - (Date.parse(a.updatedAt ?? "") || 0),
    );
  }, [source, words, items, onOpen, openRoute, openIn]);
}

// Commands may settle after a user dismissed Quick Open, changed scope, or
// opened a second palette. Only the original, visible instance may navigate.
export function useQuickOpenInteraction(scope: SearchScope | null) {
  const interaction = useMemo(() => {
    let live = false;
    return {
      current() {
        const state = useSearchDialog.getState();
        return live && state.open && state.scope === scope;
      },
      mount() {
        live = true;
        return () => {
          live = false;
        };
      },
    };
  }, [scope]);
  useLayoutEffect(() => interaction.mount(), [interaction]);
  return interaction;
}

export function useRecentTabShortcuts(
  enabled: boolean,
  rows: readonly SearchHit[],
  run: (hit: SearchHit) => void,
) {
  const active = useRef({ rows, run });
  useLayoutEffect(() => {
    active.current = { rows, run };
  }, [rows, run]);
  useEffect(() => {
    if (!enabled) return;
    // The board and section bindings share the same digits on some platforms.
    // Consume these while the palette is open, including a missing row, so
    // pressing a shortcut cannot unexpectedly change the layout underneath.
    const removers = Array.from({ length: 9 }, (_, index) =>
      ["workspace.tab_", "space.section_"].map((prefix) =>
        registerShortcutHandler(
          prefix + (index + 1),
          () => {
            const hit = active.current.rows[index];
            if (hit) void active.current.run(hit);
          },
          () => useSearchDialog.getState().open,
          100,
        ),
      ),
    ).flat();
    return () => removers.forEach((remove) => remove());
  }, [enabled]);
}
