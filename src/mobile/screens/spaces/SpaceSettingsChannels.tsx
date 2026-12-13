import { useCallback, useMemo, useState } from "react";
import { ChevronRight, Lock } from "lucide-react";
import {
  EmptyState,
  ErrorState,
  LargeTitleHeader,
  NavList,
  NavRow,
  NavRowLabel,
  PaneLoading,
  PermissionChoice,
  RoleDot,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  StackPage,
  Switch,
  Text,
  notify,
  spaceIcons,
  useStack,
  type PermissionChoiceValue,
} from "@misty/ui";
import {
  channelAudience,
  channelLayout,
  spacesAPI,
  useSpaceConversations,
  useSpaceResource,
  type Space,
  type SpaceConversation,
} from "@/features/spaces";

type RoleItem = Awaited<ReturnType<typeof spacesAPI.roles>>[number];
type PermissionKey = RoleItem["permissions"][number];
type OverwriteItem = NonNullable<SpaceConversation["overwrites"]>[number];

const rolesPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/roles`;

const channelPermissionRows: { permission: PermissionKey; label: string }[] = [
  { permission: "messages.read", label: "View channel" },
  { permission: "messages.write", label: "Send messages" },
  { permission: "threads.create", label: "Start threads" },
  { permission: "attachments.upload", label: "Upload files" },
  { permission: "messages.react", label: "Add reactions" },
  { permission: "messages.manage", label: "Manage messages" },
  { permission: "agents.approve", label: "Approve agent actions" },
];

function overwriteChoice(
  overwrites: readonly OverwriteItem[],
  roleId: string,
  permission: PermissionKey,
): PermissionChoiceValue {
  const entry = overwrites.find((item) => item.role_id === roleId);
  if (entry?.allow.includes(permission)) return "allow";
  if (entry?.deny.includes(permission)) return "deny";
  return "inherit";
}

function applyOverwriteChoice(
  overwrites: readonly OverwriteItem[],
  roleId: string,
  permission: PermissionKey,
  value: PermissionChoiceValue,
): OverwriteItem[] {
  const existing = overwrites.find((item) => item.role_id === roleId);
  const rest = overwrites.filter((item) => item.role_id !== roleId);
  const allow = (existing?.allow ?? []).filter((item) => item !== permission);
  const deny = (existing?.deny ?? []).filter((item) => item !== permission);
  if (value === "allow") allow.push(permission);
  if (value === "deny") deny.push(permission);
  if (!allow.length && !deny.length) return rest;
  return [...rest, { role_id: roleId, allow, deny }];
}

function isChannelPrivate(conversation: SpaceConversation, everyoneId?: string): boolean {
  if (!everyoneId) return false;
  return overwriteChoice(conversation.overwrites ?? [], everyoneId, "messages.read") === "deny";
}

export function SpaceChannelsSettingsPage({ space }: { space: Space }) {
  const stack = useStack();
  const { conversations, categories, error, retry } = useSpaceConversations(space.id);
  const path = rolesPath(space.id);
  const load = useCallback(() => spacesAPI.roles(space.id), [space.id]);
  const roles = useSpaceResource<RoleItem[]>(path, load);
  const everyoneId = roles.data?.find((item) => item.is_default)?.id;

  const orderedChannels = useMemo(() => {
    const shared = conversations.filter((item) => channelAudience(item) === "space");
    const layout = channelLayout(shared, categories);
    return [...layout.loose, ...layout.categories.flatMap((group) => group.channels)];
  }, [conversations, categories]);

  return (
    <StackPage>
      <LargeTitleHeader title="Channels" />
      <div className="px-2 pb-8">
        {error && !orderedChannels.length ? (
          <ErrorState
            inline
            title="Channels couldn’t load"
            line={error}
            action={{ label: "Try again", variant: "secondary", onClick: retry }}
          />
        ) : !orderedChannels.length ? (
          <EmptyState inline title="No shared channels yet" />
        ) : (
          <NavList>
            {orderedChannels.map((channel) => {
              const Glyph = channel.kind === "voice" ? spaceIcons.voice : spaceIcons.channel;
              return (
                <NavRow
                  key={channel.id}
                  tone="page"
                  onClick={() =>
                    stack?.push({
                      key: `space-settings:${space.id}:channel:${channel.id}`,
                      title: channel.title,
                      render: () => <ChannelAccessPage space={space} channelId={channel.id} />,
                    })
                  }
                >
                  <Glyph aria-hidden="true" />
                  <NavRowLabel className="min-w-0 flex-1">{channel.title}</NavRowLabel>
                  {isChannelPrivate(channel, everyoneId) ? (
                    <Text bare tone="muted">
                      <Lock aria-label="Private" />
                    </Text>
                  ) : null}
                  <ChevronRight aria-hidden="true" />
                </NavRow>
              );
            })}
          </NavList>
        )}
      </div>
    </StackPage>
  );
}

export function ChannelAccessPage({ space, channelId }: { space: Space; channelId: string }) {
  const { conversations, upsert, reload } = useSpaceConversations(space.id);
  const channel = conversations.find((item) => item.id === channelId);
  const path = rolesPath(space.id);
  const load = useCallback(() => spacesAPI.roles(space.id), [space.id]);
  const roles = useSpaceResource<RoleItem[]>(path, load);
  const [saving, setSaving] = useState(false);

  const everyone = roles.data?.find((item) => item.is_default);
  const customRoles = (roles.data ?? []).filter((item) => !item.is_default);
  const [selectedRoleId, setSelectedRoleId] = useState<string>("");
  const activeRoleId = selectedRoleId || everyone?.id || "";

  if (!channel) {
    return (
      <StackPage>
        <LargeTitleHeader title="Channel access" />
        <EmptyState inline title="Channel isn’t available" />
      </StackPage>
    );
  }

  const overwrites = channel.overwrites ?? [];

  const saveOverwrites = async (next: OverwriteItem[]) => {
    if (saving) return;
    setSaving(true);
    upsert({ ...channel, overwrites: next });
    try {
      const updated = await spacesAPI.setChannelOverwrites(space.id, channel.id, next);
      upsert(updated);
    } catch (cause) {
      await reload().catch(() => undefined);
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t save channel access.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <StackPage>
      <LargeTitleHeader title={`${channel.title} access`} />
      {!roles.data ? (
        <PaneLoading label="Loading roles" inline />
      ) : (
        <RowGroupStack className="px-2 pb-8">
          {everyone ? (
            <SettingsSection title="Visibility">
              <SettingsRow
                label="Private channel"
                description="Only selected roles and members can see this channel"
              >
                <Switch
                  aria-label="Private channel"
                  checked={isChannelPrivate(channel, everyone.id)}
                  disabled={saving}
                  onCheckedChange={(checked) =>
                    void saveOverwrites(
                      applyOverwriteChoice(
                        overwrites,
                        everyone.id,
                        "messages.read",
                        checked ? "deny" : "inherit",
                      ),
                    )
                  }
                />
              </SettingsRow>
            </SettingsSection>
          ) : null}

          <SettingsSection title="Role overrides">
            <NavList>
              {everyone ? (
                <NavRow
                  tone="page"
                  current={activeRoleId === everyone.id}
                  onClick={() => setSelectedRoleId(everyone.id)}
                >
                  <RoleDot color="" />
                  <NavRowLabel className="min-w-0 flex-1">Everyone</NavRowLabel>
                </NavRow>
              ) : null}
              {customRoles.map((role) => (
                <NavRow
                  key={role.id}
                  tone="page"
                  current={activeRoleId === role.id}
                  onClick={() => setSelectedRoleId(role.id)}
                >
                  <RoleDot color={role.color} />
                  <NavRowLabel className="min-w-0 flex-1">{role.name}</NavRowLabel>
                </NavRow>
              ))}
            </NavList>
          </SettingsSection>

          {activeRoleId ? (
            <SettingsSection title="Permissions">
              {channelPermissionRows.map((row) => (
                <SettingsRow key={row.permission} label={row.label}>
                  <PermissionChoice
                    label={row.label}
                    value={overwriteChoice(overwrites, activeRoleId, row.permission)}
                    disabled={saving}
                    onChange={(value) =>
                      void saveOverwrites(
                        applyOverwriteChoice(overwrites, activeRoleId, row.permission, value),
                      )
                    }
                  />
                </SettingsRow>
              ))}
            </SettingsSection>
          ) : null}
        </RowGroupStack>
      )}
    </StackPage>
  );
}
