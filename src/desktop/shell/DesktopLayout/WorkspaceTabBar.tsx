import { Search } from "lucide-react";
import { useState } from "react";
import {
  activeLayoutView,
  dockTreeViews,
  isEmptyTab,
  layoutTabs,
  tabLabel,
  useWorkspaceStore,
  type WorkspaceTabGroup,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  AgentFace,
  cn,
  IconButton,
  RenameItemDialog,
  TabStrip,
  windowToolbarClass,
  type TabStripGroup,
  type TabStripTab,
  type TabStripWorker,
} from "@misty/ui";
import { personInitials } from "@/shared/lib/person_initials";
import { platform } from "@/shared/platform/os";
import { useSearchDialog } from "./search/search_store";
import { SidebarNav } from "./SidebarNav";
import { SidebarToggleButton } from "./SidebarToggleButton";
import { artifactIdFromRoute, useAgentPaceStore } from "@/features/spaces";
import { setPageMuted, usePageMedia, type PlayingPage } from "@/features/browser";
import { usePlayingSources } from "./page_media_views";
import { GroupMenu, TabMenu } from "./WorkspaceTabMenus";
import { NewTabButton } from "./NewTabButton";
import { WorkspaceTabIcon } from "./WorkspaceTabIcon";
import { preloadWorkspaceSurface } from "./workspace_surface_loaders";
import { windowsCaptionSlotId } from "./WindowsTitlebarControls";

export function WorkspaceTabBar(props: {
  gridColumn: number | string;
  side?: "left" | "right";
  captionSlot?: boolean;
  onOpen(view: WorkspaceView): void;
  onClosed(): void;
}) {
  const layout = useWorkspaceStore((state) => state.layout);
  const [naming, setNaming] = useState<WorkspaceTabGroup | null>(null);
  const store = useWorkspaceStore.getState;
  const tabs = layoutTabs(layout).filter((tab) => !isEmptyTab(tab));
  const groups = layout.groups ?? [];
  const close = (id: string) => {
    if (store().closeTab(id)) props.onClosed();
  };
  const sources = usePlayingSources();
  const mutedPages = usePageMedia((state) => state.muted);
  const activeByArtifact = useAgentPaceStore((state) => state.activeByArtifact);
  const playingIn = new Map<string, PlayingPage[]>();
  for (const source of sources)
    if (source.view && source.page.media.playing)
      playingIn.set(source.view.id, [...(playingIn.get(source.view.id) ?? []), source.page]);
  const items: TabStripTab[] = tabs.map((tab) => {
    const view = activeLayoutView(tab);
    const label = tabLabel(tab);
    const paneViews = dockTreeViews(tab.root);
    const playing = paneViews.flatMap((pane) => playingIn.get(pane.id) ?? []);
    const muted = playing.length > 0 && playing.every((page) => mutedPages[page.key]);
    const working: TabStripWorker[] = [];
    const seenAgents = new Set<string>();
    for (const pane of paneViews) {
      const artifactId = artifactIdFromRoute(pane.route);
      if (!artifactId) continue;
      for (const work of activeByArtifact[artifactId] ?? []) {
        if (seenAgents.has(work.agentId)) continue;
        seenAgents.add(work.agentId);
        working.push({
          id: work.agentId,
          name: work.name,
          tone: work.tone,
          doing: work.detail,
          face: (
            <AgentFace size="glyph" tone={work.tone}>
              {personInitials(work.name)}
            </AgentFace>
          ),
        });
      }
    }
    return {
      id: tab.id,
      sound: playing.length
        ? {
            muted,
            onToggle: () => playing.forEach((page) => setPageMuted(page, !muted)),
          }
        : undefined,
      working: working.length ? working : undefined,
      label,
      icon: <WorkspaceTabIcon view={view ?? undefined} />,
      closeLabel: `Close ${label}`,
      group: tab.group,
      menu: (
        <TabMenu
          tab={tab}
          groups={groups}
          onClose={() => close(tab.id)}
          onChanged={props.onClosed}
        />
      ),
    };
  });
  const stripGroups: TabStripGroup[] = groups.map((group) => ({
    id: group.id,
    label: group.title,
    color: group.color,
    collapsed: group.collapsed,
    menu: (
      <GroupMenu
        group={group}
        onName={() => setNaming(group)}
        onOpen={props.onOpen}
        onChanged={props.onClosed}
      />
    ),
  }));
  const select = (id: string) => {
    const view = store().selectTab(id);
    if (view) props.onOpen(view);
  };

  const side = props.side ?? "left";
  const clearsLights = side === "left" && platform() === "macos";

  return (
    <div
      className={cn("flex min-w-0 items-center", windowToolbarClass)}
      style={{ gridColumn: props.gridColumn, gridRow: 2 }}
      data-window-toolbar="beside-drawer"
      data-misty-window-titlebar-region="true"
    >
      <div
        className={cn(
          "misty-sidebar-head flex h-(--ui-window-header) min-h-(--ui-window-header) shrink-0 items-center gap-0.5 pt-[var(--pane-seam-top,0px)] pr-1",
          clearsLights ? "pl-20" : "pl-3",
        )}
        data-misty-window-titlebar-region="true"
        data-browser-toolbar
        data-sidebar
      >
        <SidebarToggleButton side={side} />
        <div className="flex items-center [&_[data-browser-toolbar]]:gap-0.5">
          <SidebarNav />
        </div>
        <IconButton label="Search" onClick={() => useSearchDialog.getState().setOpen(true)}>
          <Search />
        </IconButton>
      </div>
      <div className="min-w-0 flex-1">
        <TabStrip
          label="Open pages"
          tabs={items}
          groups={stripGroups}
          active={layout.activeTabId ?? null}
          onSelect={select}
          onApproach={(id) => {
            const tab = tabs.find((candidate) => candidate.id === id);
            for (const view of tab ? dockTreeViews(tab.root) : []) preloadWorkspaceSurface(view);
          }}
          dragCarries={(id) => {
            const tab = tabs.find((candidate) => candidate.id === id);
            const view = tab && activeLayoutView(tab);
            return view ? { "workspace-tabs": view.id } : undefined;
          }}
          onDragDwell={select}
          onClose={close}
          onReorder={(id, index, group) => {
            const rest = layoutTabs(store().layout)
              .map((tab) => tab.id)
              .filter((other) => other !== id);
            const target = items.filter((item) => item.id !== id)[index]?.id;
            store().moveTab(id, target ? rest.indexOf(target) : rest.length, group);
          }}
          onToggleGroup={(id) => {
            const view = store().toggleTabGroup(id);
            if (view) props.onOpen(view);
          }}
          onDropOnTab={(id, target) => store().groupTabWith(id, target)}
          onDropOnGroup={(id, group) => store().addTabToGroup(id, group)}
          onMoveGroup={(group, before) => store().moveTabGroup(group, before)}
          after={<NewTabButton />}
          end={
            props.captionSlot ? (
              <div id={windowsCaptionSlotId} className="flex items-center" />
            ) : undefined
          }
          windowEdge
        />
      </div>
      {naming ? (
        <RenameItemDialog
          key={naming.id}
          title={naming.title ? "Rename group" : "Name group"}
          initialName={naming.title}
          onConfirm={async (title) => store().updateTabGroup(naming.id, { title })}
          onClose={() => setNaming(null)}
        />
      ) : null}
    </div>
  );
}
