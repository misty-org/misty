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
  Ungroup,
  X,
} from "lucide-react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  FramedBar,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  TabStrip,
  cn,
  type TabStripTab,
} from "@misty-ui/desktop";
import {
  activeLayoutView,
  dockLeaves,
  layoutTabs,
  maxWorkspacePanes,
  openRouteInNewWindow,
  pageHasTabs,
  pageOfTab,
  sameTabStrip,
  spaceOfRoute,
  splitKeepsGrid,
  useDockingMode,
  useWorkspaceStore,
  type DockSplitDirection,
  type WorkspaceTab,
  type WorkspaceView,
} from "@/features/app-windows";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import { spaceTasksPath } from "@/features/spaces";
import {
  buildThreadPath,
  buildThreadRouteId,
  useBuildThreads,
  useBuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { startDefaultBuildThread } from "@/desktop/shell/DesktopLayout/build-page/startDefaultThread";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import {
  openWorkspaceRouteIn,
  openWorkspaceRouteInTab,
} from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import { ClosedTabMenuItems, RecentlyClosedCommandSection } from "./ClosedTabsMenu";
import { BotRows, ChannelRows, HubRows, NewTabPopover } from "./NewTabPopover";
import { useTabFaces } from "./UseTabFaces";

type Open = (view: WorkspaceView) => void;

function tabView(tab: WorkspaceTab): WorkspaceView | undefined {
  const active = activeLayoutView(tab);
  if (active && !active.placeholder) return active;
  return dockLeaves(tab.root)
    .flatMap((pane) => pane.views)
    .find((view) => !view.placeholder);
}

/**
 * The single tab bar for a page, spanning the full width above all split panes. Each tab in the
 * strip represents a `WorkspaceTab` that can itself hold 1–4 split panels; split panels never
 * render their own tab bar.
 */
export function PageTabBar({
  tab,
  active: workspaceActive,
  onOpen,
}: {
  tab: WorkspaceTab;
  active: boolean;
  onOpen: Open;
}) {
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  const currentView = tabView(tab);
  const route = currentView?.route ?? "";
  const page = pageOfTab(tab);
  const spaceId = !page || page === "work" || page === "bots" ? "" : (spaceOfRoute(route) ?? "");
  const faceOf = useTabFaces(scope, page === "chats" ? spaceId : "");
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope).filter((repo) => !repo.hidden);
  const [menuOpen, setMenuOpen] = useState(false);
  const shortcut = useShortcutLabel("workspace.new_tab");
  const arrangeShortcut = useShortcutLabel("workspace.arrange_panes");
  const arranging = useDockingMode((state) => state.on);

  const allTabs = useWorkspaceStore((state) => layoutTabs(state.layout));
  const hasClosed = useWorkspaceStore((state) => state.closedItems.length > 0);
  const store = useWorkspaceStore.getState;

  const pageTabs = page
    ? allTabs.filter((candidate) => sameTabStrip(pageOfTab(candidate), page))
    : [];
  const panes = dockLeaves(tab.root);
  const split = panes.length;
  const focusedPaneId = tab.focusedPaneId;
  const splitsRight = split < maxWorkspacePanes && splitKeepsGrid(tab.root, focusedPaneId, "right");
  const splitsDown = split < maxWorkspacePanes && splitKeepsGrid(tab.root, focusedPaneId, "down");

  /** When splitting with a brand-new view, holds which side of the focused pane to dock it on. */
  const beside = useRef<DockSplitDirection | null>(null);
  const openNext = (next: string, another = false) => {
    const side = beside.current;
    beside.current = null;
    if (side) {
      openWorkspaceRouteIn(next, side, onOpen);
      return;
    }
    openWorkspaceRouteInTab(next, onOpen, undefined, another);
  };

  const syncFocused = () => {
    const { layout } = store();
    const view = activeLayoutView(layout);
    if (view) onOpen(view);
  };

  const closeTab = (id: string) => {
    if (!store().closeTab(id)) return;
    syncFocused();
  };
  const closeSplit = (paneId: string) => {
    if (!store().closePane(paneId)) return;
    syncFocused();
  };
  const closeOthers = (id: string) => {
    for (const candidate of pageTabs) {
      if (candidate.id !== id) store().closeTab(candidate.id);
    }
    const kept = store().selectTab(id);
    if (kept) onOpen(kept);
  };
  const closeToRight = (id: string) => {
    const index = pageTabs.findIndex((candidate) => candidate.id === id);
    if (index < 0 || index >= pageTabs.length - 1) return;
    for (const candidate of pageTabs.slice(index + 1)) store().closeTab(candidate.id);
    const kept = store().selectTab(id);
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
  const startThread = () => {
    if (!repo) return;
    const created = startDefaultBuildThread({ account, scope, repo });
    openNext(buildThreadPath(created.id));
  };

  const picks = page === "bots" || page === "hub" || (page === "chats" && Boolean(spaceId));
  const hasTabs = Boolean(page && pageHasTabs(page));
  const offersNew = hasTabs && (page === "work" ? Boolean(repo) : page !== "chats" || picks);
  const openMenu = (open: boolean) => {
    if (open) beside.current = null;
    setMenuOpen(open);
  };
  const newTab = (side: DockSplitDirection | null = null) => {
    beside.current = side;
    if (page === "work") startThread();
    else if (picks) setMenuOpen(true);
    else openNext(homeOfPage(), true);
  };

  const isInFront = useCallback(() => {
    return workspaceActive && store().layout.activeTabId === tab.id;
  }, [store, tab.id, workspaceActive]);

  useShortcutHandler(
    "workspace.new_tab",
    () => newTab(),
    () => offersNew && isInFront(),
  );
  useShortcutHandler(
    "workspace.clear_tabs",
    () => closeOthers(tab.id),
    () => pageTabs.length > 1 && isInFront(),
  );

  if (!hasTabs) return null;

  const nothingOpen = pageTabs.length < 2 && split < 2 && !currentView;
  const closable = Boolean(currentView);
  const pageTabIds = pageTabs.map((candidate) => candidate.id);

  const reopenFromPopover = (view: WorkspaceView) => {
    openMenu(false);
    onOpen(view);
  };
  const pickFromPopover = (nextRoute: string) => {
    openMenu(false);
    openNext(nextRoute);
  };
  const closedSection = hasClosed ? (
    <RecentlyClosedCommandSection faceOf={faceOf} onReopen={reopenFromPopover} />
  ) : null;

  const dockTabIntoActive = (sourceTab: WorkspaceTab, side: DockSplitDirection) => {
    const view = tabView(sourceTab);
    if (!view) return;
    if (store().dockView(view.id, focusedPaneId, side)) onOpen(view);
  };

  const tabs = pageTabs.map((item, index): TabStripTab => {
    const itemPanes = dockLeaves(item.root);
    const isSplit = itemPanes.length > 1;
    const itemView = tabView(item);
    const primaryFace = itemView ? faceOf(itemView) : { label: "New tab", icon: null };
    const paneLabels = itemPanes.map((pane) => {
      const view = pane.views.find((v) => v.id === pane.activeViewId) ?? pane.views[0];
      return view ? faceOf(view).label : "New tab";
    });
    const label = item.title?.trim() || primaryFace.label;
    const full = isSplit ? paneLabels.join(" | ") : label;
    const isCurrent = item.id === tab.id;
    const hasTabsToRight = index < pageTabs.length - 1;
    const canSplitHere = split < maxWorkspacePanes && (isCurrent ? offersNew : Boolean(itemView));

    return {
      id: item.id,
      label,
      full,
      icon: isSplit ? <Columns2 aria-hidden="true" /> : primaryFace.icon,
      closeLabel: closable ? `Close ${label}` : undefined,
      menu: (
        <>
          {canSplitHere ? (
            <MenuSubmenu icon={Columns2} label="Split pane" width="sm">
              <MenuItem
                icon={PanelRight}
                label="Split right"
                onSelect={() => (isCurrent ? newTab("right") : dockTabIntoActive(item, "right"))}
              />
              <MenuItem
                icon={PanelLeft}
                label="Split left"
                onSelect={() => (isCurrent ? newTab("left") : dockTabIntoActive(item, "left"))}
              />
              <MenuItem
                icon={PanelBottom}
                label="Split down"
                onSelect={() => (isCurrent ? newTab("down") : dockTabIntoActive(item, "down"))}
              />
              <MenuItem
                icon={PanelTop}
                label="Split up"
                onSelect={() => (isCurrent ? newTab("up") : dockTabIntoActive(item, "up"))}
              />
            </MenuSubmenu>
          ) : null}
          {isSplit ? (
            <>
              <MenuItem
                icon={Ungroup}
                label="Separate splits into tabs"
                onSelect={() => {
                  if (store().separateTabSplits(item.id)) syncFocused();
                }}
              />
              {isCurrent ? (
                <MenuItem
                  icon={X}
                  label="Close active split"
                  onSelect={() => closeSplit(item.focusedPaneId)}
                />
              ) : null}
            </>
          ) : null}
          {itemView ? (
            <MenuItem
              icon={SquarePlus}
              label="Open in new window"
              onSelect={() => void openRouteInNewWindow(itemView.route)}
            />
          ) : null}
          {hasClosed ? (
            <>
              <MenuSeparator />
              <ClosedTabMenuItems faceOf={faceOf} onReopen={onOpen} />
            </>
          ) : null}
          {closable ? (
            <>
              <MenuSeparator />
              <MenuItem icon={X} label="Close tab" onSelect={() => closeTab(item.id)} />
              {hasTabsToRight ? (
                <MenuItem
                  icon={ArrowRightToLine}
                  label="Close tabs to the right"
                  onSelect={() => closeToRight(item.id)}
                />
              ) : null}
              {pageTabs.length > 1 ? (
                <MenuItem
                  icon={SquareX}
                  label="Close other tabs"
                  onSelect={() => closeOthers(item.id)}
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
      {offersNew && splitsRight ? (
        <MenuItem icon={PanelRight} label="Split right" onSelect={() => newTab("right")} />
      ) : null}
      {offersNew && splitsDown ? (
        <MenuItem icon={PanelBottom} label="Split down" onSelect={() => newTab("down")} />
      ) : null}
      {split > 1 ? (
        <MenuItem icon={X} label="Close active split" onSelect={() => closeSplit(focusedPaneId)} />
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
      {pageTabs.length > 1 ? (
        <>
          <MenuSeparator />
          <MenuItem icon={SquareX} label="Close other tabs" onSelect={() => closeOthers(tab.id)} />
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
    <div className={cn("min-w-0 shrink-0 border-b", nothingOpen && "hidden")}>
      <FramedBar
        className="pl-(--ui-bar-inset)"
        start={
          <TabStrip
            inline
            label="Tabs"
            tabs={tabs}
            active={tab.id}
            stripMenu={stripMenu}
            onSelect={(id) => {
              if (useDockingMode.getState().on) return;
              const view = store().selectTab(id);
              if (view) onOpen(view);
            }}
            onClose={closeTab}
            onReorder={(id, index) => store().moveTab(id, index, pageTabIds)}
            dragCarries={(id) => {
              const target = pageTabs.find((candidate) => candidate.id === id);
              const view = target && tabView(target);
              return view ? { "workspace-tabs": view.id } : undefined;
            }}
            after={
              !offersNew ? undefined : picks ? (
                <NewTabPopover
                  open={menuOpen}
                  onOpenChange={openMenu}
                  placeholder={newTabPlaceholder}
                >
                  {page === "bots" ? (
                    <BotRows onPick={pickFromPopover} />
                  ) : page === "hub" ? (
                    <HubRows onPick={pickFromPopover} />
                  ) : (
                    <ChannelRows spaceId={spaceId} onPick={pickFromPopover} />
                  )}
                  {closedSection}
                </NewTabPopover>
              ) : hasClosed ? (
                <ContextMenu>
                  <ContextMenuTrigger asChild>
                    <IconButton
                      label={page === "work" && repo ? `New thread in ${repo.name}` : "New tab"}
                      shortcut={shortcut || undefined}
                      onClick={() => newTab()}
                    >
                      <Plus />
                    </IconButton>
                  </ContextMenuTrigger>
                  <ContextMenuContent width="sm" aria-label="New tab actions">
                    <MenuItem
                      icon={Plus}
                      label={page === "work" && repo ? `New thread in ${repo.name}` : "New tab"}
                      shortcut={shortcut || undefined}
                      onSelect={() => newTab()}
                    />
                    <MenuSeparator />
                    <ClosedTabMenuItems faceOf={faceOf} onReopen={onOpen} />
                  </ContextMenuContent>
                </ContextMenu>
              ) : (
                <IconButton
                  label={page === "work" && repo ? `New thread in ${repo.name}` : "New tab"}
                  shortcut={shortcut || undefined}
                  onClick={() => newTab()}
                >
                  <Plus />
                </IconButton>
              )
            }
            end={
              <>
                {split > 1 ? (
                  <IconButton label="Close active split" onClick={() => closeSplit(focusedPaneId)}>
                    <X />
                  </IconButton>
                ) : null}
                {arranging ? (
                  <>
                    <IconButton
                      label="Split right"
                      disabled={!splitsRight || !offersNew}
                      onClick={() => newTab("right")}
                    >
                      <PanelRight />
                    </IconButton>
                    <IconButton
                      label="Split down"
                      disabled={!splitsDown || !offersNew}
                      onClick={() => newTab("down")}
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
        }
      />
    </div>
  );
}
