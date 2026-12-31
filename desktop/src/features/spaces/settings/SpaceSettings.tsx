import {
  Ban,
  BarChart3,
  Flag,
  Link2,
  Lock,
  ScrollText,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Smile,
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
  Portal,
  SectionHeading,
  Text,
  WorkspaceOverlay,
  reorderIds,
  usePointerReorder,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  ChannelOverwrite,
  Space,
  SpaceConversation,
} from "@/features/spaces/api/dto/entities";
import { channelLayout } from "@misty/work/spaces/channelLayout";
import { channelAudience } from "@misty/work/spaces/channelAudience";
import { useSpaceConversations } from "@/features/spaces/chat/sidebar/useSpaceConversations";
import { useSettingsDraftsHost } from "@/features/spaces/components/SettingsDrafts";
import { spaceCan } from "@/features/spaces/roles/useSpaceRoles";
import { spaceNavigationName } from "@misty/work/spaces/spaceLifecycle";
import { useSpaceRolesState } from "./RolesPage";
import { SpaceSettingsContent } from "./SpaceSettingsContent";
import { SpaceSettingsRolesAndChannelsNav } from "./SpaceSettingsRolesAndChannelsNav";
import { useRolesView } from "./rolesViewStore";
import { useSpaceInvitations } from "./spacePeople";
import {
  canDeleteSpace,
  canEditSpace,
  canManageSecurity,
  spaceSettingsPages,
  type SpaceSettingsPage,
} from "@misty/work/spaces/spaceSettingsPages";

type Route =
  | { kind: "general" }
  | { kind: "people" }
  | { kind: "invitations" }
  | { kind: "onboarding" }
  | { kind: "expression" }
  | { kind: "insights" }
  | { kind: "team-env" }
  | { kind: "privacy" }
  | { kind: "reports" }
  | { kind: "bans" }
  | { kind: "automod" }
  | { kind: "audit-log" }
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
  const canOnboarding =
    space.role === "owner" ||
    spaceCan(space, "administrator") ||
    spaceCan(space, "space.rename") ||
    spaceCan(space, "roles.manage") ||
    spaceCan(space, "channels.manage");
  const canReports =
    space.role === "owner" ||
    spaceCan(space, "administrator") ||
    spaceCan(space, "members.remove") ||
    spaceCan(space, "messages.manage");
  const canBans =
    space.role === "owner" || spaceCan(space, "administrator") || spaceCan(space, "members.ban");
  const canAutoMod =
    space.role === "owner" ||
    spaceCan(space, "administrator") ||
    spaceCan(space, "messages.manage");
  const canAuditLog =
    space.role === "owner" || spaceCan(space, "administrator") || spaceCan(space, "audit_log.view");
  const canExpression =
    space.role === "owner" || spaceCan(space, "administrator") || spaceCan(space, "emoji.manage");
  const canInsights =
    space.role === "owner" || spaceCan(space, "administrator") || spaceCan(space, "analytics.view");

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
    if (target === "moderation" && canReports) return { kind: "reports" };
    if (target === "moderation" && canBans) return { kind: "bans" };
    if (target === "moderation" && canAutoMod) return { kind: "automod" };
    if (target === "moderation" && canAuditLog) return { kind: "audit-log" };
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
        {canOnboarding ? (
          <NavRow
            compact
            tone="page"
            current={resolvedRoute.kind === "onboarding"}
            onClick={() => select({ kind: "onboarding" })}
          >
            <Smile aria-hidden="true" />
            <NavRowLabel className="flex-1">Onboarding</NavRowLabel>
          </NavRow>
        ) : null}
        {canExpression ? (
          <NavRow
            compact
            tone="page"
            current={resolvedRoute.kind === "expression"}
            onClick={() => select({ kind: "expression" })}
          >
            <Smile aria-hidden="true" />
            <NavRowLabel className="flex-1">Emoji and stickers</NavRowLabel>
          </NavRow>
        ) : null}
        {canInsights ? (
          <NavRow
            compact
            tone="page"
            current={resolvedRoute.kind === "insights"}
            onClick={() => select({ kind: "insights" })}
          >
            <BarChart3 aria-hidden="true" />
            <NavRowLabel className="flex-1">Insights</NavRowLabel>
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
        <NavRow
          compact
          tone="page"
          current={resolvedRoute.kind === "privacy"}
          onClick={() => select({ kind: "privacy" })}
        >
          <Lock aria-hidden="true" />
          <NavRowLabel className="flex-1">My privacy</NavRowLabel>
        </NavRow>
      </NavList>

      {canReports || canBans || canAutoMod || canAuditLog ? (
        <div>
          <SectionHeading title="Moderation" />
          <NavList>
            {canReports ? (
              <NavRow
                compact
                tone="page"
                current={resolvedRoute.kind === "reports"}
                onClick={() => select({ kind: "reports" })}
              >
                <Flag aria-hidden="true" />
                <NavRowLabel className="flex-1">Reports</NavRowLabel>
              </NavRow>
            ) : null}
            {canBans ? (
              <NavRow
                compact
                tone="page"
                current={resolvedRoute.kind === "bans"}
                onClick={() => select({ kind: "bans" })}
              >
                <Ban aria-hidden="true" />
                <NavRowLabel className="flex-1">Bans</NavRowLabel>
              </NavRow>
            ) : null}
            {canAutoMod ? (
              <NavRow
                compact
                tone="page"
                current={resolvedRoute.kind === "automod"}
                onClick={() => select({ kind: "automod" })}
              >
                <ShieldAlert aria-hidden="true" />
                <NavRowLabel className="flex-1">Auto rules</NavRowLabel>
              </NavRow>
            ) : null}
            {canAuditLog ? (
              <NavRow
                compact
                tone="page"
                current={resolvedRoute.kind === "audit-log"}
                onClick={() => select({ kind: "audit-log" })}
              >
                <ScrollText aria-hidden="true" />
                <NavRowLabel className="flex-1">Audit log</NavRowLabel>
              </NavRow>
            ) : null}
          </NavList>
        </div>
      ) : null}

      <SpaceSettingsRolesAndChannelsNav
        rolesState={rolesState}
        canChannels={canChannels}
        orderedChannels={orderedChannels}
        resolvedKind={resolvedRoute.kind}
        resolvedId={
          resolvedRoute.kind === "role" || resolvedRoute.kind === "channel"
            ? resolvedRoute.id
            : undefined
        }
        roleReorder={roleReorder}
        onCreateRole={() =>
          drafts.guard(() => {
            void rolesState.create().then((id) => {
              if (id) setRoute({ kind: "role", id, initialTab: "customize" });
            });
          })
        }
        onSelectRole={(id) => select({ kind: "role", id })}
        onSelectChannel={(id) => select({ kind: "channel", id })}
      />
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
                <SpaceSettingsContent
                  space={space}
                  route={resolvedRoute}
                  channels={channels}
                  rolesState={rolesState}
                  activeRole={activeRole}
                  activeChannel={activeChannel}
                  canChannels={canChannels}
                  saveChannelAccess={saveChannelAccess}
                  setRoute={setRoute}
                  close={close}
                  renderBar={renderBar}
                />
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
