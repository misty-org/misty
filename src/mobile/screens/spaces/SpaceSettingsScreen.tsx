import { useCallback, useMemo } from "react";
import {
  ChevronRight,
  Hash,
  Link2,
  ShieldCheck,
  SlidersHorizontal,
  Users,
} from "lucide-react";
import {
  LargeTitleHeader,
  NavList,
  NavRow,
  NavRowLabel,
  RowGroupSection,
  RowGroupStack,
  StackPage,
  Text,
  useStack,
  type StackApi,
} from "@misty/ui";
import {
  channelAudience,
  spaceCan,
  spaceNavigationName,
  spacesAPI,
  useSpaceConversations,
  useSpaceResource,
  useSpacesStore,
  type Space,
} from "@/features/spaces";
import { MissingSpace } from "./MissingSpace";
import { SpaceGeneralSettingsPage } from "./SpaceSettingsGeneral";
import {
  SpaceInvitationsSettingsPage,
  SpacePeopleSettingsPage,
} from "./SpaceSettingsPeople";
import { SpaceRolesSettingsPage } from "./SpaceSettingsRoles";
import {
  ChannelAccessPage,
  SpaceChannelsSettingsPage,
} from "./SpaceSettingsChannels";

export type SpaceSettingsSection =
  | "root"
  | "general"
  | "people"
  | "invitations"
  | "roles"
  | "channels"
  | { kind: "channel"; channelId: string };

export function pushSpaceSettingsSection(
  stack: StackApi | null,
  space: Space,
  section: SpaceSettingsSection = "root",
) {
  if (!stack) return;
  if (section === "root") {
    stack.push({
      key: `space-settings:${space.id}`,
      title: `${spaceNavigationName(space)} settings`,
      render: () => <SpaceSettingsScreen spaceId={space.id} />,
    });
    return;
  }
  if (section === "general") {
    stack.push({
      key: `space-settings:${space.id}:general`,
      title: "General & security",
      render: () => <SpaceGeneralSettingsPage space={space} />,
    });
    return;
  }
  if (section === "people") {
    stack.push({
      key: `space-settings:${space.id}:people`,
      title: "People",
      render: () => <SpacePeopleSettingsPage space={space} />,
    });
    return;
  }
  if (section === "invitations") {
    stack.push({
      key: `space-settings:${space.id}:invitations`,
      title: "Invitations",
      render: () => <SpaceInvitationsSettingsPage space={space} />,
    });
    return;
  }
  if (section === "roles") {
    stack.push({
      key: `space-settings:${space.id}:roles`,
      title: "Roles & access",
      render: () => <SpaceRolesSettingsPage space={space} />,
    });
    return;
  }
  if (section === "channels") {
    stack.push({
      key: `space-settings:${space.id}:channels`,
      title: "Channels",
      render: () => <SpaceChannelsSettingsPage space={space} />,
    });
    return;
  }
  stack.push({
    key: `space-settings:${space.id}:channel:${section.channelId}`,
    title: "Channel access",
    render: () => <ChannelAccessPage space={space} channelId={section.channelId} />,
  });
}

export function SpaceSettingsScreen({
  spaceId,
  initialSection = "root",
}: {
  spaceId: string;
  initialSection?: SpaceSettingsSection;
}) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));

  if (!space) {
    return (
      <StackPage>
        <LargeTitleHeader title="Space settings" />
        <MissingSpace inline />
      </StackPage>
    );
  }

  if (initialSection === "general") return <SpaceGeneralSettingsPage space={space} />;
  if (initialSection === "people") return <SpacePeopleSettingsPage space={space} />;
  if (initialSection === "invitations") return <SpaceInvitationsSettingsPage space={space} />;
  if (initialSection === "roles") return <SpaceRolesSettingsPage space={space} />;
  if (initialSection === "channels") return <SpaceChannelsSettingsPage space={space} />;
  if (typeof initialSection === "object" && initialSection.kind === "channel") {
    return <ChannelAccessPage space={space} channelId={initialSection.channelId} />;
  }

  return <SpaceSettingsIndex space={space} />;
}

function SpaceSettingsIndex({ space }: { space: Space }) {
  const stack = useStack();
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const { conversations } = useSpaceConversations(space.id);

  const canGeneral =
    spaceCan(space, "space.rename") ||
    spaceCan(space, "administrator") ||
    space.role === "owner";
  const canInvite = spaceCan(space, "space.invite");
  const canRoles = space.role === "owner" || spaceCan(space, "roles.manage");
  const canChannels = space.role === "owner" || spaceCan(space, "channels.manage");

  const loadInvitations = useCallback(
    () => spacesAPI.pendingInvitations(space.id).then((result) => result.invitations),
    [space.id],
  );
  const invitations = useSpaceResource(
    canInvite ? `/spaces/${encodeURIComponent(space.id)}/invitations` : null,
    loadInvitations,
  );

  const sharedChannelCount = useMemo(
    () => conversations.filter((item) => channelAudience(item) === "space").length,
    [conversations],
  );

  return (
    <StackPage>
      <LargeTitleHeader title={`${spaceNavigationName(space)} settings`} />
      <RowGroupStack className="px-2 pb-8">
        <RowGroupSection title="Preferences">
          <NavList>
            {canGeneral ? (
              <NavRow
                tone="page"
                onClick={() => pushSpaceSettingsSection(stack, space, "general")}
              >
                <SlidersHorizontal aria-hidden="true" />
                <NavRowLabel className="min-w-0 flex-1">General & security</NavRowLabel>
                <ChevronRight aria-hidden="true" />
              </NavRow>
            ) : null}
            <NavRow
              tone="page"
              onClick={() => pushSpaceSettingsSection(stack, space, "people")}
            >
              <Users aria-hidden="true" />
              <NavRowLabel className="min-w-0 flex-1">People & join requests</NavRowLabel>
              {members ? (
                <Text bare size="meta" tone="muted">
                  {members.length}
                </Text>
              ) : null}
              <ChevronRight aria-hidden="true" />
            </NavRow>
            {canInvite ? (
              <NavRow
                tone="page"
                onClick={() => pushSpaceSettingsSection(stack, space, "invitations")}
              >
                <Link2 aria-hidden="true" />
                <NavRowLabel className="min-w-0 flex-1">Invitations</NavRowLabel>
                {invitations.data?.length ? (
                  <Text bare size="meta" tone="muted">
                    {invitations.data.length}
                  </Text>
                ) : null}
                <ChevronRight aria-hidden="true" />
              </NavRow>
            ) : null}
          </NavList>
        </RowGroupSection>

        {canRoles || canChannels ? (
          <RowGroupSection title="Access">
            <NavList>
              {canRoles ? (
                <NavRow
                  tone="page"
                  onClick={() => pushSpaceSettingsSection(stack, space, "roles")}
                >
                  <ShieldCheck aria-hidden="true" />
                  <NavRowLabel className="min-w-0 flex-1">Roles & access</NavRowLabel>
                  <ChevronRight aria-hidden="true" />
                </NavRow>
              ) : null}
              {canChannels ? (
                <NavRow
                  tone="page"
                  onClick={() => pushSpaceSettingsSection(stack, space, "channels")}
                >
                  <Hash aria-hidden="true" />
                  <NavRowLabel className="min-w-0 flex-1">Channels</NavRowLabel>
                  {sharedChannelCount > 0 ? (
                    <Text bare size="meta" tone="muted">
                      {sharedChannelCount}
                    </Text>
                  ) : null}
                  <ChevronRight aria-hidden="true" />
                </NavRow>
              ) : null}
            </NavList>
          </RowGroupSection>
        ) : null}
      </RowGroupStack>
    </StackPage>
  );
}
