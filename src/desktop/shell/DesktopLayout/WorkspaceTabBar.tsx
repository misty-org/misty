import { useEffect, useState, type ReactNode } from "react";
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
  Button,
  OverflowFadeText,
  cn,
  Popover,
  PopoverContent,
  PopoverTrigger,
  RenameItemDialog,
  TabStrip,
  Text,
  WorkspaceToolbar,
  type TabStripGroup,
  type TabStripPerson,
  type TabStripTab,
  type TabStripWorker,
} from "@misty/ui";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { personInitials } from "@/shared/lib/person_initials";
import { platform } from "@/shared/platform/os";
import { useSearchDialog } from "./search/search_store";
import { SidebarButton } from "./BottomBarButtons";
import { SidebarNav } from "./SidebarNav";
import {
  type PresencePlace,
  setViewingPlace,
  artifactIdFromRoute,
  ChatAvatar,
  useAgentPaceStore,
  useMemberPicture,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";
import { useUserStore } from "@/features/account/core";
import { setPageMuted, usePageMedia, type PlayingPage } from "@/features/browser";
import { usePlayingSources } from "./page_media_views";
import { GroupMenu, TabMenu } from "./WorkspaceTabMenus";
import { NewTabButton } from "./NewTabButton";
import { useWorkspaceTabRename } from "./WorkspaceTabRename";
import { WorkspaceTabIcon } from "./WorkspaceTabIcon";
import { openWorkspaceRoute } from "./space_navigation";
import { preloadWorkspaceSurface } from "./workspace_surface_loaders";
import { windowsCaptionSlotId } from "./WindowsTitlebarControls";

function presencePlaceFromRoute(route: string): { place: PresencePlace; itemId: string } | null {
  const clean = route.split("?")[0] ?? "";
  const threadMatch = clean.match(/\/threads\/([^/]+)/);
  if (threadMatch?.[1]) return { place: "thread", itemId: decodeURIComponent(threadMatch[1]) };
  const channelMatch = clean.match(/\/channels\/([^/]+)/);
  if (channelMatch?.[1]) return { place: "channel", itemId: decodeURIComponent(channelMatch[1]) };
  const projectMatch = clean.match(/\/tasks\/([^/]+)/);
  if (projectMatch?.[1]) return { place: "project", itemId: decodeURIComponent(projectMatch[1]) };
  const fileMatch = artifactIdFromRoute(clean);
  if (fileMatch) return { place: "file", itemId: fileMatch };
  return null;
}

function routeFromPresencePlace(spaceId: string, place?: string, itemId?: string): string | null {
  if (!place) return null;
  if (place === "hub") return `/spaces/${encodeURIComponent(spaceId)}/tasks`;
  if (place === "channel" && itemId)
    return `/spaces/${encodeURIComponent(spaceId)}/channels/${encodeURIComponent(itemId)}`;
  if (place === "project" && itemId)
    return `/spaces/${encodeURIComponent(spaceId)}/tasks/${encodeURIComponent(itemId)}`;
  if (place === "file" && itemId)
    return `/spaces/${encodeURIComponent(spaceId)}/artifacts/${encodeURIComponent(itemId)}`;
  return null;
}

function PresenceAvatar(props: {
  userId: string;
  name: string;
  avatarVersion?: number;
  portraitSlot?: number | null;
  avatarDecoration?: unknown;
  size?: "xs" | "sm";
}) {
  const picture = useMemberPicture(props.userId, props.avatarVersion ?? 0, props.portraitSlot);
  return (
    <ChatAvatar
      id={props.userId}
      name={props.name}
      size={props.size ?? "xs"}
      src={picture ?? undefined}
      outline={avatarOutline(props.avatarDecoration)}
    />
  );
}

export function WorkspaceTabBar(props: {
  terminalTools?: ReactNode;
  railOnly?: boolean;
  rightSidebarToggle?: ReactNode;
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
  const space = useWindowSpace();
  const me = useUserStore((state) => state.me);
  const meId = useUserStore((state) => state.me?.id ?? state.accountId ?? "");
  const rename = useWorkspaceTabRename(layout, meId, space?.id);
  const meName = me?.username ?? "";
  const presence = useSpacesStore((state) => (space ? state.presenceBySpace[space.id] : undefined));
  const members = useSpacesStore((state) => (space ? state.membersBySpace[space.id] : undefined));
  const activeTab = tabs.find((tab) => tab.id === layout.activeTabId);
  const activeRoute = activeTab ? (activeLayoutView(activeTab)?.route ?? "") : "";

  useEffect(() => {
    if (space && (presence?.length ?? 0) > 0 && !members) {
      void useSpacesStore.getState().loadMembers(space.id);
    }
  }, [space, presence?.length, members]);

  useEffect(() => {
    if (!space) return;
    const found = presencePlaceFromRoute(activeRoute);
    if (found) {
      setViewingPlace({ spaceId: space.id, place: found.place, itemId: found.itemId || undefined });
    }
  }, [space, activeRoute]);

  const memberOf = (userId: string) => members?.find((member) => member.user_id === userId);
  const memberName = (userId: string) => memberOf(userId)?.name || "Member";

  const onlineOthers = (presence ?? []).filter((viewer) => viewer.user_id !== meId);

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
      people: (() => {
        const people: TabStripPerson[] = [];
        const seenPeople = new Set<string>();
        for (const pane of paneViews) {
          const target = presencePlaceFromRoute(pane.route);
          if (!target) continue;
          for (const viewer of onlineOthers) {
            if (seenPeople.has(viewer.user_id)) continue;
            if (viewer.place === target.place && (viewer.item_id ?? "") === target.itemId) {
              seenPeople.add(viewer.user_id);
              const member = memberOf(viewer.user_id);
              const name = member?.name || "Member";
              people.push({
                id: viewer.user_id,
                name,
                face: (
                  <PresenceAvatar
                    userId={viewer.user_id}
                    name={name}
                    portraitSlot={member?.portrait_slot}
                    avatarVersion={member?.avatar_version}
                    avatarDecoration={member?.avatar_decoration}
                    size="xs"
                  />
                ),
              });
            }
          }
        }
        return people.length ? people : undefined;
      })(),
      label,
      icon: <WorkspaceTabIcon view={view ?? undefined} />,
      closeLabel: `Close ${label}`,
      group: tab.group,
      menu: (
        <TabMenu
          tab={tab}
          onRename={() => rename.open(tab)}
          renameShortcut={rename.shortcut}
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
    <>
      <WorkspaceToolbar
        gridColumn={props.gridColumn}
        clearsLights={clearsLights}
        sidebarButton={!props.railOnly && <SidebarButton side={side} />}
        history={<SidebarNav />}
        onSearch={() => useSearchDialog.getState().setOpen(true)}
      >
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
            <div
              data-workspace-tab-tray=""
              className={cn("flex items-center gap-1.5", !props.captionSlot && "pr-2")}
            >
              {props.terminalTools}
              {space && onlineOthers.length > 0 ? (
                <Popover>
                  <PopoverTrigger asChild>
                    <Button
                      variant="quiet"
                      type="button"
                      data-workspace-presence=""
                      aria-label={`${presence!.length} here`}
                      className="gap-1.5"
                    >
                      <span className="flex items-center -space-x-1.5">
                        {presence!.slice(0, 5).map((viewer) => {
                          const member = memberOf(viewer.user_id);
                          const isMe = viewer.user_id === meId;
                          const avatarName = isMe
                            ? member?.name || meName || "You"
                            : member?.name || "Member";
                          return (
                            <span key={viewer.user_id} className="flex rounded-full">
                              <PresenceAvatar
                                userId={viewer.user_id}
                                name={avatarName}
                                portraitSlot={member?.portrait_slot}
                                avatarVersion={
                                  member?.avatar_version ?? (isMe ? me?.avatar_version : 0)
                                }
                                avatarDecoration={
                                  member?.avatar_decoration ??
                                  (isMe ? me?.avatar_decoration : undefined)
                                }
                                size="xs"
                              />
                            </span>
                          );
                        })}
                      </span>
                      {presence!.length > 5 ? (
                        <Text as="span" bare size="meta" tone="muted">
                          +{presence!.length - 5}
                        </Text>
                      ) : null}
                      <Text as="span" bare size="meta" data-presence-count="">
                        {presence!.length}
                      </Text>
                    </Button>
                  </PopoverTrigger>
                  <PopoverContent
                    align="end"
                    kind="flush"
                    size="sm"
                    aria-label="People here"
                    collisionPadding={8}
                  >
                    <div className="flex max-h-(--radix-popover-content-available-height) min-w-0 flex-col gap-0.5 overflow-y-auto p-1">
                      {presence!.map((viewer) => {
                        const member = memberOf(viewer.user_id);
                        const isMe = viewer.user_id === meId;
                        const label = isMe ? "You" : memberName(viewer.user_id);
                        const avatarName = isMe ? member?.name || meName || "You" : label;
                        const targetRoute = routeFromPresencePlace(
                          space.id,
                          viewer.place,
                          viewer.item_id,
                        );
                        return (
                          <Button
                            variant="quiet"
                            key={viewer.user_id}
                            type="button"
                            disabled={!targetRoute}
                            onClick={() => {
                              if (targetRoute) openWorkspaceRoute(targetRoute, props.onOpen);
                            }}
                            justify="between"
                            className="gap-2 text-left"
                          >
                            <span className="flex min-w-0 items-center gap-2">
                              <PresenceAvatar
                                userId={viewer.user_id}
                                name={avatarName}
                                portraitSlot={member?.portrait_slot}
                                avatarVersion={
                                  member?.avatar_version ?? (isMe ? me?.avatar_version : 0)
                                }
                                avatarDecoration={
                                  member?.avatar_decoration ??
                                  (isMe ? me?.avatar_decoration : undefined)
                                }
                                size="xs"
                              />
                              <OverflowFadeText>{label}</OverflowFadeText>
                            </span>
                            {viewer.place ? (
                              <Text as="span" bare size="meta" tone="muted">
                                {viewer.place}
                              </Text>
                            ) : null}
                          </Button>
                        );
                      })}
                    </div>
                  </PopoverContent>
                </Popover>
              ) : null}
              {props.rightSidebarToggle}
              {props.captionSlot ? (
                <div id={windowsCaptionSlotId} className="flex items-center" />
              ) : null}
            </div>
          }
          windowEdge
        />
      </WorkspaceToolbar>
      {rename.dialog}
      {naming ? (
        <RenameItemDialog
          key={naming.id}
          title={naming.title ? "Rename group" : "Name group"}
          initialName={naming.title}
          onConfirm={async (title) => store().updateTabGroup(naming.id, { title })}
          onClose={() => setNaming(null)}
        />
      ) : null}
    </>
  );
}
