import { useEffect, type ReactNode } from "react";
import { Search } from "lucide-react";
import {
  activeLayoutView,
  useWorkspaceStore,
  type MistyPage,
  type WorkspaceView,
} from "@/features/app-windows";
import { BrowserTravel } from "@/features/browser";
import {
  Button,
  IconButton,
  OverflowFadeText,
  cn,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
  WorkspaceToolbar,
} from "@misty/ui";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { platform } from "@/shared/platform/os";
import { useSignedInEngines } from "@/features/agents";
import { useBotsStore } from "@/features/sessions";
import { useShortcutLabel } from "@/features/shortcuts";
import {
  BuddyPanelButton,
  SidebarButton,
} from "@/desktop/shell/DesktopLayout/bottom-bar/BottomBarButtons";
import { InboxButton } from "@/desktop/shell/DesktopLayout/inbox/InboxButton";
import { PageAgentsButton } from "@/desktop/shell/DesktopLayout/page-agents/PageAgentsButton";
import { SidebarNav } from "@/desktop/shell/DesktopLayout/navbar/SidebarNav";
import { SpaceSwitcher } from "@/desktop/shell/DesktopLayout/navbar/SpaceSwitcher";
import { useSearchDialog } from "@/desktop/shell/DesktopLayout/search/search_store";
import {
  type PresencePlace,
  setViewingPlace,
  artifactIdFromRoute,
  ChatAvatar,
  useMemberPicture,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";
import { useUserStore } from "@/features/account/core";
import { openWorkspaceRoute } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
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

export function WindowBar(props: {
  terminalTools?: ReactNode;
  railOnly?: boolean;
  gridColumn: number | string;
  side?: "left" | "right";
  captionSlot?: boolean;
  tray?: ReactNode;
  section?: MistyPage;
  onOpen(view: WorkspaceView): void;
}) {
  const activeRoute = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route ?? "");
  const space = useWindowSpace();
  const me = useUserStore((state) => state.me);
  const meId = useUserStore((state) => state.me?.id ?? state.accountId ?? "");
  const meName = me?.username ?? "";
  const presence = useSpacesStore((state) => (space ? state.presenceBySpace[space.id] : undefined));
  const members = useSpacesStore((state) => (space ? state.membersBySpace[space.id] : undefined));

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
  const side = props.side ?? "left";
  const searchShortcut = useShortcutLabel("app.command_palette");
  const signedInEngines = useSignedInEngines();
  const botsById = useBotsStore((state) => state.botsById);
  const botWalkers = Object.values(botsById)
    .filter((b) => !b.archived)
    .map((b) => (b.avatar ? `bot:${b.botId}:${b.avatar}` : `bot:${b.botId}`));
  const walkers = [...signedInEngines.map((id) => `engine:${id}`), ...botWalkers];

  return (
    <WorkspaceToolbar
      gridColumn={props.gridColumn}
      clearsLights={side === "left" && platform() === "macos"}
      sidebarButton={!props.railOnly && <SidebarButton side={side} />}
      walkers={walkers}
      history={props.section === "browser" ? <BrowserTravel /> : <SidebarNav />}
    >
      <div
        data-window-bar-tray=""
        data-misty-window-titlebar-region="true"
        className={cn(
          "flex h-(--ui-window-header) items-center justify-end gap-1.5",
          "pt-[var(--pane-seam-top,0px)]",
          !props.captionSlot && "pr-[var(--pane-seam-right,0px)]",
        )}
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
                          avatarVersion={member?.avatar_version ?? (isMe ? me?.avatar_version : 0)}
                          avatarDecoration={
                            member?.avatar_decoration ?? (isMe ? me?.avatar_decoration : undefined)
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
                      fill
                      className="gap-2 text-left"
                    >
                      <span className="flex min-w-0 items-center gap-2">
                        <PresenceAvatar
                          userId={viewer.user_id}
                          name={avatarName}
                          portraitSlot={member?.portrait_slot}
                          avatarVersion={member?.avatar_version ?? (isMe ? me?.avatar_version : 0)}
                          avatarDecoration={
                            member?.avatar_decoration ?? (isMe ? me?.avatar_decoration : undefined)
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
        {props.section === "browser" || props.section === "files" ? (
          <PageAgentsButton page={props.section} />
        ) : null}
        {props.tray}
        <IconButton
          label="Search"
          shortcut={searchShortcut}
          tooltipSide="bottom"
          data-misty-window-drag-block="true"
          onClick={() => useSearchDialog.getState().setOpen(true)}
        >
          <Search />
        </IconButton>
        <InboxButton side={side} placement="bar" />
        <BuddyPanelButton placement="bar" />
        <SpaceSwitcher side={side} variant="bar" />
        {props.captionSlot ? <div id={windowsCaptionSlotId} className="flex items-center" /> : null}
      </div>
    </WorkspaceToolbar>
  );
}
