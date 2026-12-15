import { Plus, X } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  Button,
  ChoiceGroup,
  ColorSwatch,
  CustomColorSwatch,
  IconButton,
  Input,
  PersonRow,
  RowGroupSection,
  RowGroupStack,
  SearchField,
  SearchablePicker,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  notify,
  roleColorPresets,
  useConfirmDelete,
  type ChoiceGroupOption,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  RoleInput,
  Space,
  SpaceMember,
  SpacePermission,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";
import { useSettingsDraftEntry } from "@/features/spaces/components/SettingsDrafts";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { permissionGroups } from "@/features/spaces/roles/role_permissions";
import {
  spaceCan,
  useSpaceRoles,
  useSpaceRolesStore,
} from "@/features/spaces/roles/use_space_roles";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { PersonFace } from "./PersonFace";

export function peopleWithRole(members: SpaceMember[] | undefined, roleId: string) {
  return (members ?? []).filter((member) => member.role_ids?.includes(roleId));
}

export function useSpaceRolesState(space: Space) {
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

  const saveRole = async (role: SpaceRoleDef, input: RoleInput) => {
    useSpaceRolesStore.getState().set(
      space.id,
      (roles ?? []).map((item) => (item.id === role.id ? { ...item, ...input } : item)),
    );
    try {
      await spacesAPI.updateRole(space.id, role.id, input);
    } catch (error) {
      await reload();
      throw error;
    }
    await reload();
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
    saveRole,
    create,
    move,
    remove,
    setMember,
    confirmDialog,
  };
}

export type SpaceRolesState = ReturnType<typeof useSpaceRolesState>;

type RoleTab = "permissions" | "members" | "customize";

function samePermissions(a: readonly SpacePermission[], b: readonly SpacePermission[]) {
  if (a.length !== b.length) return false;
  const set = new Set(a);
  return b.every((item) => set.has(item));
}

export function SpaceRolePage(props: {
  role: SpaceRoleDef;
  state: SpaceRolesState;
  initialTab?: RoleTab;
  onGone: () => void;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const { role, state } = props;
  const editable = state.editable(role);
  const [tab, setTab] = useState<RoleTab>(
    role.is_default ? "permissions" : (props.initialTab ?? "permissions"),
  );
  const [query, setQuery] = useState("");
  const [draft, setDraft] = useState<{
    name?: string;
    color?: string;
    hoist?: boolean;
    mentionable?: boolean;
    permissions?: SpacePermission[];
  }>({});

  const name = draft.name ?? role.name;
  const color = draft.color ?? role.color;
  const hoist = draft.hoist ?? role.hoist;
  const mentionable = draft.mentionable ?? role.mentionable;
  const permissions = draft.permissions ?? role.permissions;

  const trimmedName = name.trim().slice(0, 64);
  const patch: RoleInput = {};
  if (!role.is_default && trimmedName && trimmedName !== role.name) patch.name = trimmedName;
  if (!role.is_default && color !== role.color) patch.color = color;
  if (!role.is_default && hoist !== role.hoist) patch.hoist = hoist;
  if (!role.is_default && mentionable !== role.mentionable) patch.mentionable = mentionable;
  if (!samePermissions(permissions, role.permissions)) patch.permissions = permissions;

  const dirty = Object.keys(patch).length > 0;

  useSettingsDraftEntry(
    `role-${role.id}`,
    dirty
      ? {
          save: async () => {
            await state.saveRole(role, patch);
            setDraft({});
          },
          discard: () => setDraft({}),
        }
      : null,
  );

  const admin = permissions.includes("administrator");
  const togglePermission = (permission: SpacePermission, on: boolean) => {
    const next = on
      ? [...new Set([...permissions, permission])]
      : permissions.filter((item) => item !== permission);
    setDraft((current) => ({ ...current, permissions: next }));
  };

  const having = peopleWithRole(state.members, role.id);
  const needle = query.trim().toLowerCase();
  const groups = permissionGroups
    .map((group) => ({
      ...group,
      permissions: group.permissions.filter(
        (info) => !needle || info.label.toLowerCase().includes(needle),
      ),
    }))
    .filter((group) => group.permissions.length);

  const tabOptions: ChoiceGroupOption<RoleTab>[] = [
    { value: "permissions", label: "Permissions" },
    { value: "members", label: `Members (${having.length})` },
    { value: "customize", label: "Customize" },
  ];

  const activeTab: RoleTab = role.is_default ? "permissions" : tab;

  return (
    <>
      {props.bar?.({
        start: role.is_default ? (
          <SearchField
            aria-label="Search permissions"
            placeholder="Search permissions"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
            containerClassName="w-60"
          />
        ) : (
          <ChoiceGroup
            label="Role sections"
            track="bare"
            value={activeTab}
            options={tabOptions}
            onChange={setTab}
          />
        ),
      })}
      <RowGroupStack>
        {activeTab === "permissions" ? (
          <>
            {!role.is_default ? (
              <SearchField
                aria-label="Search permissions"
                placeholder="Search permissions"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onClear={() => setQuery("")}
                containerClassName="w-64"
              />
            ) : null}
            {groups.map((group) => (
              <SettingsSection key={group.title} title={group.title}>
                {group.permissions.map((info) => {
                  const held = admin && info.permission !== "administrator";
                  return (
                    <SettingsRow key={info.permission} label={info.label} disabled={held}>
                      <Switch
                        aria-label={info.label}
                        checked={held || permissions.includes(info.permission)}
                        disabled={!editable || held}
                        onCheckedChange={(on) => togglePermission(info.permission, on)}
                      />
                    </SettingsRow>
                  );
                })}
              </SettingsSection>
            ))}
          </>
        ) : activeTab === "members" ? (
          <RoleMembers role={role} state={state} editable={editable} />
        ) : (
          <>
            <SettingsSection>
              <SettingsRow label="Name">
                <Input
                  aria-label="Role name"
                  className="w-60"
                  maxLength={64}
                  value={name}
                  disabled={!editable}
                  onChange={(event) =>
                    setDraft((current) => ({ ...current, name: event.target.value }))
                  }
                />
              </SettingsRow>
              <SettingsRow label="Color">
                <div role="radiogroup" aria-label="Role color" className="flex flex-wrap gap-2">
                  <ColorSwatch
                    radio
                    color="transparent"
                    label="No color"
                    selected={!color}
                    disabled={!editable}
                    onClick={() => setDraft((current) => ({ ...current, color: "" }))}
                  />
                  {roleColorPresets.map((preset) => (
                    <ColorSwatch
                      key={preset}
                      radio
                      color={preset}
                      label={preset}
                      selected={color.toLowerCase() === preset}
                      disabled={!editable}
                      onClick={() => setDraft((current) => ({ ...current, color: preset }))}
                    />
                  ))}
                  {editable ? (
                    <CustomColorSwatch
                      label="Any color"
                      selected={
                        Boolean(color) &&
                        !roleColorPresets.some((preset) => preset === color.toLowerCase())
                      }
                      value={color || roleColorPresets[0]}
                      onChange={(next) => setDraft((current) => ({ ...current, color: next }))}
                    />
                  ) : null}
                </div>
              </SettingsRow>
              <SettingsRow label="Listed apart in the member list">
                <Switch
                  aria-label="Listed apart in the member list"
                  checked={hoist}
                  disabled={!editable}
                  onCheckedChange={(next) => setDraft((current) => ({ ...current, hoist: next }))}
                />
              </SettingsRow>
              <SettingsRow label="Anyone can @mention it">
                <Switch
                  aria-label="Anyone can @mention it"
                  checked={mentionable}
                  disabled={!editable}
                  onCheckedChange={(next) =>
                    setDraft((current) => ({ ...current, mentionable: next }))
                  }
                />
              </SettingsRow>
            </SettingsSection>
            {editable ? (
              <SettingsSection title="Danger zone">
                <SettingsRow label="Delete role">
                  <Button variant="danger" onClick={() => state.remove(role, props.onGone)}>
                    Delete
                  </Button>
                </SettingsRow>
              </SettingsSection>
            ) : null}
          </>
        )}
      </RowGroupStack>
    </>
  );
}

function RoleMembers(props: { role: SpaceRoleDef; state: SpaceRolesState; editable: boolean }) {
  const { role, state } = props;
  const having = peopleWithRole(state.members, role.id);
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
                portraitSlot={member.portrait_slot}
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
