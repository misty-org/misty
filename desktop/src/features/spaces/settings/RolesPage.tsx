import { Copy, Eye, Plus, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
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
} from "@misty-ui/desktop";
import { rolePatch, withPermission, type RoleDraft } from "@misty/work/spaces/roleDraft";
import { movedRole, peopleWithRole, roleRights, withRole } from "@misty/work/spaces/spaceRights";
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
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { permissionGroups } from "@misty/work/spaces/rolePermissions";
import { useSpaceRoles, useSpaceRolesStore } from "@/features/spaces/roles/useSpaceRoles";
import { useRolePreviewStore } from "@/features/spaces/roles/rolePreviewStore";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { PersonFace } from "./PersonFace";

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
  const { custom, everyone, canRoles, editable } = roleRights(space, roles, me?.role_ids);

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

  const duplicate = async (role: SpaceRoleDef) => {
    try {
      const made = await spacesAPI.duplicateRole(space.id, role.id);
      await reload();
      notify({ message: `Duplicated "${role.name}".` });
      return made.id;
    } catch {
      notify({ message: "The role couldn't be duplicated.", tone: "error" });
      return null;
    }
  };

  const move = (role: SpaceRoleDef, by: -1 | 1) => {
    const order = movedRole(custom, role.id, by);
    if (!order) return;
    void run(() => spacesAPI.reorderRoles(space.id, order), "The roles weren't reordered.");
  };

  const reorder = (order: string[]) => {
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
    const next = withRole(member?.role_ids, role.id, has);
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
    duplicate,
    move,
    reorder,
    remove,
    setMember,
    confirmDialog,
  };
}

export type SpaceRolesState = ReturnType<typeof useSpaceRolesState>;

type RoleTab = "permissions" | "members" | "customize";

export function SpaceRolePage(props: {
  role: SpaceRoleDef;
  state: SpaceRolesState;
  initialTab?: RoleTab;
  onGone: () => void;
  onDuplicated?: (roleId: string) => void;
  onPreviewRole?: () => void;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const { role, state } = props;
  const editable = state.editable(role);
  const [tab, setTab] = useState<RoleTab>(
    role.is_default ? "permissions" : (props.initialTab ?? "permissions"),
  );
  const [query, setQuery] = useState("");
  const [draft, setDraft] = useState<RoleDraft>({});

  const name = draft.name ?? role.name;
  const color = draft.color ?? role.color;
  const icon = draft.icon ?? role.icon ?? "";
  const hoist = draft.hoist ?? role.hoist;
  const mentionable = draft.mentionable ?? role.mentionable;
  const permissions = draft.permissions ?? role.permissions;

  const patch = rolePatch(role, draft);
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
    const next = withPermission(permissions, permission, on);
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
        actions: (
          <div className="flex items-center gap-1.5">
            <Button
              type="button"
              variant="quiet"
              icon={Eye}
              onClick={() => {
                useRolePreviewStore.getState().startPreview(role.space_id, role.id);
                props.onPreviewRole?.();
              }}
            >
              View as role
            </Button>
            {editable ? (
              <Button
                type="button"
                variant="secondary"
                icon={Copy}
                onClick={() =>
                  void state.duplicate(role).then((id) => {
                    if (id) props.onDuplicated?.(id);
                  })
                }
              >
                Duplicate
              </Button>
            ) : null}
          </div>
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
                <div role="radiogroup" aria-label="Role color" className="grid grid-cols-9 gap-2">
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
              <SettingsRow label="Icon" description="Shown beside this role's name and badges.">
                <div className="flex items-center gap-1.5">
                  <Button
                    type="button"
                    size="sm"
                    variant={!icon ? "secondary" : "quiet"}
                    disabled={!editable}
                    onClick={() => setDraft((current) => ({ ...current, icon: "" }))}
                  >
                    None
                  </Button>
                  {["🛡️", "⭐", "⚡", "🔧", "🎨", "📣", "👑", "🔥", "🧭", "💎"].map((preset) => (
                    <Button
                      key={preset}
                      type="button"
                      size="sm"
                      variant={icon === preset ? "secondary" : "quiet"}
                      disabled={!editable}
                      onClick={() => setDraft((current) => ({ ...current, icon: preset }))}
                    >
                      {preset}
                    </Button>
                  ))}
                  <Input
                    aria-label="Custom role icon"
                    className="w-20"
                    maxLength={8}
                    placeholder="Emoji"
                    value={icon}
                    disabled={!editable}
                    onChange={(event) =>
                      setDraft((current) => ({ ...current, icon: event.target.value }))
                    }
                  />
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
