import { ArrowDown, ArrowUp, MoreHorizontal, Plus, ShieldCheck, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  Button,
  ColorSwatch,
  CustomColorSwatch,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  FramedPage,
  IconButton,
  Input,
  ListRow,
  MenuItem,
  MenuTrigger,
  NavList,
  NavRow,
  NavRowLabel,
  PaneLoading,
  PermissionChoice,
  PersonRow,
  RoleDot,
  RowGroupSection,
  RowGroupStack,
  SearchField,
  SearchablePicker,
  SectionHeading,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  notify,
  roleColorPresets,
  spaceIcons,
  useConfirmDelete,
  type PermissionChoiceValue,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  ChannelOverwrite,
  RoleInput,
  Space,
  SpaceConversation,
  SpaceMember,
  SpacePermission,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { channelLayout } from "@/features/spaces/chat/sidebar/channel_layout";
import { useSpaceConversations } from "@/features/spaces/chat/sidebar/use_space_conversations";
import {
  channelPermissionGroups,
  permissionGroups,
} from "@/features/spaces/roles/role_permissions";
import {
  choiceOf,
  isPrivate,
  memberHas,
  whoKey,
  whoOf,
  withChoice,
  withoutEntry,
  withPrivate,
  type Who,
} from "@/features/spaces/roles/channel_access";
import {
  spaceCan,
  useSpaceRoles,
  useSpaceRolesStore,
} from "@/features/spaces/roles/use_space_roles";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { PersonFace } from "./PersonFace";
import type { RolesPick } from "./roles_view_store";

function peopleWith(members: SpaceMember[] | undefined, roleId: string) {
  return (members ?? []).filter((member) => member.role_ids?.includes(roleId));
}

function peopleCount(count: number) {
  if (count === 0) return "Nobody yet";
  return count === 1 ? "1 person" : `${count} people`;
}

function namesLine(names: string[]) {
  if (names.length <= 3) return names.join(", ").replace(/, ([^,]*)$/, " and $1");
  return `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
}

function useRoles(space: Space) {
  const roles = useSpaceRoles(space.id);
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const { user } = useAuth();
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  useEffect(() => {
    if (!members)
      void useSpacesStore
        .getState()
        .loadMembers(space.id)
        .catch(() => undefined);
  }, [members, space.id]);

  const me = members?.find((member) => member.user_id === user?.id);
  const above = space.role === "owner" || spaceCan(space, "administrator");
  const canRoles = spaceCan(space, "roles.manage");
  const myTop = useMemo(
    () =>
      Math.max(
        0,
        ...(roles ?? [])
          .filter((role) => me?.role_ids?.includes(role.id))
          .map((role) => role.position),
      ),
    [me, roles],
  );
  const editable = (role: SpaceRoleDef) =>
    canRoles && (above || role.position < myTop || (role.is_default && myTop > 0));
  const custom = (roles ?? []).filter((role) => !role.is_default);
  const everyone = (roles ?? []).find((role) => role.is_default);

  const reload = () =>
    useSpaceRolesStore
      .getState()
      .load(space.id)
      .catch(() => undefined);
  const run = async (work: () => Promise<unknown>, failed: string) => {
    try {
      await work();
    } catch {
      notify({ message: failed, tone: "error" });
    } finally {
      await reload();
    }
  };
  const update = (role: SpaceRoleDef, input: RoleInput) => {
    useSpaceRolesStore.getState().set(
      space.id,
      (roles ?? []).map((item) => (item.id === role.id ? { ...item, ...input } : item)),
    );
    void run(() => spacesAPI.updateRole(space.id, role.id, input), "The role wasn't saved.");
  };
  const create = async () => {
    try {
      const made = await spacesAPI.createRole(space.id, { name: "New role", permissions: [] });
      await reload();
      return made.id;
    } catch {
      notify({ message: "The role wasn't made. Try again.", tone: "error" });
      return null;
    }
  };
  const move = (role: SpaceRoleDef, by: -1 | 1) => {
    const order = custom.map((item) => item.id);
    const from = order.indexOf(role.id);
    const to = from + by;
    if (to < 0 || to >= order.length) return;
    [order[from], order[to]] = [order[to]!, order[from]!];
    void run(() => spacesAPI.reorderRoles(space.id, order), "The roles weren't reordered.");
  };
  const remove = (role: SpaceRoleDef, onGone: () => void) =>
    void confirm({
      title: `Delete ${role.name}?`,
      what: "Everyone who has it loses it.",
      onConfirm: async () => {
        await spacesAPI.deleteRole(space.id, role.id);
        onGone();
        await reload();
      },
    });
  const setMember = (role: SpaceRoleDef, userId: string, has: boolean) => {
    const member = members?.find((item) => item.user_id === userId);
    const current = member?.role_ids ?? [];
    const next = has ? [...new Set([...current, role.id])] : current.filter((id) => id !== role.id);
    void run(async () => {
      await spacesAPI.setMemberRoles(space.id, userId, next);
      await useSpacesStore.getState().loadMembers(space.id);
    }, "That person's roles weren't changed.");
  };

  return {
    roles,
    members,
    custom,
    everyone,
    user,
    canRoles,
    editable,
    update,
    create,
    move,
    remove,
    setMember,
    confirmDialog,
  };
}

export function SpaceRolesSection({
  space,
  onOpen,
}: {
  space: Space;
  onOpen: (pick: RolesPick) => void;
}) {
  const { roles, members, custom, everyone, canRoles, create } = useRoles(space);
  const { conversations } = useSpaceConversations(space.id);
  const firstChannel = conversations.find((item) => item.kind !== "agent");
  return (
    <SettingsSection
      title="Roles"
      data-space-settings="roles"
      action={
        canRoles
          ? {
              label: "New role",
              icon: Plus,
              onSelect: () =>
                void create().then((id) => (id ? onOpen({ kind: "role", id }) : undefined)),
            }
          : undefined
      }
    >
      {!roles ? (
        <PaneLoading label="Loading roles" inline />
      ) : (
        <>
          {custom.map((role) => (
            <ListRow
              key={role.id}
              label={role.name}
              leading={<RoleDot color={role.color} />}
              trailing={
                <Text bare size="meta" tone="muted">
                  {peopleCount(peopleWith(members, role.id).length)}
                </Text>
              }
              onOpen={() => onOpen({ kind: "role", id: role.id })}
            />
          ))}
          {everyone ? (
            <ListRow
              label="Everyone"
              description="What anyone in the Space may do"
              onOpen={() => onOpen({ kind: "role", id: everyone.id })}
            />
          ) : null}
          {firstChannel ? (
            <ListRow
              label="Channel access"
              description="Who can see and do what in each channel"
              onOpen={() => onOpen({ kind: "channel", id: firstChannel.id })}
            />
          ) : null}
        </>
      )}
    </SettingsSection>
  );
}

export function SpaceRolesView({
  space,
  pick,
  onPick,
}: {
  space: Space;
  pick: RolesPick;
  onPick: (pick: RolesPick) => void;
}) {
  const state = useRoles(space);
  const { conversations, categories, upsert, reload } = useSpaceConversations(space.id);
  const channels = conversations.filter((item) => item.kind !== "agent");
  const layout = channelLayout(channels, categories);
  const role = pick.kind === "role" ? state.roles?.find((item) => item.id === pick.id) : undefined;
  const channel =
    pick.kind === "channel" ? channels.find((item) => item.id === pick.id) : undefined;
  const canChannels = space.role === "owner" || spaceCan(space, "channels.manage");

  const saveAccess = (conversation: SpaceConversation, next: ChannelOverwrite[]) => {
    upsert({ ...conversation, overwrites: next });
    void spacesAPI
      .setChannelOverwrites(space.id, conversation.id, next)
      .then(upsert)
      .catch(() => {
        notify({ message: "The channel's access wasn't saved.", tone: "error" });
        void reload();
      });
  };

  const column = (
    <nav
      aria-label="Roles and channels"
      className="misty-scrollbar h-full overflow-y-auto px-2 pb-4"
    >
      <SectionHeading title="Roles" count={state.roles?.length} />
      {!state.roles ? (
        <PaneLoading label="Loading roles" inline />
      ) : (
        <NavList>
          {[...state.custom, ...(state.everyone ? [state.everyone] : [])].map((item) => (
            <NavRow
              key={item.id}
              tone="page"
              current={pick.kind === "role" && pick.id === item.id}
              onClick={() => onPick({ kind: "role", id: item.id })}
            >
              <RoleDot color={item.is_default ? "" : item.color} />
              <NavRowLabel className="flex-1">
                {item.is_default ? "Everyone" : item.name}
              </NavRowLabel>
              <Text bare size="meta" tone="muted">
                {item.is_default
                  ? (state.members?.length ?? "")
                  : peopleWith(state.members, item.id).length}
              </Text>
            </NavRow>
          ))}
        </NavList>
      )}
      <SectionHeading title="Channels" />
      <NavList>
        {[
          ...layout.loose.map((item) => ({ heading: null as string | null, item })),
          ...layout.categories.flatMap((group) =>
            group.channels.map((item, index) => ({
              heading: index === 0 ? group.category.name : null,
              item,
            })),
          ),
        ].flatMap(({ heading, item }) => {
          const Glyph = item.kind === "voice" ? spaceIcons.voice : spaceIcons.channel;
          const row = (
            <NavRow
              key={item.id}
              tone="page"
              current={pick.kind === "channel" && pick.id === item.id}
              onClick={() => onPick({ kind: "channel", id: item.id })}
            >
              <Glyph />
              <NavRowLabel className="flex-1">{item.title}</NavRowLabel>
              {isPrivate(item, state.everyone?.id) ? (
                <Text bare tone="muted">
                  <ShieldCheck aria-label="Private" />
                </Text>
              ) : null}
            </NavRow>
          );
          return heading
            ? [<SectionHeading key={`h-${item.id}`} as="h3" title={heading} />, row]
            : [row];
        })}
      </NavList>
    </nav>
  );

  return (
    <>
      <FramedPage
        autoSaveId="space-roles"
        start={{
          id: "roles",
          label: "Resize the roles and channels",
          width: 270,
          minWidth: 216,
          maxWidth: 405,
          keep: true,
          header: (
            <FramedBar start={<Text weight="semibold">Roles and access</Text>}>
              {state.canRoles ? (
                <Button
                  variant="primary"
                  onClick={() =>
                    void state
                      .create()
                      .then((id) => (id ? onPick({ kind: "role", id }) : undefined))
                  }
                >
                  New role
                </Button>
              ) : null}
            </FramedBar>
          ),
          content: column,
        }}
        workMinWidth={405}
      >
        {role ? (
          <RoleEditor
            key={role.id}
            role={role}
            state={state}
            channels={channels}
            canChannels={canChannels}
            onAccess={saveAccess}
            onGone={() => onPick({ kind: "role", id: state.everyone?.id ?? "" })}
          />
        ) : channel ? (
          <ChannelEditor
            key={channel.id}
            channel={channel}
            state={state}
            editable={canChannels}
            onAccess={saveAccess}
          />
        ) : (
          <PaneLoading label="Loading roles" />
        )}
      </FramedPage>
      {state.confirmDialog}
    </>
  );
}

type RolesState = ReturnType<typeof useRoles>;

function WorkScroll({ bar, children }: { bar: ReactNode; children: ReactNode }) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      {bar}
      <div className="misty-scrollbar min-h-0 flex-1 overflow-y-auto px-6 pt-4 pb-6">
        <RowGroupStack>{children}</RowGroupStack>
      </div>
    </div>
  );
}

function RoleEditor(props: {
  role: SpaceRoleDef;
  state: RolesState;
  channels: SpaceConversation[];
  canChannels: boolean;
  onAccess: (conversation: SpaceConversation, next: ChannelOverwrite[]) => void;
  onGone: () => void;
}) {
  const { role, state } = props;
  const editable = state.editable(role);
  const [query, setQuery] = useState("");
  const admin = role.permissions.includes("administrator");
  const index = state.custom.findIndex((item) => item.id === role.id);
  const toggle = (permission: SpacePermission, on: boolean) =>
    state.update(role, {
      permissions: on
        ? [...new Set([...role.permissions, permission])]
        : role.permissions.filter((item) => item !== permission),
    });
  const needle = query.trim().toLowerCase();
  const groups = permissionGroups
    .map((group) => ({
      ...group,
      permissions: group.permissions.filter(
        (info) => !needle || info.label.toLowerCase().includes(needle),
      ),
    }))
    .filter((group) => group.permissions.length);

  const bar = (
    <FramedBar
      start={
        <SearchField
          aria-label="Search permissions"
          placeholder="Search permissions"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
          containerClassName="w-64"
        />
      }
    >
      {!role.is_default && editable ? (
        <DropdownMenu>
          <MenuTrigger iconOnly icon={MoreHorizontal} label={`More for ${role.name}`} />
          <DropdownMenuContent align="end">
            {index > 0 ? (
              <MenuItem icon={ArrowUp} label="Move up" onSelect={() => state.move(role, -1)} />
            ) : null}
            {index < state.custom.length - 1 ? (
              <MenuItem icon={ArrowDown} label="Move down" onSelect={() => state.move(role, 1)} />
            ) : null}
            <MenuItem
              icon={Trash2}
              label="Delete role"
              danger
              onSelect={() => state.remove(role, props.onGone)}
            />
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </FramedBar>
  );

  return (
    <WorkScroll bar={bar}>
      {!needle && !role.is_default ? (
        <>
          <SettingsSection title="Display">
            <RoleName
              role={role}
              editable={editable}
              onChange={(input) => state.update(role, input)}
            />
            <SettingsRow label="Color">
              <div role="radiogroup" aria-label="Role color" className="flex flex-wrap gap-2">
                <ColorSwatch
                  radio
                  color="transparent"
                  label="No color"
                  selected={!role.color}
                  disabled={!editable}
                  onClick={() => state.update(role, { color: "" })}
                />
                {roleColorPresets.map((color) => (
                  <ColorSwatch
                    key={color}
                    radio
                    color={color}
                    label={color}
                    selected={role.color.toLowerCase() === color}
                    disabled={!editable}
                    onClick={() => state.update(role, { color })}
                  />
                ))}
                {editable ? (
                  <CustomColorSwatch
                    label="Any color"
                    selected={
                      Boolean(role.color) &&
                      !roleColorPresets.some((color) => color === role.color.toLowerCase())
                    }
                    value={role.color || roleColorPresets[0]}
                    onChange={(color) => state.update(role, { color })}
                  />
                ) : null}
              </div>
            </SettingsRow>
            <SettingsRow label="Listed apart in the member list">
              <Switch
                aria-label="Listed apart in the member list"
                checked={role.hoist}
                disabled={!editable}
                onCheckedChange={(hoist) => state.update(role, { hoist })}
              />
            </SettingsRow>
            <SettingsRow label="Anyone can @mention it">
              <Switch
                aria-label="Anyone can @mention it"
                checked={role.mentionable}
                disabled={!editable}
                onCheckedChange={(mentionable) => state.update(role, { mentionable })}
              />
            </SettingsRow>
          </SettingsSection>
          <RoleMembers role={role} state={state} editable={editable} />
        </>
      ) : null}
      {groups.map((group) => (
        <SettingsSection key={group.title} title={group.title}>
          {group.permissions.map((info) => {
            const held = admin && info.permission !== "administrator";
            return (
              <SettingsRow
                key={info.permission}
                label={info.label}
                description={info.line}
                disabled={held}
              >
                <Switch
                  aria-label={info.label}
                  checked={held || role.permissions.includes(info.permission)}
                  disabled={!editable || held}
                  onCheckedChange={(on) => toggle(info.permission, on)}
                />
              </SettingsRow>
            );
          })}
        </SettingsSection>
      ))}
      {!needle && props.channels.length ? (
        <SettingsSection title="Channels">
          {props.channels.map((conversation) => (
            <SettingsRow
              key={conversation.id}
              label={conversation.title}
              description={conversation.kind === "voice" ? "Voice channel" : undefined}
            >
              <PermissionChoice
                label={`${role.is_default ? "Everyone" : role.name} sees ${conversation.title}`}
                value={choiceOf(
                  conversation.overwrites,
                  { kind: "role", id: role.id },
                  "messages.read",
                )}
                disabled={!props.canChannels}
                onChange={(value) =>
                  props.onAccess(
                    conversation,
                    withChoice(
                      conversation.overwrites,
                      { kind: "role", id: role.id },
                      "messages.read",
                      value,
                    ),
                  )
                }
              />
            </SettingsRow>
          ))}
        </SettingsSection>
      ) : null}
    </WorkScroll>
  );
}

function RoleName(props: {
  role: SpaceRoleDef;
  editable: boolean;
  onChange: (input: RoleInput) => void;
}) {
  const [name, setName] = useState(props.role.name);
  useEffect(() => setName(props.role.name), [props.role.name]);
  const save = () => {
    const next = name.trim().slice(0, 64);
    if (next && next !== props.role.name) props.onChange({ name: next });
    else setName(props.role.name);
  };
  return (
    <SettingsRow label="Name">
      <Input
        aria-label="Role name"
        className="w-64"
        maxLength={64}
        value={name}
        disabled={!props.editable}
        onChange={(event) => setName(event.target.value)}
        onBlur={save}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.currentTarget.blur();
        }}
      />
    </SettingsRow>
  );
}

function RoleMembers(props: { role: SpaceRoleDef; state: RolesState; editable: boolean }) {
  const { role, state } = props;
  const having = peopleWith(state.members, role.id);
  const others = (state.members ?? []).filter(
    (member) => member.role !== "owner" && !member.role_ids?.includes(role.id),
  );
  const otherRoles = (member: SpaceMember) =>
    state.custom
      .filter((item) => item.id !== role.id && member.role_ids?.includes(item.id))
      .map((item) => item.name);
  return (
    <RowGroupSection title="Members" count={having.length}>
      {props.editable && others.length ? (
        <div className="flex px-1 py-1">
          <SearchablePicker
            label="Add people"
            icon={Plus}
            variant="secondary"
            placeholder="Add people"
            options={others.map((member) => ({ value: member.user_id, label: member.name }))}
            value={null}
            searchLabel="Search people"
            emptyLabel="No one matches"
            onPick={(userId) => state.setMember(role, userId, true)}
          />
        </div>
      ) : null}
      {having.length ? (
        having.map((member) => (
          <PersonRow
            key={member.user_id}
            face={
              <PersonFace
                id={member.user_id}
                name={member.name}
                pictureVersion={member.avatar_version}
                outline={avatarOutline(member.avatar_decoration)}
              />
            }
            name={member.name}
            line={otherRoles(member).join(", ") || undefined}
            tools={
              props.editable ? (
                <IconButton
                  label={`Take ${role.name} from ${member.name}`}
                  onClick={() => state.setMember(role, member.user_id, false)}
                >
                  <X />
                </IconButton>
              ) : undefined
            }
          />
        ))
      ) : (
        <Text as="p" size="meta" tone="muted" className="px-3 py-2.5">
          Nobody has it yet
        </Text>
      )}
    </RowGroupSection>
  );
}

function ChannelEditor(props: {
  channel: SpaceConversation;
  state: RolesState;
  editable: boolean;
  onAccess: (conversation: SpaceConversation, next: ChannelOverwrite[]) => void;
}) {
  const { channel, state } = props;
  const everyoneId = state.everyone?.id;
  const [added, setAdded] = useState<Who[]>([]);
  const members = state.members ?? [];
  const roles = state.roles ?? [];
  const privateNow = isPrivate(channel, everyoneId);
  const seers = members
    .filter((member) => memberHas(member, roles, channel, "messages.read"))
    .map((member) => member.name);
  const groups = channelPermissionGroups(channel.kind === "voice" ? "voice" : "text");

  const entries: Who[] = [];
  const seen = new Set<string>();
  const push = (who: Who | null) => {
    if (!who || seen.has(whoKey(who))) return;
    seen.add(whoKey(who));
    entries.push(who);
  };
  if (everyoneId) push({ kind: "role", id: everyoneId });
  for (const role of state.custom) {
    if ((channel.overwrites ?? []).some((item) => item.role_id === role.id))
      push({ kind: "role", id: role.id });
  }
  for (const overwrite of channel.overwrites ?? []) if (overwrite.user_id) push(whoOf(overwrite));
  for (const who of added) push(who);

  const nameOf = (who: Who) =>
    who.kind === "role"
      ? who.id === everyoneId
        ? "Everyone"
        : (roles.find((role) => role.id === who.id)?.name ?? "Role")
      : (members.find((member) => member.user_id === who.id)?.name ?? "Someone");

  const options = [
    ...state.custom
      .filter((role) => !seen.has(whoKey({ kind: "role", id: role.id })))
      .map((role) => ({ value: `role:${role.id}`, label: role.name })),
    ...members
      .filter(
        (member) =>
          member.role !== "owner" && !seen.has(whoKey({ kind: "person", id: member.user_id })),
      )
      .map((member) => ({ value: `person:${member.user_id}`, label: member.name })),
  ];

  const set = (who: Who, permission: SpacePermission, value: PermissionChoiceValue) =>
    props.onAccess(channel, withChoice(channel.overwrites, who, permission, value));

  const bar = (
    <FramedBar start={<Text weight="medium">{channel.title}</Text>}>
      {props.editable && options.length ? (
        <SearchablePicker
          label="Add a role or person"
          icon={Plus}
          variant="secondary"
          placeholder="Add a role or person"
          options={options}
          value={null}
          searchLabel="Search roles and people"
          emptyLabel="No one matches"
          align="end"
          onPick={(value) => {
            const [kind, id] = value.split(":") as ["role" | "person", string];
            setAdded((current) => [...current, { kind, id }]);
          }}
        />
      ) : null}
    </FramedBar>
  );

  return (
    <WorkScroll bar={bar}>
      {everyoneId ? (
        <SettingsSection>
          <SettingsRow
            label="Private"
            description={privateNow ? `Seen by ${namesLine(seers) || "nobody"}` : undefined}
          >
            <Switch
              aria-label="Private"
              checked={privateNow}
              disabled={!props.editable}
              onCheckedChange={(on) =>
                props.onAccess(
                  channel,
                  withPrivate(channel.overwrites, everyoneId, on, state.user?.id),
                )
              }
            />
          </SettingsRow>
        </SettingsSection>
      ) : null}
      {entries.map((who) => (
        <SettingsSection
          key={whoKey(who)}
          title={nameOf(who)}
          action={
            props.editable && !(who.kind === "role" && who.id === everyoneId)
              ? {
                  label: `Remove ${nameOf(who)}`,
                  icon: X,
                  onSelect: () => {
                    setAdded((current) => current.filter((item) => whoKey(item) !== whoKey(who)));
                    props.onAccess(channel, withoutEntry(channel.overwrites, who));
                  },
                }
              : undefined
          }
        >
          {groups.flatMap((group) =>
            group.permissions.map((info) => (
              <SettingsRow key={info.permission} label={info.label}>
                <PermissionChoice
                  label={`${info.label} for ${nameOf(who)}`}
                  value={choiceOf(channel.overwrites, who, info.permission)}
                  disabled={!props.editable}
                  onChange={(value) => set(who, info.permission, value)}
                />
              </SettingsRow>
            )),
          )}
        </SettingsSection>
      ))}
    </WorkScroll>
  );
}
