import { peopleWithRole } from "@misty/work/spaces/space_rights";
import {
  GripVertical,
  Link2,
  Lock,
  Plus,
  ShieldCheck,
  SlidersHorizontal,
  Users,
  X,
} from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import {
  FramedBar,
  FramedPage,
  IconButton,
  NavList,
  NavRow,
  NavRowLabel,
  PaneLoading,
  Portal,
  RoleDot,
  RowGroupStack,
  SectionHeading,
  Text,
  WorkspaceOverlay,
  reorderIds,
  spaceIcons,
  usePointerReorder,
} from "@misty/ui";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  ChannelOverwrite,
  Space,
  SpaceConversation,
} from "@/features/spaces/api/dto/entities";
import { channelLayout } from "@misty/work/spaces/channel_layout";
import { channelAudience } from "@misty/work/spaces/channel_audience";
import { useSpaceConversations } from "@/features/spaces/chat/sidebar/use_space_conversations";
import { useSettingsDraftsHost } from "@/features/spaces/components/SettingsDrafts";
import { isPrivate } from "@misty/work/spaces/channel_access";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";
import { spaceNavigationName } from "@misty/work/spaces/space_lifecycle";
import { SpaceDangerSection, SpaceGeneralSection } from "./OverviewPage";
import { SpaceSecuritySection } from "./SpaceSecuritySection";
import { SpaceInvitationsPage, SpacePeoplePage } from "./PeoplePage";
import { SpaceRolePage, useSpaceRolesState } from "./RolesPage";
import { SpaceChannelPage } from "./SpaceChannelPage";
import { TeamEnvironmentSection } from "./team-env/TeamEnvironmentSection";
import { useRolesView } from "./roles_view_store";
import { useSpaceInvitations } from "./space_people";
import {
  canDeleteSpace,
  canEditSpace,
  canManageSecurity,
  spaceSettingsPages,
  type SpaceSettingsPage,
} from "@misty/work/spaces/space_settings_pages";

type Route =
  | { kind: "general" }
  | { kind: "people" }
  | { kind: "invitations" }
  | { kind: "team-env" }
  | { kind: "role"; id: string; initialTab?: "permissions" | "members" | "customize" }
  | { kind: "channel"; id: string };

export function SpaceSettings(props: {
  space: Space;
  page: SpaceSettingsPage | null;
  onClose: () => void;
}) {
  const { space, page, onClose } = props;
  const pages = spaceSettingsPages(space);
  const open = Boolean(page && pages.length);
  const canGeneral = canEditSpace(space) || canDeleteSpace(space) || canManageSecurity(space);
  const canInvite = spaceCan(space, "space.invite");
  const canChannels = space.role === "owner" || spaceCan(space, "channels.manage");

  const rolesState = useSpaceRolesState(space);
  const { conversations, categories, upsert, reload } = useSpaceConversations(space.id);
  const channels = conversations.filter((item) => channelAudience(item) === "space");
  const layout = channelLayout(channels, categories);
  const invitations = useSpaceInvitations(space.id, open && canInvite);

  const pick = useRolesView((state) => state.bySpace[space.id]);
  const view = useRolesView.getState();

  const defaultRoleId = rolesState.custom[0]?.id ?? rolesState.everyone?.id ?? "";

  const routeForPage = (target: SpaceSettingsPage | null): Route => {
    if (target === "overview" && canGeneral) return { kind: "general" };
    if (target === "roles" && rolesState.canRoles && defaultRoleId)
      return { kind: "role", id: defaultRoleId };
    if (target === "roles" && canChannels && channels[0])
      return { kind: "channel", id: channels[0].id };
    if (target === "people") return { kind: "people" };
    return canGeneral ? { kind: "general" } : { kind: "people" };
  };

  const [route, setRoute] = useState<Route>(() => (pick ? pick : routeForPage(page)));
  const [askedPage, setAskedPage] = useState(page);
  const [askedPick, setAskedPick] = useState(pick);

  if (page !== askedPage) {
    setAskedPage(page);
    if (page && !pick) setRoute(routeForPage(page));
  }
  if (pick !== askedPick) {
    setAskedPick(pick);
    if (pick) setRoute(pick);
  }

  const resolvedRoute: Route =
    route.kind === "role" && !route.id && defaultRoleId ? { ...route, id: defaultRoleId } : route;

  const [barStart, setBarStart] = useState<HTMLElement | null>(null);
  const [barActions, setBarActions] = useState<HTMLElement | null>(null);

  const close = () => {
    if (pick) view.close(space.id);
    onClose();
  };
  const drafts = useSettingsDraftsHost(close);
  const select = (next: Route) =>
    drafts.guard(() => {
      if (pick) view.close(space.id);
      setRoute(next);
    });

  const name = `${spaceNavigationName(space)} preferences`;

  const saveChannelAccess = async (conversation: SpaceConversation, next: ChannelOverwrite[]) => {
    upsert({ ...conversation, overwrites: next });
    try {
      const updated = await spacesAPI.setChannelOverwrites(space.id, conversation.id, next);
      upsert(updated);
    } catch (error) {
      await reload();
      throw error;
    }
  };

  const renderBar = (controls: { start?: ReactNode; actions?: ReactNode }) => (
    <>
      {controls.start && barStart ? <Portal container={barStart}>{controls.start}</Portal> : null}
      {controls.actions && barActions ? (
        <Portal container={barActions}>{controls.actions}</Portal>
      ) : null}
    </>
  );

  const activeRole =
    resolvedRoute.kind === "role"
      ? rolesState.roles?.find((item) => item.id === resolvedRoute.id)
      : undefined;
  const activeChannel =
    resolvedRoute.kind === "channel"
      ? channels.find((item) => item.id === resolvedRoute.id)
      : undefined;

  const orderedChannels = [
    ...layout.loose,
    ...layout.categories.flatMap((group) => group.channels),
  ];

  const roleReorderScope = useId();
  const customRoleIds = rolesState.custom.map((item) => item.id);
  const reorderCustomRoles = (id: string, target: string, after: boolean) => {
    const dragged = rolesState.custom.find((item) => item.id === id);
    if (!dragged || !rolesState.editable(dragged)) return;
    rolesState.reorder(reorderIds(customRoleIds, [id], target, after));
  };
  const roleReorder = usePointerReorder<HTMLDivElement>({
    scope: roleReorderScope,
    axis: "y",
    getDrag: (id) => {
      const item = rolesState.custom.find((entry) => entry.id === id);
      return item && rolesState.editable(item) ? { id, label: item.name } : null;
    },
    onDrop: (drag, target, after) => reorderCustomRoles(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const target = customRoleIds[customRoleIds.indexOf(id) + direction];
      if (target) reorderCustomRoles(id, target, direction === 1);
    },
  });

  const sidebar = (
    <nav
      aria-label="Preferences sections"
      className="misty-scrollbar flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-2 pt-2.5 pb-4"
    >
      <NavList>
        {canGeneral ? (
          <NavRow
            compact
            tone="page"
            current={resolvedRoute.kind === "general"}
            onClick={() => select({ kind: "general" })}
          >
            <SlidersHorizontal aria-hidden="true" />
            <NavRowLabel className="flex-1">General</NavRowLabel>
          </NavRow>
        ) : null}
        <NavRow
          compact
          tone="page"
          current={resolvedRoute.kind === "people"}
          onClick={() => select({ kind: "people" })}
        >
          <Users aria-hidden="true" />
          <NavRowLabel className="flex-1">People</NavRowLabel>
          {rolesState.members ? (
            <Text bare size="meta" tone="muted">
              {rolesState.members.length}
            </Text>
          ) : null}
        </NavRow>
        {canInvite ? (
          <NavRow
            compact
            tone="page"
            current={resolvedRoute.kind === "invitations"}
            onClick={() => select({ kind: "invitations" })}
          >
            <Link2 aria-hidden="true" />
            <NavRowLabel className="flex-1">Invitations</NavRowLabel>
            {invitations.data?.length ? (
              <Text bare size="meta" tone="muted">
                {invitations.data.length}
              </Text>
            ) : null}
          </NavRow>
        ) : null}
        <NavRow
          compact
          tone="page"
          current={resolvedRoute.kind === "team-env"}
          onClick={() => select({ kind: "team-env" })}
        >
          <ShieldCheck aria-hidden="true" />
          <NavRowLabel className="flex-1">Team agents</NavRowLabel>
        </NavRow>
      </NavList>

      {rolesState.canRoles ? (
        <div>
          <SectionHeading
            title="Roles"
            action={{
              label: "New role",
              icon: Plus,
              onSelect: () =>
                drafts.guard(() => {
                  void rolesState.create().then((id) => {
                    if (id) setRoute({ kind: "role", id, initialTab: "customize" });
                  });
                }),
            }}
          />
          {!rolesState.roles ? (
            <PaneLoading label="Loading roles" inline />
          ) : (
            <NavList>
              <div {...roleReorder} className="flex flex-col gap-0.5">
                {rolesState.custom.map((item) => {
                  const canEdit = rolesState.editable(item);
                  return (
                    <div key={item.id} data-reorder-item={canEdit ? item.id : undefined}>
                      <NavRow
                        compact
                        tone="page"
                        current={resolvedRoute.kind === "role" && resolvedRoute.id === item.id}
                        data-reorder-handle={canEdit ? "" : undefined}
                        data-reorder-preview={canEdit ? "" : undefined}
                        onClick={() => select({ kind: "role", id: item.id })}
                      >
                        {canEdit ? (
                          <Text
                            bare
                            tone="muted"
                            className="flex shrink-0 cursor-grab opacity-60 active:cursor-grabbing"
                          >
                            <GripVertical aria-hidden className="size-(--ui-icon-detail)" />
                          </Text>
                        ) : null}
                        <RoleDot color={item.color} />
                        <NavRowLabel className="flex-1">{item.name}</NavRowLabel>
                        <Text bare size="meta" tone="muted">
                          {peopleWithRole(rolesState.members, item.id).length}
                        </Text>
                      </NavRow>
                    </div>
                  );
                })}
              </div>
              {rolesState.everyone ? (
                <NavRow
                  compact
                  tone="page"
                  current={
                    resolvedRoute.kind === "role" && resolvedRoute.id === rolesState.everyone.id
                  }
                  onClick={() => select({ kind: "role", id: rolesState.everyone!.id })}
                >
                  <RoleDot color="" />
                  <NavRowLabel className="flex-1">Everyone</NavRowLabel>
                  <Text bare size="meta" tone="muted">
                    {rolesState.members?.length ?? ""}
                  </Text>
                </NavRow>
              ) : null}
            </NavList>
          )}
        </div>
      ) : null}

      {canChannels && orderedChannels.length ? (
        <div>
          <SectionHeading title="Channels" />
          <NavList>
            {orderedChannels.map((item) => {
              const Glyph = item.kind === "voice" ? spaceIcons.voice : spaceIcons.channel;
              return (
                <NavRow
                  key={item.id}
                  compact
                  tone="page"
                  current={resolvedRoute.kind === "channel" && resolvedRoute.id === item.id}
                  onClick={() => select({ kind: "channel", id: item.id })}
                >
                  <Glyph aria-hidden="true" />
                  <NavRowLabel className="flex-1">{item.title}</NavRowLabel>
                  {isPrivate(item, rolesState.everyone?.id) ? (
                    <Text bare tone="muted">
                      <Lock aria-label="Private" />
                    </Text>
                  ) : null}
                </NavRow>
              );
            })}
          </NavList>
        </div>
      ) : null}
    </nav>
  );

  return (
    <WorkspaceOverlay open={open} onClose={drafts.close} ariaLabel={name} size="compact">
      {drafts.provide(
        <FramedPage
          autoSaveId="space-settings"
          workMinWidth={240}
          header={
            <FramedBar
              start={
                <div ref={setBarStart} className="flex min-w-0 items-center gap-2 empty:hidden" />
              }
            >
              <div ref={setBarActions} className="flex min-w-0 items-center gap-2 empty:hidden" />
              <IconButton label={`Close ${name.toLowerCase()}`} onClick={drafts.close}>
                <X />
              </IconButton>
            </FramedBar>
          }
          start={{
            id: "sections",
            content: sidebar,
            label: "Resize preferences sections",
            width: 248,
            minWidth: 200,
            maxWidth: 320,
            keep: true,
            headerLine: false,
          }}
        >
          <main className="relative flex min-h-0 min-w-0 flex-1 flex-col">
            <div className="misty-scrollbar misty-scrollbar-floating mb-3 min-h-0 min-w-0 flex-1 overflow-y-auto overscroll-contain">
              <div className="w-full px-(--ui-page-inset) pt-4 pb-16">
                {resolvedRoute.kind === "general" ? (
                  <RowGroupStack>
                    <SpaceGeneralSection space={space} />
                    <SpaceSecuritySection space={space} />
                    <SpaceDangerSection space={space} />
                  </RowGroupStack>
                ) : resolvedRoute.kind === "people" ? (
                  <SpacePeoplePage space={space} bar={renderBar} />
                ) : resolvedRoute.kind === "invitations" ? (
                  <SpaceInvitationsPage space={space} bar={renderBar} />
                ) : resolvedRoute.kind === "team-env" ? (
                  <TeamEnvironmentSection space={space} />
                ) : resolvedRoute.kind === "role" ? (
                  activeRole ? (
                    <SpaceRolePage
                      key={activeRole.id}
                      role={activeRole}
                      state={rolesState}
                      initialTab={resolvedRoute.initialTab}
                      onGone={() => setRoute({ kind: "role", id: rolesState.everyone?.id ?? "" })}
                      bar={renderBar}
                    />
                  ) : (
                    <PaneLoading label="Loading roles" />
                  )
                ) : activeChannel ? (
                  <SpaceChannelPage
                    key={activeChannel.id}
                    channel={activeChannel}
                    state={rolesState}
                    editable={canChannels}
                    onSave={saveChannelAccess}
                    bar={renderBar}
                  />
                ) : (
                  <PaneLoading label="Loading channels" />
                )}
              </div>
            </div>
            {drafts.bar}
          </main>
        </FramedPage>,
      )}
      {rolesState.confirmDialog}
    </WorkspaceOverlay>
  );
}
