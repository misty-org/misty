import { useCallback, useRef, useState } from "react";
import {
  ArrowRightToLine,
  Columns2,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Plus,
  SquarePlus,
  SquareX,
  X,
} from "lucide-react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  TabStrip,
  type TabStripTab,
} from "@misty/ui";
import {
  dockLeaves,
  layoutTabs,
  maxWorkspacePanes,
  openRouteInNewWindow,
  pageHasTabs,
  pageOfRoute,
  spaceOfRoute,
  splitKeepsGrid,
  useDockingMode,
  useWorkspaceStore,
  type DockSplitDirection,
  type WorkspaceLayout,
  type WorkspacePane,
  type WorkspaceView,
} from "@/features/app-windows";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import type { TerminalAgentId } from "@/features/agents";
import { spaceTasksPath } from "@/features/spaces";
import {
  buildThreadPath,
  buildThreadRouteId,
  createBuildThread,
  useBuildThreads,
  useBuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { NewThreadModelPopover } from "@/desktop/shell/DesktopLayout/build-page/NewThreadModelPopover";
import {
  updateLocalRepository,
  useRepositoryRegistry,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { openWorkspaceRouteInTab } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
import { ClosedTabMenuItems, RecentlyClosedCommandSection } from "./ClosedTabsMenu";
import { BotRows, ChannelRows, HubRows, NewTabPopover } from "./NewTabPopover";
import { useTabFaces } from "./UseTabFaces";

type Open = (view: WorkspaceView) => void;

/** Whether the pane can be split on that side and still line up with the others. */
function paneSplits(layout: WorkspaceLayout, paneId: string, side: DockSplitDirection): boolean {
  const root = layoutTabs(layout).find((tab) =>
    dockLeaves(tab.root).some((item) => item.id === paneId),
  )?.root;
  return Boolean(
    root && dockLeaves(root).length < maxWorkspacePanes && splitKeepsGrid(root, paneId, side),
  );
}

/**
 * The tabs of one pane, in the same strip the Toolkit has. They are all places of one page. A tab
 * dragged onto the page splits it, and one dragged onto another pane joins that pane's tabs.
 */
export function PaneTabs({ pane, onOpen }: { pane: WorkspacePane; onOpen: Open }) {
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  const views = pane.views;
  const active = views.find((view) => view.id === pane.activeViewId) ?? views[0];
  const route = active?.route ?? "";
  const page = pageOfRoute(route);
  const spaceId = page === "work" || page === "bots" ? "" : (spaceOfRoute(route) ?? "");
  const faceOf = useTabFaces(scope, page === "chats" ? spaceId : "");
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope).filter((repo) => !repo.hidden);
  const [menuOpen, setMenuOpen] = useState(false);
  const shortcut = useShortcutLabel("workspace.new_tab");
  const arrangeShortcut = useShortcutLabel("workspace.arrange_panes");
  const arranging = useDockingMode((state) => state.on);
  /** How many panes the page is split into, this one included. */
  const split = useWorkspaceStore((state) => {
    const sides = layoutTabs(state.layout).map((tab) => dockLeaves(tab.root));
    return sides.find((panes) => panes.some((item) => item.id === pane.id))?.length ?? 1;
  });
  const splitsRight = useWorkspaceStore((state) => paneSplits(state.layout, pane.id, "right"));
  const splitsDown = useWorkspaceStore((state) => paneSplits(state.layout, pane.id, "down"));
  const hasClosed = useWorkspaceStore((state) => state.closedItems.length > 0);
  const store = useWorkspaceStore.getState;

  /** The side the next new tab goes to, when it was asked for by splitting the only tab. */
  const beside = useRef<DockSplitDirection | null>(null);
  const openInTab = (next: string, another = false) => {
    openWorkspaceRouteInTab(next, onOpen, pane.id, another);
    const side = beside.current;
    beside.current = null;
    if (!side) return;
    const here = dockLeaves(store().layout.root).find((item) => item.id === pane.id);
    const opened = here?.views.find((view) => view.id === here.activeViewId);
    if (opened && opened.id !== active?.id) splitOff(opened, side);
  };
  const splitOff = (view: WorkspaceView, side: DockSplitDirection) => {
    if (store().dockView(view.id, pane.id, side)) onOpen(view);
  };

  const close = (id: string) => {
    if (!store().closeView(id, pane.id)) return;
    const { layout } = store();
    const next = dockLeaves(layout.root).find((item) => item.id === layout.focusedPaneId);
    const view = next?.views.find((item) => item.id === next.activeViewId) ?? next?.views[0];
    if (view) onOpen(view);
  };
  const closeOthers = (id: string) => {
    for (const view of views) if (view.id !== id) store().closeView(view.id, pane.id);
    const kept = views.find((view) => view.id === id);
    if (kept) onOpen(kept);
  };
  const closeToRight = (id: string) => {
    const index = views.findIndex((view) => view.id === id);
    if (index < 0 || index >= views.length - 1) return;
    for (const view of views.slice(index + 1)) store().closeView(view.id, pane.id);
    const kept = views[index];
    if (kept) onOpen(kept);
  };

  const homeOfPage = () => {
    if (page === "automations" || page === "calendar") return `/${page}`;
    if (page === "tasks") return spaceId ? spaceTasksPath(spaceId) : route.split(/[?#]/)[0]!;
    return spaceId ? `/spaces/${encodeURIComponent(spaceId)}/artifacts` : "/library";
  };
  // A new Build tab is a new thread, in the project of the one that is open, or else the last one used.
  const { lastThreadId } = useBuildThreadsState(scope);
  const projectOf = (threadId: string | undefined) => {
    const thread = threads.find((item) => item.id === threadId);
    return thread && repos.find((item) => item.id === thread.folderId);
  };
  const repo = projectOf(buildThreadRouteId(route)) ?? projectOf(lastThreadId) ?? repos[0];
  const startThread = (engine: TerminalAgentId) => {
    if (!repo) return;
    const created = createBuildThread(scope, {
      folderId: repo.id,
      folderPath: repo.path,
      worktreeMode: "local",
      engine,
    });
    if (repo.folded) updateLocalRepository(scope, repo.id, { folded: false });
    openInTab(buildThreadPath(created.id));
  };
  const picks = page === "bots" || page === "hub" || (page === "chats" && Boolean(spaceId));
  const hasTabs = pageHasTabs(page);
  const offersNew = hasTabs && (page === "work" ? Boolean(repo) : page !== "chats" || picks);
  const openMenu = (open: boolean) => {
    if (open) beside.current = null;
    setMenuOpen(open);
  };
  const newTab = (side: DockSplitDirection | null = null) => {
    beside.current = side;
    if (page === "work" || picks) setMenuOpen(true);
    else openInTab(homeOfPage(), true);
  };
  /** Keeps the open tab where it is, with the one next to it, or a new one, on that side. */
  const splitTo = (side: DockSplitDirection) => {
    const at = views.findIndex((view) => view.id === active?.id);
    const next = views[at + 1] ?? views[at - 1];
    if (next) splitOff(next, side);
    else newTab(side);
  };

  const inFront = useCallback(() => {
    const { layout } = useWorkspaceStore.getState();
    return (
      layout.focusedPaneId === pane.id &&
      dockLeaves(layout.root).some((item) => item.id === pane.id)
    );
  }, [pane.id]);
  useShortcutHandler(
    "workspace.new_tab",
    () => newTab(),
    () => offersNew && inFront(),
  );
  useShortcutHandler(
    "workspace.clear_tabs",
    () => {
      if (active) closeOthers(active.id);
    },
    () => views.length > 1 && inFront(),
  );

  if (!hasTabs) return null;

  // The only tab of the only pane stays: there is nothing behind it to show.
  const closable = views.length > 1 || split > 1;
  const splittable = views.length > 1 || offersNew;
  const reopenFromPopover = (view: WorkspaceView) => {
    openMenu(false);
    onOpen(view);
  };
  const pickFromPopover = (nextRoute: string) => {
    openMenu(false);
    openInTab(nextRoute);
  };
  const closedSection = hasClosed ? (
    <RecentlyClosedCommandSection faceOf={faceOf} onReopen={reopenFromPopover} />
  ) : null;
  const tabs = views.map((view, index): TabStripTab => {
    const { label, icon } = faceOf(view);
    const hasTabsToRight = index < views.length - 1;
    return {
      id: view.id,
      label,
      icon,
      closeLabel: closable ? `Close ${label}` : undefined,
      menu: (
        <>
          {views.length > 1 && split < maxWorkspacePanes ? (
            <MenuSubmenu icon={Columns2} label="Split pane" width="sm">
              <MenuItem
                icon={PanelRight}
                label="Split right"
                onSelect={() => splitOff(view, "right")}
              />
              <MenuItem
                icon={PanelLeft}
                label="Split left"
                onSelect={() => splitOff(view, "left")}
              />
              <MenuItem
                icon={PanelBottom}
                label="Split down"
                onSelect={() => splitOff(view, "down")}
              />
              <MenuItem icon={PanelTop} label="Split up" onSelect={() => splitOff(view, "up")} />
            </MenuSubmenu>
          ) : null}
          <MenuItem
            icon={SquarePlus}
            label="Open in new window"
            onSelect={() => void openRouteInNewWindow(view.route)}
          />
          {hasClosed ? (
            <>
              <MenuSeparator />
              <ClosedTabMenuItems faceOf={faceOf} onReopen={onOpen} />
            </>
          ) : null}
          {closable ? (
            <>
              <MenuSeparator />
              <MenuItem icon={X} label="Close tab" onSelect={() => close(view.id)} />
              {hasTabsToRight ? (
                <MenuItem
                  icon={ArrowRightToLine}
                  label="Close tabs to the right"
                  onSelect={() => closeToRight(view.id)}
                />
              ) : null}
              {views.length > 1 ? (
                <MenuItem
                  icon={SquareX}
                  label="Close other tabs"
                  onSelect={() => closeOthers(view.id)}
                />
              ) : null}
            </>
          ) : null}
        </>
      ),
    };
  });

  const stripMenu = (
    <>
      {offersNew ? (
        <MenuItem
          icon={Plus}
          label="New tab"
          shortcut={shortcut || undefined}
          onSelect={() => newTab()}
        />
      ) : null}
      <MenuItem
        icon={Columns2}
        label={arranging ? "Finish arranging" : "Split and arrange"}
        shortcut={arrangeShortcut || undefined}
        onSelect={() => useDockingMode.getState().toggle()}
      />
      {hasClosed ? (
        <>
          <MenuSeparator />
          <ClosedTabMenuItems faceOf={faceOf} onReopen={onOpen} />
        </>
      ) : null}
      {views.length > 1 && active ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={SquareX}
            label="Close other tabs"
            onSelect={() => closeOthers(active.id)}
          />
        </>
      ) : null}
    </>
  );

  const newTabPlaceholder =
    page === "bots"
      ? hasClosed
        ? "Search Bots or closed tabs"
        : "Search Bots"
      : page === "hub"
        ? hasClosed
          ? "Search Hub or closed tabs"
          : "Search Hub"
        : hasClosed
          ? "Search channels or closed tabs"
          : "Search channels";

  return (
    <TabStrip
      inline
      label="Tabs"
      tabs={tabs}
      active={active?.id ?? null}
      stripMenu={stripMenu}
      onSelect={(id) => {
        // What shows stays while the pages are locked, so a press on a tab only picks it up.
        if (useDockingMode.getState().on) return;
        const view = views.find((item) => item.id === id);
        if (view) onOpen(view);
      }}
      onClose={close}
      onReorder={(id, index) => store().moveView(id, pane.id, index)}
      dragCarries={(id) => ({ "workspace-tabs": id })}
      after={
        !offersNew ? undefined : picks ? (
          <NewTabPopover open={menuOpen} onOpenChange={openMenu} placeholder={newTabPlaceholder}>
            {page === "bots" ? (
              <BotRows onPick={pickFromPopover} />
            ) : page === "hub" ? (
              <HubRows onPick={pickFromPopover} />
            ) : (
              <ChannelRows spaceId={spaceId} onPick={pickFromPopover} />
            )}
            {closedSection}
          </NewTabPopover>
        ) : page === "work" && repo ? (
          <NewThreadModelPopover
            scope={scope}
            open={menuOpen}
            onOpenChange={openMenu}
            folderPath={repo.path}
            side="bottom"
            extraSections={closedSection}
            onSelect={startThread}
          >
            <IconButton label={`New thread in ${repo.name}`} shortcut={shortcut || undefined}>
              <Plus />
            </IconButton>
          </NewThreadModelPopover>
        ) : hasClosed ? (
          <ContextMenu>
            <ContextMenuTrigger asChild>
              <IconButton label="New tab" shortcut={shortcut || undefined} onClick={() => newTab()}>
                <Plus />
              </IconButton>
            </ContextMenuTrigger>
            <ContextMenuContent width="sm" aria-label="New tab actions">
              <MenuItem
                icon={Plus}
                label="New tab"
                shortcut={shortcut || undefined}
                onSelect={() => newTab()}
              />
              <MenuSeparator />
              <ClosedTabMenuItems faceOf={faceOf} onReopen={onOpen} />
            </ContextMenuContent>
          </ContextMenu>
        ) : (
          <IconButton label="New tab" shortcut={shortcut || undefined} onClick={() => newTab()}>
            <Plus />
          </IconButton>
        )
      }
      end={
        <>
          {arranging ? (
            <>
              <IconButton
                label="Split right"
                disabled={!splitsRight || !splittable}
                onClick={() => splitTo("right")}
              >
                <PanelRight />
              </IconButton>
              <IconButton
                label="Split down"
                disabled={!splitsDown || !splittable}
                onClick={() => splitTo("down")}
              >
                <PanelBottom />
              </IconButton>
            </>
          ) : null}
          <IconButton
            label={arranging ? "Done" : "Split and arrange"}
            shortcut={arrangeShortcut || undefined}
            aria-pressed={arranging}
            onClick={() => useDockingMode.getState().toggle()}
          >
            <Columns2 />
          </IconButton>
        </>
      }
    />
  );
}
