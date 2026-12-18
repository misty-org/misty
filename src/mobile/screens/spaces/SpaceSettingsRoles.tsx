import { useCallback, useState } from "react";
import { ChevronRight, Plus, Trash2 } from "lucide-react";
import {
  Button,
  ErrorState,
  Field,
  IconButton,
  Input,
  LargeTitleHeader,
  NavList,
  NavRow,
  NavRowLabel,
  PaneLoading,
  RoleDot,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  StackPage,
  Switch,
  Text,
  notify,
  useConfirmDelete,
  useStack,
} from "@misty/ui";
import {
  refreshSpaceResource,
  spacesAPI,
  useSpaceResource,
  useSpacesStore,
  type Space,
} from "@/features/spaces";

type RoleItem = Awaited<ReturnType<typeof spacesAPI.roles>>[number];
type PermissionKey = RoleItem["permissions"][number];

const rolesPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/roles`;
const errorLine = (cause: unknown) => (cause instanceof Error ? cause.message : String(cause));

const rolePermissionRows: { permission: PermissionKey; label: string; description: string }[] = [
  { permission: "administrator", label: "Administrator", description: "Full access to this Space" },
  {
    permission: "channels.manage",
    label: "Manage channels",
    description: "Create, edit and delete channels",
  },
  { permission: "roles.manage", label: "Manage roles", description: "Create and edit lower roles" },
  {
    permission: "space.invite",
    label: "Invite people",
    description: "Send invitations to this Space",
  },
  {
    permission: "members.remove",
    label: "Remove members",
    description: "Remove members and review join requests",
  },
  { permission: "messages.write", label: "Send messages", description: "Write in channels" },
  {
    permission: "messages.manage",
    label: "Manage messages",
    description: "Delete and pin others’ messages",
  },
  {
    permission: "agents.approve",
    label: "Approve agent actions",
    description: "Answer agent approval cards",
  },
  {
    permission: "projects.create",
    label: "Create projects",
    description: "Start new projects in this Space",
  },
];

export function SpaceRolesSettingsPage({ space }: { space: Space }) {
  const stack = useStack();
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const [creating, setCreating] = useState(false);
  const path = rolesPath(space.id);
  const load = useCallback(() => spacesAPI.roles(space.id), [space.id]);
  const roles = useSpaceResource<RoleItem[]>(path, load);

  const reload = useCallback(() => {
    void refreshSpaceResource(path, load).catch(() => undefined);
  }, [path, load]);

  const openRole = (role: RoleItem) => {
    stack?.push({
      key: `space-settings:${space.id}:role:${role.id}`,
      title: role.is_default ? "Everyone" : role.name,
      render: () => <RoleDetailPage space={space} initialRole={role} onChanged={reload} />,
    });
  };

  const createRole = async () => {
    if (creating) return;
    setCreating(true);
    try {
      const created = await spacesAPI.createRole(space.id, { name: "New role" });
      reload();
      openRole(created);
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t create role.",
        tone: "error",
      });
    } finally {
      setCreating(false);
    }
  };

  const custom = (roles.data ?? []).filter((item) => !item.is_default);
  const everyone = (roles.data ?? []).find((item) => item.is_default);

  return (
    <StackPage>
      <LargeTitleHeader
        title="Roles & access"
        actions={
          <IconButton label="New role" disabled={creating} onClick={() => void createRole()}>
            <Plus />
          </IconButton>
        }
      />
      <div className="px-2 pb-8">
        {roles.error && !roles.data ? (
          <ErrorState
            inline
            title="Roles couldn’t load"
            line={errorLine(roles.error)}
            action={{ label: "Try again", variant: "secondary", onClick: reload }}
          />
        ) : !roles.data ? (
          <PaneLoading label="Loading roles" inline />
        ) : (
          <NavList>
            {custom.map((role) => (
              <NavRow key={role.id} tone="page" onClick={() => openRole(role)}>
                <RoleDot color={role.color} />
                <NavRowLabel className="min-w-0 flex-1">{role.name}</NavRowLabel>
                {members ? (
                  <Text bare size="meta" tone="muted">
                    {members.filter((member) => member.role_ids?.includes(role.id)).length}
                  </Text>
                ) : null}
                <ChevronRight aria-hidden="true" />
              </NavRow>
            ))}
            {everyone ? (
              <NavRow tone="page" onClick={() => openRole(everyone)}>
                <RoleDot color="" />
                <NavRowLabel className="min-w-0 flex-1">Everyone</NavRowLabel>
                {members ? (
                  <Text bare size="meta" tone="muted">
                    {members.length}
                  </Text>
                ) : null}
                <ChevronRight aria-hidden="true" />
              </NavRow>
            ) : null}
          </NavList>
        )}
      </div>
    </StackPage>
  );
}

function RoleDetailPage({
  space,
  initialRole,
  onChanged,
}: {
  space: Space;
  initialRole: RoleItem;
  onChanged: () => void;
}) {
  const stack = useStack();
  const [role, setRole] = useState(initialRole);
  const [name, setName] = useState(initialRole.name);
  const [saving, setSaving] = useState(false);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const saveName = async () => {
    const trimmed = name.trim();
    if (!trimmed || trimmed === role.name || saving) return;
    setSaving(true);
    try {
      const updated = await spacesAPI.updateRole(space.id, role.id, { name: trimmed });
      setRole(updated);
      onChanged();
      notify({ message: "Role saved." });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t save role.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  const togglePermission = async (permission: PermissionKey, enabled: boolean) => {
    if (saving) return;
    const nextPermissions = enabled
      ? [...new Set([...role.permissions, permission])]
      : role.permissions.filter((item) => item !== permission);
    const previous = role;
    setRole({ ...role, permissions: nextPermissions });
    setSaving(true);
    try {
      const updated = await spacesAPI.updateRole(space.id, role.id, {
        permissions: nextPermissions,
      });
      setRole(updated);
      onChanged();
    } catch (cause) {
      setRole(previous);
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t update permission.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  const remove = () => {
    void confirm({
      title: `Delete "${role.name}"?`,
      what: "Members lose any permissions this role granted.",
      onConfirm: async () => {
        await spacesAPI.deleteRole(space.id, role.id);
        onChanged();
        stack?.pop();
      },
    });
  };

  return (
    <StackPage>
      <LargeTitleHeader
        title={role.is_default ? "Everyone" : role.name}
        actions={
          !role.is_default ? (
            <IconButton label={`Delete ${role.name}`} onClick={remove}>
              <Trash2 />
            </IconButton>
          ) : undefined
        }
      />
      <RowGroupStack className="px-2 pb-8">
        {!role.is_default ? (
          <SettingsSection title="Name">
            <div className="grid gap-2 px-3 py-3">
              <Field label="Role name">
                <Input
                  aria-label="Role name"
                  value={name}
                  maxLength={64}
                  onChange={(event) => setName(event.target.value)}
                />
              </Field>
              <div className="flex justify-end">
                <Button
                  variant="primary"
                  disabled={saving || !name.trim() || name.trim() === role.name}
                  onClick={() => void saveName()}
                >
                  Save
                </Button>
              </div>
            </div>
          </SettingsSection>
        ) : null}
        <SettingsSection title="Permissions">
          {rolePermissionRows
            .filter((row) => !(role.is_default && row.permission === "administrator"))
            .map((row) => (
              <SettingsRow key={row.permission} label={row.label} description={row.description}>
                <Switch
                  aria-label={row.label}
                  checked={role.permissions.includes(row.permission)}
                  disabled={saving}
                  onCheckedChange={(checked) => void togglePermission(row.permission, checked)}
                />
              </SettingsRow>
            ))}
        </SettingsSection>
      </RowGroupStack>
      {confirmDialog}
    </StackPage>
  );
}
